use std::{env, os::windows::process::CommandExt, process, sync::mpsc, thread};

use memphis_core::{
	bar::Volume,
	quick::{
		AWAKE, Area, Layout, List, MOST_HEIGHT, OPENED, Power, Shown, Target, Tile, Way,
		slider_value,
	},
	wifi::Part,
};
use memphis_ui::{
	Panel, access,
	power_events::{BATTERY, BRIGHTNESS, PowerEvents},
	sound::{Choice, Effect, Sound, play},
	theme,
};
use windows::Win32::{
	Foundation::*,
	UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows::core::{HSTRING, w};

use crate::{
	OUTPUTS_TIMER, SOUND, bt,
	draw::{self, TileView, View, power_name, tile_name},
	radios,
	system::{self, Brightness},
	wlan,
};

mod pages;

use pages::Open;

/// One step of the wheel or an arrow key, in percent.
const STEP: i32 = 2;
/// A click on the icon of the volume mutes it.
const ICON: f32 = 38.0;

/// What the bar said when it started us.
#[derive(Clone, Copy)]
pub struct Start {
	pub bar: HWND,
	/// The bottom right corner of the panel, in pixels.
	pub right: i32,
	pub bottom: i32,
	/// The top of the monitor.
	pub top: i32,
	pub dpi: u32,
	pub awake: bool,
}

/// What can't happen while the app is in use.
pub enum Then {
	Close,
	Power(Power),
}

pub struct App {
	panel: Panel,
	start: Start,
	scale: f32,
	/// Had the keyboard before us.
	before: HWND,
	layout: Layout,
	list: List,
	sound: Sound,
	volume: Option<Volume>,
	outputs: Vec<Choice>,
	radios: Vec<radios::State>,
	switch: mpsc::Sender<(Tile, bool)>,
	brightness: Option<Brightness>,
	_power: PowerEvents,
	light: Option<u8>,
	awake: bool,
	page: Option<Open>,
	/// Once the page was open.
	wifi: Option<mpsc::Sender<wlan::Wish>>,
	bluetooth: Option<mpsc::Sender<bt::Wish>>,
	/// Whether bluetooth was on when it began to look for devices.
	looked_on: bool,
	/// The first half of a typed character.
	half: Option<u16>,
	hover: Option<Target>,
	focus: Option<Target>,
	/// The slider that follows the mouse.
	dragged: Option<Target>,
	/// Of the wheel, less than a full step.
	scrolled: i32,
	/// Tells other programs about dark mode.
	telling: Option<thread::JoinHandle<()>>,
}

impl App {
	pub fn new(panel: Panel, start: Start) -> Self {
		let window = panel.window();
		let sound = Sound::new(window, SOUND);
		let volume = sound.volume();
		let brightness = Brightness::open();
		// As big as everything else, as long as it fits.
		let fits = (start.bottom - start.top) as f32 / MOST_HEIGHT;
		let scale = (start.dpi as f32 / 96.0).min(fits.max(0.5));
		Self {
			scale,
			start,
			// SAFETY: always works.
			before: unsafe { GetForegroundWindow() },
			layout: Layout::new(&Shown::default()),
			list: List::None,
			volume,
			outputs: sound.choices(),
			sound,
			radios: Vec::new(),
			switch: radios::watch(window),
			light: brightness.as_ref().and_then(Brightness::get),
			brightness,
			_power: PowerEvents::new(window, &[BATTERY[0], BATTERY[1], BRIGHTNESS]),
			awake: start.awake,
			page: None,
			wifi: None,
			bluetooth: None,
			looked_on: false,
			half: None,
			hover: None,
			focus: None,
			dragged: None,
			scrolled: 0,
			telling: None,
			panel,
		}
	}

	pub fn open(&mut self) {
		self.draw();
		self.tell_bar(OPENED, self.panel.window().0 as usize);
		play(Effect::Open);
	}

	fn tell_bar(&self, message: u32, value: usize) {
		// SAFETY: accepts any handle.
		let _ = unsafe { PostMessageW(Some(self.start.bar), message, WPARAM(value), LPARAM(0)) };
	}

	/// `back` gives the keyboard to the window that had it.
	pub fn close(mut self, back: bool) {
		play(Effect::Close);
		if back {
			// SAFETY: fails harmlessly if the window is gone.
			let _ = unsafe { SetForegroundWindow(self.before) };
		}
		access::hidden(self.panel.window());
		// First, so the shortcut can open the next one right away.
		self.tell_bar(OPENED, 0);
		self.panel.hide();
		if let Some(telling) = self.telling.take() {
			let _ = telling.join();
		}
		// SAFETY: our own window.
		let _ = unsafe { DestroyWindow(self.panel.window()) };
	}

	fn tiles(&self) -> Vec<TileView> {
		let mut tiles: Vec<_> = (self.radios.iter())
			.map(|r| TileView {
				tile: r.tile,
				on: r.on,
				detail: r.detail.clone(),
			})
			.collect();
		for (tile, on) in [
			(Tile::DarkMode, system::is_dark()),
			(Tile::StayAwake, self.awake),
		] {
			tiles.push(TileView {
				tile,
				on,
				detail: if on { "On" } else { "Off" }.into(),
			});
		}
		tiles
	}

	fn draw(&mut self) {
		if self.page.is_some() {
			self.draw_page();
			return;
		}
		let tiles = self.tiles();
		if self.outputs.len() < 2 && self.list == List::Outputs {
			self.list = List::None;
		}
		self.layout = Layout::new(&Shown {
			tiles: tiles.iter().map(|t| t.tile).collect(),
			volume: self.volume.is_some(),
			outputs: self.outputs.len(),
			brightness: self.light.is_some(),
			list: self.list,
		});
		// It can have gone while it had the focus.
		self.focus = self.focus.filter(|f| self.layout.area(*f).is_some());
		let battery = system::battery();
		let view = View {
			theme: theme(),
			layout: &self.layout,
			list: self.list,
			tiles: &tiles,
			volume: self.volume,
			outputs: &self.outputs,
			brightness: self.light,
			battery: battery.map(|(b, _)| b),
			seconds_left: battery.and_then(|(_, seconds)| seconds),
			hover: self.hover,
			focus: self.focus,
		};
		let corner = (
			self.start.right - (memphis_core::quick::WIDTH * self.scale) as i32,
			self.start.bottom - (self.layout.height * self.scale) as i32,
		);
		let size = draw::size(&self.layout);
		let _ = self.panel.show_at(corner, size, self.scale, |canvas| {
			view.draw(canvas);
		});
		self.describe(corner, &tiles);
	}

	/// For screen readers.
	fn describe(&self, corner: (i32, i32), tiles: &[TileView]) {
		let scale = f64::from(self.scale);
		let place = |a: Area| access::Place {
			left: f64::from(corner.0) + f64::from(a.x) * scale,
			top: f64::from(corner.1) + f64::from(a.y) * scale,
			width: f64::from(a.w) * scale,
			height: f64::from(a.h) * scale,
		};
		let controls = self.layout.places.iter().map(|p| {
			let (id, name, status, kind) = match p.target {
				Target::Tile(tile) => {
					let view = tiles.iter().find(|t| t.tile == tile);
					let (on, detail) = view.map_or((false, ""), |v| (v.on, &v.detail));
					let name = tile_name(tile);
					let kind = access::Kind::Switch(on);
					(name.to_lowercase(), name.into(), detail, kind)
				}
				Target::Open(tile) => {
					let (id, name) = match tile {
						Tile::Bluetooth => ("open-bluetooth", "Bluetooth devices"),
						_ => ("open-wi-fi", "Choose a Wi-Fi network"),
					};
					(id.into(), name.into(), "", access::Kind::Button)
				}
				Target::Wifi(_) | Target::Bluetooth(_) => {
					(String::new(), String::new(), "", access::Kind::Text)
				}
				Target::Volume => {
					let volume = self.volume.unwrap_or(Volume {
						percent: 0,
						muted: false,
					});
					let status = if volume.muted { "muted" } else { "" };
					let kind = access::Kind::Slider(volume.percent);
					("volume".into(), "Volume".into(), status, kind)
				}
				Target::Brightness => {
					let kind = access::Kind::Slider(self.light.unwrap_or(0));
					("brightness".into(), "Brightness".into(), "", kind)
				}
				Target::Outputs => {
					let status = if self.list == List::Outputs {
						"open"
					} else {
						""
					};
					let name = "Choose where sound comes out".into();
					("outputs".into(), name, status, access::Kind::Button)
				}
				Target::Output(at) => {
					let output = self.outputs.get(at);
					let name = output.map(|o| o.name.clone()).unwrap_or_default();
					let status = match output.is_some_and(|o| o.chosen) {
						true => "chosen",
						false => "",
					};
					(format!("output-{at}"), name, status, access::Kind::Button)
				}
				Target::Power(power) => {
					let name = power_name(power);
					(name.to_lowercase(), name.into(), "", access::Kind::Button)
				}
				Target::Settings => {
					let name = "Settings".into();
					("settings".into(), name, "", access::Kind::Button)
				}
				Target::PowerMenu => {
					let status = if self.list == List::Power { "open" } else { "" };
					("power".into(), "Power".into(), status, access::Kind::Button)
				}
			};
			access::Control {
				id,
				name,
				status: status.into(),
				kind,
				place: place(p.area),
			}
		});
		let content = access::Content {
			name: "Quick settings".into(),
			controls: controls.collect(),
			focus: (self.focus).and_then(|f| self.layout.places.iter().position(|p| p.target == f)),
		};
		access::show(self.panel.window(), content);
	}

	fn at(&self, x: i32, y: i32) -> (f32, f32) {
		(x as f32 / self.scale, y as f32 / self.scale)
	}

	pub fn mouse_moved(&mut self, x: i32, y: i32) {
		let (x, y) = self.at(x, y);
		if let Some(slider) = self.dragged {
			self.slide_to(slider, x);
			return;
		}
		let hover = self.layout.target(x, y);
		if hover != self.hover {
			self.hover = hover;
			self.draw();
		}
	}

	pub fn mouse_left(&mut self) {
		if self.dragged.is_none() && self.hover.take().is_some() {
			self.draw();
		}
	}

	/// Returns whether to follow the mouse outside of the window.
	pub fn mouse_down(&mut self, x: i32, y: i32) -> bool {
		let (x, y) = self.at(x, y);
		let target = self.layout.target(x, y);
		if let Some(Target::Wifi(part @ (Part::Name | Part::Password))) = target {
			self.click_field(part, x);
			return false;
		}
		let Some(slider @ (Target::Volume | Target::Brightness)) = target else {
			return false;
		};
		let left = self.layout.area(slider).map_or(0.0, |a| a.x);
		if slider == Target::Volume && x < left + ICON {
			self.sound.toggle_mute();
			self.sound_changed();
			play(Effect::Volume);
			return false;
		}
		self.dragged = Some(slider);
		self.slide_to(slider, x);
		true
	}

	pub fn mouse_up(&mut self, x: i32, y: i32) -> Option<Then> {
		if self.dragged.take().is_some() {
			return None;
		}
		let (x, y) = self.at(x, y);
		match self.layout.target(x, y)? {
			Target::Volume | Target::Brightness => None,
			target => self.press(target),
		}
	}

	fn slide_to(&mut self, slider: Target, x: f32) {
		if let Some(area) = self.layout.area(slider) {
			self.set(slider, slider_value(area, x));
		}
	}

	fn set(&mut self, slider: Target, percent: u8) {
		match slider {
			Target::Volume => {
				let changed = self
					.volume
					.as_ref()
					.is_none_or(|volume| volume.percent != percent || volume.muted);
				if changed {
					self.sound.set_volume(percent);
					self.volume = self.sound.volume();
					play(Effect::Volume);
				}
			}
			Target::Brightness => {
				if let Some(brightness) = &self.brightness {
					brightness.set(percent);
					self.light = brightness.get();
				}
			}
			_ => return,
		}
		self.draw();
	}

	fn change(&mut self, slider: Target, by: i32) {
		let now = match slider {
			Target::Volume => self.volume.map(|v| v.percent),
			_ => self.light,
		};
		if let Some(now) = now {
			self.set(slider, (i32::from(now) + by).clamp(0, 100) as u8);
		}
	}

	pub fn wheel(&mut self, delta: i16) {
		if self.page.is_some() {
			self.scroll_page(delta);
			return;
		}
		let Some(slider @ (Target::Volume | Target::Brightness)) = self.hover else {
			return;
		};
		self.scrolled += i32::from(delta);
		let steps = self.scrolled / WHEEL_DELTA as i32;
		self.scrolled %= WHEEL_DELTA as i32;
		if steps != 0 {
			self.change(slider, steps * STEP);
		}
	}

	/// `back` is whether Shift is held.
	pub fn key(&mut self, key: VIRTUAL_KEY, back: bool) -> Option<Then> {
		if self.page.is_some() {
			return self.page_key(key, back);
		}
		let way = match key {
			VK_LEFT => Way::Left,
			VK_RIGHT => Way::Right,
			VK_UP => Way::Up,
			VK_DOWN => Way::Down,
			VK_ESCAPE if self.list == List::None => return Some(Then::Close),
			VK_ESCAPE => {
				self.show_list(List::None);
				return None;
			}
			VK_TAB => {
				self.focus = self.layout.next(self.focus, back);
				self.draw();
				return None;
			}
			VK_RETURN | VK_SPACE => return self.press(self.focus?),
			_ => return None,
		};
		match (self.focus, way) {
			(None, _) => self.focus = self.layout.next(None, false),
			(Some(slider @ (Target::Volume | Target::Brightness)), Way::Left) => {
				self.change(slider, -STEP);
			}
			(Some(Target::Brightness), Way::Right) => self.change(Target::Brightness, STEP),
			(Some(Target::Volume), Way::Right) => self.change(Target::Volume, STEP),
			(Some(from), way) => {
				self.focus = self.layout.neighbour(from, way).or(self.focus);
			}
		}
		self.draw();
		None
	}

	/// From a screen reader, with the number of the control.
	pub fn pressed(&mut self, control: usize) -> Option<Then> {
		self.press(self.layout.places.get(control)?.target)
	}

	/// From a screen reader too.
	pub fn moved(&mut self, control: usize, percent: isize) {
		if let Some(place) = self.layout.places.get(control) {
			self.set(place.target, percent.clamp(0, 100) as u8);
		}
	}

	fn press(&mut self, target: Target) -> Option<Then> {
		match target {
			Target::Open(tile) => {
				self.open_page(tile);
				return None;
			}
			Target::Wifi(_) | Target::Bluetooth(_) => return self.press_on_page(target, false),
			Target::Tile(tile @ (Tile::Wifi | Tile::Bluetooth)) => {
				let radio = self.radios.iter_mut().find(|r| r.tile == tile)?;
				let on = !radio.on;
				play(if on {
					Effect::ToggleOn
				} else {
					Effect::ToggleOff
				});
				// The answer comes later as `RADIOS`.
				radio.detail = if on { "Turning on" } else { "Turning off" }.into();
				let _ = self.switch.send((tile, on));
			}
			Target::Tile(Tile::DarkMode) => {
				let on = !system::is_dark();
				play(if on {
					Effect::ToggleOn
				} else {
					Effect::ToggleOff
				});
				self.telling = Some(system::set_dark(on));
			}
			Target::Tile(Tile::StayAwake) => {
				self.awake = !self.awake;
				play(if self.awake {
					Effect::ToggleOn
				} else {
					Effect::ToggleOff
				});
				self.tell_bar(AWAKE, self.awake.into());
			}
			Target::Volume => {
				self.sound.toggle_mute();
				self.volume = self.sound.volume();
				play(Effect::Volume);
			}
			Target::Brightness => return None,
			Target::Outputs => self.show_list(List::Outputs),
			Target::PowerMenu => self.show_list(List::Power),
			Target::Output(at) => {
				let id = self.outputs.get(at)?.id.clone();
				let _ = self.sound.choose(&id);
				self.volume = self.sound.volume();
				self.outputs = self.sound.choices();
			}
			Target::Power(power) => return Some(Then::Power(power)),
			Target::Settings => {
				open_settings();
				return Some(Then::Close);
			}
		}
		self.draw();
		None
	}

	/// Closes it if it is open already.
	fn show_list(&mut self, list: List) {
		self.list = if self.list == list { List::None } else { list };
		self.draw();
	}

	pub fn sound_changed(&mut self) {
		// Asking for all outputs takes a while, so only once it is quiet.
		// SAFETY: a timer on our own window. Setting it again starts it over.
		unsafe { SetTimer(Some(self.panel.window()), OUTPUTS_TIMER, 200, None) };
		let volume = self.sound.volume();
		if volume != self.volume {
			self.volume = volume;
			self.draw();
		}
	}

	pub fn outputs_changed(&mut self) {
		// SAFETY: our own window and timer.
		let _ = unsafe { KillTimer(Some(self.panel.window()), OUTPUTS_TIMER) };
		let outputs = self.sound.choices();
		if outputs != self.outputs {
			self.outputs = outputs;
			self.draw();
		}
	}

	pub fn radios_changed(&mut self, radios: Vec<radios::State>) {
		if radios != self.radios {
			self.radios = radios;
			self.switched();
			self.draw();
		}
	}

	pub fn system_changed(&mut self) {
		self.light = self.brightness.as_ref().and_then(Brightness::get);
		self.draw();
	}
}

fn open_settings() {
	const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
	let result = env::current_exe()
		.map(|exe| exe.with_file_name("memphis-settings.exe"))
		.and_then(|exe| {
			process::Command::new(exe)
				.creation_flags(CREATE_NEW_PROCESS_GROUP)
				.spawn()
				.map(|_| ())
		});
	if let Err(error) = result {
		let text = HSTRING::from(format!("Couldn't open settings.\n{error}"));
		// SAFETY: both strings outlive the call.
		unsafe {
			let _ = MessageBoxW(
				None,
				&text,
				w!("memphis"),
				MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
			);
		}
	}
}
