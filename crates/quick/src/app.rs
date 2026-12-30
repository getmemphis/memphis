use std::{env, os::windows::process::CommandExt, path::PathBuf, process, sync::mpsc, thread};

use memphis_core::{
	bar::Volume,
	launcher::field::{Field, Jump},
	quick::{
		AWAKE, Area, Layout, List, MOST_HEIGHT, OPENED, Power, Shown, Target, Tile, Way,
		slider_value,
	},
	wifi::{Ask, Page, Part, Step},
};
use memphis_ui::{
	Panel, access, clipboard,
	power_events::{BATTERY, BRIGHTNESS, PowerEvents},
	sound::{Choice, Sound},
	theme,
};
use windows::Win32::{
	Foundation::*,
	UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

use crate::{
	OUTPUTS_TIMER, SOUND,
	draw::{self, TileView, View, power_name, tile_name},
	draw_wifi, radios,
	system::{self, Brightness},
	wlan::{self, News, Wish},
};

#[cfg(feature = "pretend-wifi")]
use crate::pretend::watch;
#[cfg(not(feature = "pretend-wifi"))]
use crate::wlan::watch;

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
	/// The Wi-Fi page, while it is open.
	page: Option<Page>,
	/// Once the page was open.
	wifi: Option<mpsc::Sender<Wish>>,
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
	}

	fn tell_bar(&self, message: u32, value: usize) {
		// SAFETY: accepts any handle.
		let _ = unsafe { PostMessageW(Some(self.start.bar), message, WPARAM(value), LPARAM(0)) };
	}

	/// `back` gives the keyboard to the window that had it.
	pub fn close(mut self, back: bool) {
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
				Target::Open(_) => {
					let name = "Choose a Wi-Fi network".into();
					("open-wi-fi".into(), name, "", access::Kind::Button)
				}
				Target::Wifi(_) => (String::new(), String::new(), "", access::Kind::Text),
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
				self.sound.set_volume(percent);
				self.volume = self.sound.volume();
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
			Target::Open(_) => {
				self.open_page();
				return None;
			}
			Target::Wifi(part) => return self.press_part(part, false),
			Target::Tile(tile @ (Tile::Wifi | Tile::Bluetooth)) => {
				let radio = self.radios.iter_mut().find(|r| r.tile == tile)?;
				let on = !radio.on;
				// The answer comes later as `RADIOS`.
				radio.detail = if on { "Turning on" } else { "Turning off" }.into();
				let _ = self.switch.send((tile, on));
			}
			Target::Tile(Tile::DarkMode) => {
				self.telling = Some(system::set_dark(!system::is_dark()));
			}
			Target::Tile(Tile::StayAwake) => {
				self.awake = !self.awake;
				self.tell_bar(AWAKE, self.awake.into());
			}
			Target::Volume => {
				self.sound.toggle_mute();
				self.volume = self.sound.volume();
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
				open_config();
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
			if let Some(page) = &mut self.page {
				let wifi = self.radios.iter().find(|r| r.tile == Tile::Wifi);
				page.on = wifi.is_some_and(|w| w.on);
				self.wish(Wish::Look);
			}
			self.draw();
		}
	}

	pub fn system_changed(&mut self) {
		self.light = self.brightness.as_ref().and_then(Brightness::get);
		self.draw();
	}
}

/// The Wi-Fi page.
impl App {
	fn wish(&self, wish: Wish) {
		if let Some(wifi) = &self.wifi {
			let _ = wifi.send(wish);
		}
	}

	/// Whether the panel goes away with a click elsewhere. Not while Windows
	/// asks for permission in another window.
	pub fn may_close(&self) -> bool {
		use memphis_core::wifi::Access;
		let asks = |p: &Page| p.on && p.state.access == Access::Unknown;
		!self.page.as_ref().is_some_and(asks)
	}

	fn open_page(&mut self) {
		let wifi = self.radios.iter().find(|r| r.tile == Tile::Wifi);
		self.page = Some(Page::new(wifi.is_some_and(|w| w.on)));
		self.wifi.get_or_insert_with(|| watch(self.panel.window()));
		self.wish(Wish::Look);
		(self.hover, self.focus) = (None, None);
		self.draw();
	}

	fn close_page(&mut self) {
		self.page = None;
		self.wish(Wish::Rest);
		self.hover = None;
		self.focus = Some(Target::Open(Tile::Wifi));
		self.draw();
	}

	fn corner(&self) -> (i32, i32) {
		(
			self.start.right - (memphis_core::quick::WIDTH * self.scale) as i32,
			self.start.bottom - (self.layout.height * self.scale) as i32,
		)
	}

	fn draw_page(&mut self) {
		let Some(page) = &self.page else {
			return;
		};
		let view = page.layout();
		self.layout = view.layout.clone();
		self.focus = self.focus.filter(|f| self.layout.area(*f).is_some());
		let (corner, size) = (self.corner(), draw::size(&self.layout));
		let (theme, hover, focus) = (theme(), self.hover, self.focus);
		let _ = self.panel.show_at(corner, size, self.scale, |canvas| {
			draw_wifi::draw(canvas, &theme, page, &view, hover, focus);
		});

		let scale = f64::from(self.scale);
		let place = |a: Area| access::Place {
			left: f64::from(corner.0) + f64::from(a.x) * scale,
			top: f64::from(corner.1) + f64::from(a.y) * scale,
			width: f64::from(a.w) * scale,
			height: f64::from(a.h) * scale,
		};
		let mut controls = Vec::new();
		for p in &self.layout.places {
			if let Target::Wifi(part) = p.target {
				let (id, name, status, kind) = describe_part(page, part);
				controls.push(access::Control {
					id,
					name,
					status,
					kind,
					place: place(p.area),
				});
			}
		}
		// Behind the others, so their numbers stay those of the places.
		for (n, name) in draw_wifi::words(page, &view).into_iter().enumerate() {
			controls.push(access::Control {
				id: format!("text-{n}"),
				name,
				status: String::new(),
				kind: access::Kind::Text,
				place: place(Area::default()),
			});
		}
		let content = access::Content {
			name: "Wi-Fi".into(),
			controls,
			focus: focus.and_then(|f| self.layout.places.iter().position(|p| p.target == f)),
		};
		access::show(self.panel.window(), content);
	}

	fn press_part(&mut self, part: Part, by_key: bool) -> Option<Then> {
		let page = self.page.as_mut()?;
		let (step, error) = (page.step, page.error);
		let ask = page.press(part);
		self.after(step, error, by_key);
		match ask {
			None => (),
			Some(Ask::Leave) => {
				self.close_page();
				return None;
			}
			Some(Ask::Switch(on)) => {
				let _ = self.switch.send((Tile::Wifi, on));
			}
			Some(Ask::OpenPage) => {
				if wlan::open_page().is_ok() {
					return Some(Then::Close);
				}
			}
			Some(ask) => self.wish(Wish::Ask(ask)),
		}
		self.draw();
		None
	}

	/// Moves the keyboard to where it is needed, and reads out what is new.
	fn after(&mut self, step: Step, error: Option<&str>, by_key: bool) {
		let Some(page) = &self.page else {
			return;
		};
		if page.step != step {
			let go = (by_key && page.step != Step::List).then_some(Part::Go);
			self.focus = page.first_focus().or(go).map(Target::Wifi);
			self.hover = None;
		}
		if let Some(text) = page.error.filter(|e| error != Some(*e)) {
			access::announce(self.panel.window(), text);
		}
	}

	pub fn wifi_news(&mut self, news: News) {
		let Some(page) = &mut self.page else {
			return;
		};
		let (step, error) = (page.step, page.error);
		match news {
			News::State(state) => {
				if state == page.state {
					return;
				}
				page.update(state);
				let name = page.connected().map(|n| n.name.clone());
				if let Some(tile) = self
					.radios
					.iter_mut()
					.find(|r| r.tile == Tile::Wifi && r.on)
				{
					tile.detail = name.unwrap_or_else(|| "On".into());
				}
			}
			News::Joined(profile) => {
				page.joined(&profile);
				access::announce(self.panel.window(), &format!("Connected to {profile}"));
			}
			News::NotJoined(profile, why) => page.not_joined(&profile, why),
		}
		self.after(step, error, false);
		self.draw();
	}

	fn focused_field(&self) -> Option<Part> {
		match self.focus {
			Some(Target::Wifi(part @ (Part::Name | Part::Password))) => Some(part),
			_ => None,
		}
	}

	fn edit(&mut self, change: impl FnOnce(&mut Field)) {
		let Some(part) = self.focused_field() else {
			return;
		};
		if let Some(field) = self.page.as_mut().and_then(|p| p.field(part)) {
			change(field);
			self.draw();
		}
	}

	fn click_field(&mut self, part: Part, x: f32) {
		self.focus = Some(Target::Wifi(part));
		let (Some(page), Some(area)) = (&self.page, self.layout.area(Target::Wifi(part))) else {
			return;
		};
		let at = self
			.panel
			.measure(|canvas| draw_wifi::position(canvas, page, part, area.w, x - area.x));
		// SAFETY: always works.
		let shift = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
		self.edit(|f| f.jump(at.map_or(Jump::End, Jump::To), shift));
	}

	/// One UTF-16 unit of typed text.
	pub fn char(&mut self, unit: u16) {
		let units: Vec<u16> = self.half.take().into_iter().chain([unit]).collect();
		match String::from_utf16(&units) {
			// Enter, Esc and so on come as characters too.
			Ok(text) if text.chars().any(char::is_control) => (),
			Ok(text) => self.edit(|f| f.insert(&text)),
			Err(_) if (0xd800..0xdc00).contains(&unit) => self.half = Some(unit),
			Err(_) => (),
		}
	}

	/// From a screen reader, with the number of the control.
	pub fn typed(&mut self, control: usize, text: &str) {
		if let Some(place) = self.layout.places.get(control) {
			self.focus = Some(place.target);
			self.edit(|f| {
				f.select_all();
				f.insert(text);
			});
		}
	}

	/// Asks whether to forget a network.
	pub fn right_click(&mut self, x: i32, y: i32) {
		let (x, y) = self.at(x, y);
		if let Some(Target::Wifi(Part::Network(at))) = self.layout.target(x, y) {
			self.ask_forget(at, false);
		}
	}

	fn ask_forget(&mut self, at: usize, by_key: bool) {
		if let Some(page) = &mut self.page {
			let step = page.step;
			page.ask_forget(at);
			self.after(step, None, by_key);
			self.draw();
		}
	}

	fn scroll_page(&mut self, delta: i16) {
		self.scrolled += i32::from(delta);
		let steps = self.scrolled / WHEEL_DELTA as i32;
		self.scrolled %= WHEEL_DELTA as i32;
		if let Some(page) = self
			.page
			.as_mut()
			.filter(|p| p.step == Step::List && steps != 0)
		{
			page.scroll(-steps);
			self.hover = None;
			self.draw();
		}
	}

	/// Goes through the list, also to what isn't on screen yet.
	fn step_in_list(&mut self, down: bool) -> bool {
		let (Some(page), Some(Target::Wifi(part))) = (&mut self.page, self.focus) else {
			return false;
		};
		let choices = page.choices();
		let Some(at) = choices.iter().position(|c| *c == part) else {
			return false;
		};
		let to = if down {
			Some(at + 1)
		} else {
			at.checked_sub(1)
		};
		let Some(to) = to.and_then(|to| choices.get(to)) else {
			return false;
		};
		page.reveal(*to);
		self.focus = Some(Target::Wifi(*to));
		self.draw();
		true
	}

	fn page_key(&mut self, key: VIRTUAL_KEY, shift: bool) -> Option<Then> {
		// SAFETY: always works.
		let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
		// AltGr counts as both and types letters.
		let ctrl = held(VK_CONTROL) && !held(VK_MENU);
		let jump = |plain, word| if ctrl { word } else { plain };
		let window = self.panel.window();
		if let Some(part) = self.focused_field() {
			let page = self.page.as_mut()?;
			// Passwords stay out of the clipboard unless they can be seen.
			let readable = part == Part::Name || page.visible;
			let copy = |f: &Field| {
				if readable && !f.selected().is_empty() {
					clipboard::copy(window, f.selected());
				}
			};
			match key {
				VK_LEFT => self.edit(|f| f.jump(jump(Jump::Left, Jump::WordLeft), shift)),
				VK_RIGHT => self.edit(|f| f.jump(jump(Jump::Right, Jump::WordRight), shift)),
				VK_HOME => self.edit(|f| f.jump(Jump::Home, shift)),
				VK_END => self.edit(|f| f.jump(Jump::End, shift)),
				VK_BACK => self.edit(|f| f.remove(jump(Jump::Left, Jump::WordLeft))),
				VK_DELETE => self.edit(|f| f.remove(jump(Jump::Right, Jump::WordRight))),
				VK_A if ctrl => self.edit(Field::select_all),
				VK_C if ctrl => self.edit(|f| copy(f)),
				VK_X if ctrl && readable => self.edit(|f| {
					copy(f);
					f.insert("");
				}),
				VK_V if ctrl => {
					if let Some(text) = clipboard::paste(window) {
						self.edit(|f| f.insert(text.trim_end_matches(['\r', '\n'])));
					}
				}
				VK_RETURN => return self.press_part(Part::Go, true),
				VK_ESCAPE | VK_TAB | VK_UP | VK_DOWN => return self.move_on(key, shift),
				_ => (),
			}
			return None;
		}
		match (key, self.focus) {
			(VK_RETURN | VK_SPACE, Some(Target::Wifi(part))) => self.press_part(part, true),
			(VK_DELETE, Some(Target::Wifi(Part::Network(at)))) => {
				self.ask_forget(at, true);
				None
			}
			_ => self.move_on(key, shift),
		}
	}

	fn move_on(&mut self, key: VIRTUAL_KEY, shift: bool) -> Option<Then> {
		let way = match key {
			VK_ESCAPE => {
				if self.page.as_mut()?.back() {
					self.focus = None;
					self.draw();
				} else {
					self.close_page();
				}
				return None;
			}
			VK_TAB if self.step_in_list(!shift) => return None,
			VK_TAB => {
				self.focus = self.layout.next(self.focus, shift);
				self.draw();
				return None;
			}
			VK_UP | VK_DOWN if self.step_in_list(key == VK_DOWN) => return None,
			VK_UP => Way::Up,
			VK_DOWN => Way::Down,
			VK_LEFT => Way::Left,
			VK_RIGHT => Way::Right,
			_ => return None,
		};
		self.focus = match self.focus {
			None => self.layout.next(None, false),
			Some(from) => self.layout.neighbour(from, way).or(self.focus),
		};
		self.draw();
		None
	}
}

/// Id, name, status and kind for screen readers.
fn describe_part(page: &Page, part: Part) -> (String, String, String, access::Kind) {
	use access::Kind;
	let (cancel, go) = page.buttons();
	let field = |field: &Field, secret: bool| match secret {
		true => draw_wifi::dots(field.text()),
		false => field.text().into(),
	};
	let (id, name, status, kind) = match part {
		Part::Back => ("back", "Back".into(), String::new(), Kind::Button),
		Part::Switch => (
			"switch",
			"Wi-Fi".into(),
			String::new(),
			Kind::Switch(page.on),
		),
		Part::Card => ("connected", page.status(), String::new(), Kind::Button),
		Part::Disconnect => {
			let from = page.connected().map_or("", |n| &n.name);
			("disconnect", "Disconnect".into(), from.into(), Kind::Button)
		}
		Part::Forget => {
			let what = page.connected().map_or("", |n| &n.name);
			("forget", "Forget".into(), what.into(), Kind::Button)
		}
		Part::Network(at) => {
			let Some(network) = page.state.networks.get(at) else {
				return (String::new(), String::new(), String::new(), Kind::Button);
			};
			let signal = ["", "weak signal", "good signal", "strong signal"];
			let mut status = vec![page.detail(network)];
			if matches!(network.lock, memphis_core::wifi::Lock::Password(_))
				&& network.profile.is_none()
			{
				status.push("needs a password");
			}
			status.push(signal[usize::from(network.bars.min(3))]);
			status.retain(|s| !s.is_empty());
			let id = format!("network-{}", network.name);
			return (id, network.name.clone(), status.join(", "), Kind::Button);
		}
		Part::Hidden => (
			"hidden",
			"Hidden network".into(),
			String::new(),
			Kind::Button,
		),
		Part::Name => (
			"name",
			"Name".into(),
			field(&page.name, false),
			Kind::Field { secret: false },
		),
		Part::Password => {
			let secret = !page.visible;
			(
				"password",
				"Password".into(),
				field(&page.password, secret),
				Kind::Field { secret },
			)
		}
		Part::Eye => (
			"show",
			"Show password".into(),
			String::new(),
			Kind::Switch(page.visible),
		),
		Part::Auto => {
			let name = "Join by itself next time".into();
			("auto", name, String::new(), Kind::Switch(page.auto))
		}
		Part::Cancel => ("cancel", cancel.into(), String::new(), Kind::Button),
		Part::Go => ("go", go.into(), String::new(), Kind::Button),
	};
	(id.into(), name, status, kind)
}

/// Until there is a settings app.
fn open_config() {
	const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
	let Some(folder) = env::var_os("APPDATA") else {
		return;
	};
	let file = PathBuf::from(folder).join("memphis").join("config.kdl");
	let _ = process::Command::new("notepad.exe")
		.arg(file)
		.creation_flags(CREATE_NEW_PROCESS_GROUP)
		.spawn();
}
