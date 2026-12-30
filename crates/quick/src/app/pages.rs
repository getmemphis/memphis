//! The pages for Wi-Fi and bluetooth.

use memphis_core::{
	bluetooth,
	launcher::field::{Field, Jump},
	page::Page,
	quick::{Area, Target, Tile, Way},
	wifi::{self, Part},
};
use memphis_ui::{access, clipboard, theme};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::WHEEL_DELTA};

use super::{App, Then};
use crate::{
	bt, draw, draw_bluetooth, draw_wifi, radios,
	wlan::{self, News, Wish},
};

#[cfg(not(feature = "pretend"))]
use crate::{bt::watch as watch_bluetooth, wlan::watch as watch_wifi};
#[cfg(feature = "pretend")]
use crate::{pretend::watch as watch_wifi, pretend::watch_bluetooth};

/// The page that is open.
pub enum Open {
	Wifi(wifi::Page),
	Bluetooth(bluetooth::Page),
}

impl Open {
	fn get(&self) -> &dyn Page {
		match self {
			Self::Wifi(page) => page,
			Self::Bluetooth(page) => page,
		}
	}

	fn get_mut(&mut self) -> &mut dyn Page {
		match self {
			Self::Wifi(page) => page,
			Self::Bluetooth(page) => page,
		}
	}
}

/// What a page asked for changes these.
struct Before {
	step: usize,
	error: Option<String>,
}

impl App {
	fn wish(&self, wish: Wish) {
		if let Some(wifi) = &self.wifi {
			let _ = wifi.send(wish);
		}
	}

	fn wish_bluetooth(&self, wish: bt::Wish) {
		if let Some(bluetooth) = &self.bluetooth {
			let _ = bluetooth.send(wish);
		}
	}

	fn is_on(&self, tile: Tile) -> bool {
		self.radios.iter().any(|r| r.tile == tile && r.on)
	}

	/// Whether the panel goes away with a click elsewhere. Not while Windows
	/// asks for permission in another window.
	pub fn may_close(&self) -> bool {
		let asks = |p: &Open| matches!(p, Open::Wifi(p) if p.on && p.state.access == wifi::Access::Unknown);
		!self.page.as_ref().is_some_and(asks)
	}

	pub(super) fn open_page(&mut self, tile: Tile) {
		let (on, window) = (self.is_on(tile), self.panel.window());
		if tile == Tile::Wifi {
			self.page = Some(Open::Wifi(wifi::Page::new(on)));
			self.wifi.get_or_insert_with(|| watch_wifi(window));
			self.wish(Wish::Look);
		} else {
			self.page = Some(Open::Bluetooth(bluetooth::Page::new(on)));
			self.bluetooth
				.get_or_insert_with(|| watch_bluetooth(window));
			self.looked_on = on;
			self.wish_bluetooth(bt::Wish::Look);
		}
		(self.hover, self.focus) = (None, None);
		self.draw();
	}

	fn close_page(&mut self) {
		let tile = match self.page.take() {
			Some(Open::Bluetooth(_)) => {
				self.wish_bluetooth(bt::Wish::Rest);
				Tile::Bluetooth
			}
			_ => {
				self.wish(Wish::Rest);
				Tile::Wifi
			}
		};
		self.hover = None;
		self.focus = Some(Target::Open(tile));
		self.draw();
	}

	/// After the radios were read again.
	pub(super) fn switched(&mut self) {
		let (wifi, bluetooth) = (self.is_on(Tile::Wifi), self.is_on(Tile::Bluetooth));
		match &mut self.page {
			Some(Open::Wifi(page)) => {
				page.on = wifi;
				self.wish(Wish::Look);
			}
			Some(Open::Bluetooth(page)) => {
				page.on = bluetooth;
				// The page itself changes right with the click.
				if bluetooth && !self.looked_on {
					// Nothing could be found while it was off.
					self.wish_bluetooth(bt::Wish::Rest);
				}
				self.looked_on = bluetooth;
				self.wish_bluetooth(bt::Wish::Look);
			}
			None => (),
		}
	}

	fn corner(&self) -> (i32, i32) {
		(
			self.start.right - (memphis_core::quick::WIDTH * self.scale) as i32,
			self.start.bottom - (self.layout.height * self.scale) as i32,
		)
	}

	pub(super) fn draw_page(&mut self) {
		let Some(page) = &self.page else {
			return;
		};
		enum View {
			Wifi(wifi::View),
			Bluetooth(bluetooth::View),
		}
		let view = match page {
			Open::Wifi(page) => View::Wifi(page.layout()),
			Open::Bluetooth(page) => View::Bluetooth(page.layout()),
		};
		self.layout = match &view {
			View::Wifi(view) => view.layout.clone(),
			View::Bluetooth(view) => view.layout.clone(),
		};
		self.focus = self.focus.filter(|f| self.layout.area(*f).is_some());
		let (corner, size) = (self.corner(), draw::size(&self.layout));
		let (theme, hover, focus) = (theme(), self.hover, self.focus);
		let _ = self
			.panel
			.show_at(corner, size, self.scale, |canvas| match (page, &view) {
				(Open::Wifi(page), View::Wifi(view)) => {
					draw_wifi::draw(canvas, &theme, page, view, hover, focus);
				}
				(Open::Bluetooth(page), View::Bluetooth(view)) => {
					draw_bluetooth::draw(canvas, &theme, page, view, hover, focus);
				}
				_ => (),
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
			let (id, name, status, kind) = match (page, p.target) {
				(Open::Wifi(page), Target::Wifi(part)) => describe_wifi(page, part),
				(Open::Bluetooth(page), Target::Bluetooth(part)) => describe_bluetooth(page, part),
				_ => continue,
			};
			controls.push(access::Control {
				id,
				name,
				status,
				kind,
				place: place(p.area),
			});
		}
		// Behind the others, so their numbers stay those of the places.
		let words = match (page, &view) {
			(Open::Wifi(page), View::Wifi(view)) => draw_wifi::words(page, view),
			(Open::Bluetooth(page), View::Bluetooth(view)) => draw_bluetooth::words(page, view),
			_ => Vec::new(),
		};
		for (n, name) in words.into_iter().enumerate() {
			controls.push(access::Control {
				id: format!("text-{n}"),
				name,
				status: String::new(),
				kind: access::Kind::Text,
				place: place(Area::default()),
			});
		}
		let content = access::Content {
			name: match page {
				Open::Wifi(_) => "Wi-Fi".into(),
				Open::Bluetooth(_) => "Bluetooth".into(),
			},
			controls,
			focus: focus.and_then(|f| self.layout.places.iter().position(|p| p.target == f)),
		};
		access::show(self.panel.window(), content);
	}

	pub(super) fn press_on_page(&mut self, target: Target, by_key: bool) -> Option<Then> {
		let before = self.before_change()?;
		match (self.page.as_mut()?, target) {
			(Open::Wifi(page), Target::Wifi(part)) => {
				let ask = page.press(part);
				self.after(&before, by_key);
				match ask {
					None => (),
					Some(wifi::Ask::Leave) => {
						self.close_page();
						return None;
					}
					Some(wifi::Ask::Switch(on)) => {
						let _ = self.switch.send((Tile::Wifi, on));
					}
					Some(wifi::Ask::OpenPage) => {
						if wlan::open_page().is_ok() {
							return Some(Then::Close);
						}
					}
					Some(ask) => self.wish(Wish::Ask(ask)),
				}
			}
			(Open::Bluetooth(page), Target::Bluetooth(part)) => {
				let ask = page.press(part);
				self.after(&before, by_key);
				match ask {
					None => (),
					Some(bluetooth::Ask::Leave) => {
						self.close_page();
						return None;
					}
					Some(bluetooth::Ask::Switch(on)) => {
						let _ = self.switch.send((Tile::Bluetooth, on));
					}
					Some(ask) => self.wish_bluetooth(bt::Wish::Ask(ask)),
				}
			}
			_ => (),
		}
		self.draw();
		None
	}

	fn before_change(&self) -> Option<Before> {
		let page = self.page.as_ref()?.get();
		Some(Before {
			step: page.step(),
			error: page.error(),
		})
	}

	/// Moves the keyboard to where it is needed, and reads out what is new.
	fn after(&mut self, before: &Before, by_key: bool) {
		let Some(page) = self.page.as_ref().map(Open::get) else {
			return;
		};
		if page.step() != before.step {
			let go = (by_key && page.step() != 0).then(|| page.go_target());
			self.focus = page.first_focus().or(go);
			self.hover = None;
		}
		if let Some(text) = page.error().filter(|e| before.error.as_ref() != Some(e)) {
			access::announce(self.panel.window(), &text);
		}
	}

	pub fn wifi_news(&mut self, news: News) {
		let Some(before) = self.before_change() else {
			return;
		};
		let Some(Open::Wifi(page)) = &mut self.page else {
			return;
		};
		match news {
			News::State(state) => {
				if state == page.state {
					return;
				}
				page.update(state);
				let name = page.connected().map(|n| n.name.clone());
				self.detail(Tile::Wifi, name);
			}
			News::Joined(profile) => {
				page.joined(&profile);
				access::announce(self.panel.window(), &format!("Connected to {profile}"));
			}
			News::NotJoined(profile, why) => page.not_joined(&profile, why),
		}
		self.after(&before, false);
		self.draw();
	}

	pub fn bluetooth_news(&mut self, news: bt::News) {
		let Some(before) = self.before_change() else {
			return;
		};
		let Some(Open::Bluetooth(page)) = &mut self.page else {
			return;
		};
		// The numbers of the devices change with every new one.
		let id = |page: &bluetooth::Page, target| match target {
			Some(Target::Bluetooth(bluetooth::Part::Device(at))) => page
				.state
				.devices
				.get(at)
				.map(|d: &bluetooth::Device| d.id.clone()),
			_ => None,
		};
		match news {
			bt::News::State(state) => {
				if state == page.state {
					return;
				}
				let (hover, focus) = (id(page, self.hover), id(page, self.focus));
				page.update(state);
				let moved = |id: String| {
					let at = page.state.devices.iter().position(|d| d.id == id);
					at.map(|at| Target::Bluetooth(bluetooth::Part::Device(at)))
				};
				if let Some(id) = hover {
					self.hover = moved(id);
				}
				if let Some(id) = focus {
					self.focus = moved(id);
				}
				let connected = page
					.state
					.devices
					.iter()
					.filter(|d| d.paired && d.connected);
				let names = connected.map(|d| d.name.clone()).collect();
				self.detail(Tile::Bluetooth, radios::connected_name(names));
			}
			bt::News::Asked(id, step) => page.asked(&id, step),
			bt::News::Done(id, worked) => {
				if let Some(name) = page.done(&id, worked) {
					access::announce(self.panel.window(), &format!("Connected to {name}"));
				}
			}
		}
		self.after(&before, false);
		self.draw();
	}

	/// For the tile on the first page.
	fn detail(&mut self, tile: Tile, name: Option<String>) {
		if let Some(tile) = self.radios.iter_mut().find(|r| r.tile == tile && r.on) {
			tile.detail = name.unwrap_or_else(|| "On".into());
		}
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
		if let Some(field) = self.wifi_page().and_then(|p| p.field(part)) {
			change(field);
			self.draw();
		}
	}

	fn wifi_page(&mut self) -> Option<&mut wifi::Page> {
		match &mut self.page {
			Some(Open::Wifi(page)) => Some(page),
			_ => None,
		}
	}

	pub(super) fn click_field(&mut self, part: Part, x: f32) {
		self.focus = Some(Target::Wifi(part));
		let (Some(Open::Wifi(page)), Some(area)) =
			(&self.page, self.layout.area(Target::Wifi(part)))
		else {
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

	/// Asks whether to forget something.
	pub fn right_click(&mut self, x: i32, y: i32) {
		let (x, y) = self.at(x, y);
		if let Some(target) = self.layout.target(x, y) {
			self.ask_forget(target, false);
		}
	}

	fn ask_forget(&mut self, target: Target, by_key: bool) {
		if let (Some(before), Some(page)) = (self.before_change(), &mut self.page) {
			page.get_mut().ask_forget(target);
			self.after(&before, by_key);
			self.draw();
		}
	}

	pub(super) fn scroll_page(&mut self, delta: i16) {
		self.scrolled += i32::from(delta);
		let steps = self.scrolled / WHEEL_DELTA as i32;
		self.scrolled %= WHEEL_DELTA as i32;
		let page = self.page.as_mut().map(Open::get_mut);
		if let Some(page) = page.filter(|p| p.step() == 0 && steps != 0) {
			page.scroll(-steps);
			self.hover = None;
			self.draw();
		}
	}

	/// Goes through the list, also to what isn't on screen yet.
	fn step_in_list(&mut self, down: bool) -> bool {
		let (Some(page), Some(focus)) = (self.page.as_mut().map(Open::get_mut), self.focus) else {
			return false;
		};
		let choices = page.choices();
		let Some(at) = choices.iter().position(|c| *c == focus) else {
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
		self.focus = Some(*to);
		self.draw();
		true
	}

	pub(super) fn page_key(&mut self, key: VIRTUAL_KEY, shift: bool) -> Option<Then> {
		// SAFETY: always works.
		let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
		// AltGr counts as both and types letters.
		let ctrl = held(VK_CONTROL) && !held(VK_MENU);
		let jump = |plain, word| if ctrl { word } else { plain };
		let window = self.panel.window();
		if let Some(part) = self.focused_field() {
			let page = self.wifi_page()?;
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
				VK_RETURN => return self.press_on_page(Target::Wifi(Part::Go), true),
				VK_ESCAPE | VK_TAB | VK_UP | VK_DOWN => return self.move_on(key, shift),
				_ => (),
			}
			return None;
		}
		match (key, self.focus) {
			(VK_RETURN | VK_SPACE, Some(target)) => self.press_on_page(target, true),
			(VK_DELETE, Some(target)) => {
				self.ask_forget(target, true);
				None
			}
			_ => self.move_on(key, shift),
		}
	}

	fn move_on(&mut self, key: VIRTUAL_KEY, shift: bool) -> Option<Then> {
		let way = match key {
			VK_ESCAPE => {
				let back = self.page.as_ref()?.get().back_target();
				return self.press_on_page(back, true);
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
fn describe_wifi(page: &wifi::Page, part: Part) -> (String, String, String, access::Kind) {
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

/// Id, name, status and kind for screen readers.
fn describe_bluetooth(
	page: &bluetooth::Page,
	part: bluetooth::Part,
) -> (String, String, String, access::Kind) {
	use access::Kind;
	use bluetooth::Part;
	let (cancel, go) = page.buttons();
	let card = || page.card().map_or(String::new(), |d| d.name.clone());
	let (id, name, status, kind) = match part {
		Part::Back => ("back", "Back", String::new(), Kind::Button),
		Part::Switch => ("switch", "Bluetooth", String::new(), Kind::Switch(page.on)),
		Part::Disconnect => ("disconnect", "Disconnect", card(), Kind::Button),
		Part::Forget => ("forget", "Forget", card(), Kind::Button),
		Part::TurnOn => ("turn-on", "Turn it on", String::new(), Kind::Button),
		Part::Cancel => ("cancel", cancel, String::new(), Kind::Button),
		Part::Go => ("go", go, String::new(), Kind::Button),
		Part::Device(at) => {
			let Some(device) = page.state.devices.get(at) else {
				return (String::new(), String::new(), String::new(), Kind::Button);
			};
			let mut status = page.detail(device).to_string();
			if let Some(battery) = device.battery.filter(|_| device.connected) {
				status += &format!(", battery {battery}%");
			}
			let id = format!("device-{}", device.name);
			return (id, device.name.clone(), status, Kind::Button);
		}
	};
	(id.into(), name.into(), status, kind)
}
