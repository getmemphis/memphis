mod icons;

use std::{
	collections::HashMap,
	time::{Duration, Instant},
};

use memphis_core::{
	bar::{self, App as Group, Command, HEIGHT, MARGIN, Place, Screen, State, Status, Tab, Target},
	geometry::{Rect, WindowId},
	tray::{Applied, Click, Grid, Kept, Request, Tray},
};
use memphis_ui::sound::{Effect, play};
use memphis_ui::{Panel, Size, access, theme};
use windows::Win32::{
	Foundation::{HWND, POINT},
	UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

use crate::{
	CLOCK_TIMER, GRID_TIMER, POPUP_TIMER, REST_TIMER, Wm, appbar,
	clock::{self, Clock},
	draw::{AppView, TrayView, View},
	grid::{self, IconView},
	icons::{Icons, program},
	on_bar_message, on_grid_message, on_tray_message,
	popup::{self, Level},
	quick::Quick,
	status::Watcher,
	tray::{self, Look, Receiver},
};

/// How long the fonts stay loaded after the last change.
const REST_AFTER_MS: u32 = 3000;

/// Brightness that changes this soon after the charger isn't from a key.
const CHARGER: Duration = Duration::from_secs(1);
/// How long a popup stays after the last change.
const POPUP_MS: u32 = 1500;

/// What a yellow dot means, for screen readers.
const NOTICE: &str = "new notification";

/// Explorer usually takes care of these.
const SOUND_KEYS: [VIRTUAL_KEY; 3] = [VK_VOLUME_MUTE, VK_VOLUME_DOWN, VK_VOLUME_UP];

/// How much one step of the wheel changes the volume, in percent.
const VOLUME_STEP: f32 = 2.0;

pub struct App {
	wm: Wm,
	/// Our window that is never shown.
	window: HWND,
	/// There is no explorer that looks after the space of the bar.
	as_shell: bool,
	state: State,
	bars: HashMap<isize, Bar>,
	/// Which program each window belongs to.
	programs: HashMap<WindowId, String>,
	icons: Icons,
	watcher: Watcher,
	status: Status,
	clock: Clock,
	/// Of the wheel, less than a full step.
	scrolled: f32,
	/// Shows the volume. Made when it is first needed.
	popup: Option<Panel>,
	/// Once Windows said it.
	brightness: Option<u8>,
	charger_changed: Option<Instant>,
	quick: Quick,
	/// Only as the shell, explorer has its own.
	_receiver: Option<Receiver>,
	tray: Tray,
	kept: Kept,
	/// Of every icon, by its slot.
	looks: HashMap<u32, Look>,
	grid: Option<icons::Open>,
	/// The text about an icon, and which one it is about.
	label: Option<(Panel, Option<u32>)>,
	/// The icon below a pressed mouse button.
	held: Option<icons::Held>,
	/// To tell double clicks.
	last_click: Option<(u32, Instant)>,
}

/// The bar on one monitor.
struct Bar {
	panel: Panel,
	places: Vec<Place>,
	/// Slots of the icons on the bar, and of those in its grid.
	kept: Vec<u32>,
	others: Vec<u32>,
	groups: Vec<Group>,
	hover: Option<Target>,
	/// Has the keyboard.
	focus: Option<Target>,
	/// Where explorer lets it go, as top and bottom.
	space: Option<(i32, i32)>,
	bounds: Rect,
	/// Of what is drawn, in pixels on the desktop.
	top: i32,
	scale: f32,
}

/// Clicks on it don't take the keyboard from another window.
fn quiet_panel(class: &str, title: &str, handler: WNDPROC) -> Option<Panel> {
	let panel = Panel::new(class, title, handler).ok()?;
	// SAFETY: our own window.
	unsafe {
		let style = GetWindowLongPtrW(panel.window(), GWL_EXSTYLE);
		SetWindowLongPtrW(
			panel.window(),
			GWL_EXSTYLE,
			style | WS_EX_NOACTIVATE.0 as isize,
		);
	}
	Some(panel)
}

impl Bar {
	fn new() -> Option<Self> {
		let panel = quiet_panel("memphis-bar", "Bar", Some(on_bar_message))?;
		Some(Self {
			panel,
			places: Vec::new(),
			kept: Vec::new(),
			others: Vec::new(),
			groups: Vec::new(),
			hover: None,
			focus: None,
			space: None,
			bounds: Rect::default(),
			top: 0,
			scale: 1.0,
		})
	}

	/// Of what is drawn, in pixels on the desktop.
	fn left(&self) -> i32 {
		self.bounds.x + (MARGIN as f32 * self.scale) as i32
	}

	/// Whether this is on its monitor.
	fn covers(&self, (x, y): (i32, i32)) -> bool {
		let bounds = self.bounds;
		self.panel.is_shown()
			&& (bounds.x..bounds.right()).contains(&x)
			&& (bounds.y..bounds.bottom()).contains(&y)
	}

	fn is_at(&self, y: i32) -> bool {
		(self.top..self.top + (HEIGHT as f32 * self.scale) as i32).contains(&y)
	}

	fn target(&self, x: i32) -> Option<Target> {
		bar::target(&self.places, x as f32 / self.scale)
	}

	fn close(self) {
		access::hidden(self.panel.window());
		if self.space.is_some() {
			appbar::release(self.panel.window());
		}
		// SAFETY: our own window.
		let _ = unsafe { DestroyWindow(self.panel.window()) };
	}
}

impl App {
	pub fn new(wm: Wm, window: HWND, as_shell: bool) -> Self {
		let watcher = Watcher::new(window);
		if as_shell {
			for key in SOUND_KEYS {
				// SAFETY: our own window. Whoever has the key already keeps it.
				let _ = unsafe {
					RegisterHotKey(
						Some(window),
						key.0.into(),
						HOT_KEY_MODIFIERS(0),
						key.0.into(),
					)
				};
			}
		}
		Self {
			wm,
			window,
			as_shell,
			state: State::default(),
			bars: HashMap::new(),
			programs: HashMap::new(),
			icons: Icons::default(),
			status: watcher.read(),
			watcher,
			clock: clock::now(),
			scrolled: 0.0,
			popup: None,
			brightness: None,
			charger_changed: None,
			quick: Quick::default(),
			_receiver: as_shell
				.then(|| Receiver::new(Some(on_tray_message)))
				.flatten(),
			tray: Tray::default(),
			kept: icons::read_kept(),
			looks: HashMap::new(),
			grid: None,
			label: None,
			held: None,
			last_click: None,
		}
	}

	pub fn wm(&self) -> Wm {
		self.wm
	}

	pub fn window(&self) -> HWND {
		self.window
	}

	/// Returns whether it was meant for us.
	pub fn update(&mut self, from: usize, state: State) -> bool {
		if from != self.wm.window.0 as usize {
			return false;
		}
		let windows = state.screens.iter().flat_map(|s| &s.windows);
		let programs = windows.map(|w| {
			let known = self.programs.remove(&w.id);
			(w.id, known.unwrap_or_else(|| program(w.id)))
		});
		self.programs = programs.collect();
		let gone: Vec<isize> = (self.bars.keys().copied())
			.filter(|id| state.screens.iter().all(|s| s.id != *id))
			.collect();
		for id in gone {
			if let Some(bar) = self.bars.remove(&id) {
				bar.close();
			}
			if self.grid.as_ref().is_some_and(|g| g.monitor == id) {
				self.drop_grid();
			}
		}
		let old = std::mem::replace(&mut self.state, state);
		for at in 0..self.state.screens.len() {
			if !old.screens.contains(&self.state.screens[at]) {
				self.draw(at);
			}
		}
		true
	}

	fn draw_all(&mut self) {
		self.forget_closed();
		for at in 0..self.state.screens.len() {
			self.draw_bar(at);
		}
	}

	fn draw(&mut self, at: usize) {
		match self.forget_closed() {
			true => self.draw_all(),
			false => self.draw_bar(at),
		}
	}

	fn draw_bar(&mut self, at: usize) {
		// Of this monitor, and goes with the bar.
		let id = self.state.screens[at].id;
		let has_grid = self.grid.as_ref().is_some_and(|g| g.monitor == id);
		if has_grid && self.state.screens[at].covered {
			self.drop_grid();
		}
		let (kept, others) = self.tray.split(&self.kept);
		let away = self.dragged();
		// To drag one back, even if it was the last one.
		let more = !others.is_empty() || away.is_some();
		let drop_at = self.drop_gap(id);
		let screen = &self.state.screens[at];
		let bar = match self.bars.entry(screen.id) {
			std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
			std::collections::hash_map::Entry::Vacant(e) => match Bar::new() {
				Some(bar) => e.insert(bar),
				None => return,
			},
		};
		let scale = screen.dpi as f32 / 96.0;
		if screen.covered {
			(bar.hover, bar.focus) = (None, None);
			access::hidden(bar.panel.window());
			if bar.panel.is_shown() {
				bar.panel.hide();
			}
			return;
		}
		if !self.as_shell && (bar.space.is_none() || bar.bounds != screen.bounds) {
			let tall = (HEIGHT + MARGIN) * screen.dpi as i32 / 96;
			bar.space = Some(appbar::claim(bar.panel.window(), screen.bounds, tall));
		}
		(bar.bounds, bar.scale) = (screen.bounds, scale);
		bar.groups = groups(screen, &self.programs);
		// What it was on can be gone.
		(bar.kept, bar.others) = (kept, others);
		bar.focus = bar.focus.map(|focus| match focus {
			Target::App(app) if app >= bar.groups.len() => Target::Workspace(screen.active),
			Target::Workspace(n) if screen.workspaces().iter().all(|(tab, _)| *tab != n) => {
				Target::Workspace(screen.active)
			}
			Target::Arrow if more => focus,
			Target::Kept(at) if at < bar.kept.len() => focus,
			Target::Arrow | Target::Kept(_) => match bar.kept.len() {
				0 if more => Target::Arrow,
				0 => Target::Status,
				count => Target::Kept(count - 1),
			},
			other => other,
		});

		let pixels = (36.0 * scale).ceil() as i32;
		for group in &bar.groups {
			self.icons.want(self.window, &group.name, pixels);
		}
		let apps: Vec<_> = (bar.groups.iter())
			.map(|group| AppView {
				name: clock::file_name(&group.name),
				icon: self.icons.get(&group.name),
				focused: group.is_focused(),
			})
			.collect();
		let icons = views(&self.tray, &self.looks, &bar.kept, away);
		let view = View {
			theme: theme(),
			screen,
			apps: &apps,
			tray: TrayView {
				kept: &icons,
				more,
				dot: dots(&self.tray, &bar.others),
				open: has_grid,
				gap: drop_at,
				scale,
			},
			status: self.status,
			time: &self.clock.time,
			date: &self.clock.date,
			hover: bar.hover,
			open: self.quick.is_open() && screen.focused,
			focus: bar.focus,
		};
		let margin = MARGIN * screen.dpi as i32 / 96;
		let bottom = bar
			.space
			.map_or(screen.bounds.bottom(), |(_, bottom)| bottom);
		let place = (
			screen.bounds.x + margin,
			bottom - margin - HEIGHT * screen.dpi as i32 / 96,
		);
		let size = Size {
			w: (screen.bounds.w - 2 * margin) as f32 / scale,
			h: HEIGHT as f32,
		};
		let mut places = Vec::new();
		let _ = bar.panel.show_at(place, size, scale, |canvas| {
			view.draw(canvas, size.w);
			places = view.places(canvas, size.w);
		});
		bar.places = places;
		// Without space on the bar, they come first in the grid.
		let shown = |p: &&Place| matches!(p.target, Target::Kept(_));
		let shown = bar.places.iter().filter(shown).count();
		let moved = bar.kept.split_off(shown);
		bar.others.splice(0..0, moved);
		bar.top = place.1;
		let controls = (bar.places.iter())
			.map(|p| {
				if let Target::Kept(at) = p.target {
					let (left, top) = (place.0 as f32 + p.x * scale, place.1 as f32);
					let size = (p.w * scale, size.h * scale);
					return icon_control(&self.tray, &self.looks, bar.kept[at], (left, top), size);
				}
				let (id, name, mut status) = describe(p.target, screen, &apps, &bar.groups);
				if p.target == Target::Arrow && dots(&self.tray, &bar.others) {
					status = NOTICE.into();
				}
				let (name, kind) = match p.target {
					Target::Status => (self.status.describe(), access::Kind::Button),
					Target::Clock => (
						format!("{} {}", self.clock.time, self.clock.date),
						access::Kind::Text,
					),
					Target::More(_) => (name, access::Kind::Text),
					_ => (name, access::Kind::Button),
				};
				access::Control {
					id,
					name,
					status,
					kind,
					place: access::Place {
						left: f64::from(place.0) + f64::from(p.x * scale),
						top: f64::from(place.1),
						width: f64::from(p.w * scale),
						height: f64::from(size.h * scale),
					},
				}
			})
			.collect();
		let focus = (bar.focus).and_then(|f| bar.places.iter().position(|p| p.target == f));
		access::show(
			bar.panel.window(),
			access::Content {
				name: "Bar".into(),
				controls,
				focus,
			},
		);
		// SAFETY: a timer on our own window. Setting it again starts it over.
		unsafe { SetTimer(Some(self.window), REST_TIMER, REST_AFTER_MS, None) };
		if has_grid {
			self.draw_grid();
		}
	}

	/// Nothing changed for a while.
	pub fn rest(&mut self) {
		// SAFETY: our own window and timer.
		let _ = unsafe { KillTimer(Some(self.window), REST_TIMER) };
		for bar in self.bars.values_mut() {
			bar.panel.rest();
		}
		if let Some(open) = &mut self.grid {
			open.panel.rest();
		}
		if let Some((label, Some(_))) = &mut self.label {
			label.rest();
		}
	}

	fn find(&mut self, window: HWND) -> Option<(usize, &mut Bar)> {
		let (id, bar) = (self.bars.iter_mut()).find(|(_, b)| b.panel.window() == window)?;
		let at = self.state.screens.iter().position(|s| s.id == *id)?;
		Some((at, bar))
	}

	pub fn mouse_moved(&mut self, window: HWND, x: i32) {
		if self.drag() {
			return;
		}
		let Some((at, bar)) = self.find(window) else {
			return;
		};
		let hover = bar.target(x).filter(|t| !matches!(t, Target::More(_)));
		if bar.hover == hover {
			return;
		}
		if bar.hover.is_none() {
			track(window);
		}
		bar.hover = hover;
		self.draw(at);
		self.label_hovered();
	}

	pub fn mouse_left(&mut self, window: HWND) {
		if let Some((at, bar)) = self.find(window)
			&& bar.hover.take().is_some()
		{
			self.draw(at);
			self.label_hovered();
		}
	}

	pub fn mouse_down(&mut self, window: HWND, x: i32) {
		if let Some((_, bar)) = self.find(window)
			&& let Some(Target::Kept(at)) = bar.target(x)
			&& let Some(slot) = bar.kept.get(at).copied()
		{
			self.hold(window, slot);
		}
	}

	pub fn clicked(&mut self, window: HWND, x: i32) -> Option<Command> {
		if self.release() {
			return None;
		}
		let target = self.find(window)?.1.target(x)?;
		// The button went down elsewhere, or it was dragged.
		if let Target::Kept(_) = target {
			return None;
		}
		self.press(window, target)
	}

	pub fn middle_clicked(&mut self, window: HWND, x: i32) -> Option<Command> {
		let target = self.find(window)?.1.target(x)?;
		if let Target::Kept(at) = target {
			let slot = *self.find(window)?.1.kept.get(at)?;
			self.click_icon(slot, Click::Middle, cursor());
			return None;
		}
		self.close_window(window, target)
	}

	pub fn right_clicked(&mut self, window: HWND, x: i32) {
		if let Some((_, bar)) = self.find(window)
			&& let Some(Target::Kept(at)) = bar.target(x)
			&& let Some(slot) = bar.kept.get(at).copied()
		{
			self.click_icon(slot, Click::Right, cursor());
		}
	}

	/// From a screen reader, with the number of the control.
	pub fn pressed(&mut self, window: HWND, control: usize) -> Option<Command> {
		let target = self.find(window)?.1.places.get(control)?.target;
		self.press(window, target)
	}

	fn press(&mut self, window: HWND, target: Target) -> Option<Command> {
		let (at, bar) = self.find(window)?;
		let app = match target {
			Target::App(app) => bar.groups.get(app).cloned(),
			_ => None,
		};
		let slot = match target {
			Target::Kept(at) => bar.kept.get(at).copied(),
			_ => None,
		};
		let screen = &self.state.screens[at];
		match target {
			Target::Launcher => Some(Command::OpenLauncher(screen.id)),
			Target::Workspace(n) => {
				if n != screen.active {
					play(Effect::Workspace);
				}
				Some(Command::Workspace(screen.id, n))
			}
			Target::App(_) => app?.next(screen.active).map(Command::Focus),
			Target::Status => {
				let id = screen.id;
				self.toggle_quick(id);
				None
			}
			Target::Arrow => {
				let id = screen.id;
				self.toggle_grid(id);
				None
			}
			// With the keyboard or a screen reader, the mouse is elsewhere.
			Target::Kept(_) => {
				self.use_icon(slot?, Click::Enter);
				None
			}
			Target::More(_) | Target::Clock => None,
		}
	}

	fn close_window(&mut self, window: HWND, target: Target) -> Option<Command> {
		let (at, bar) = self.find(window)?;
		let Target::App(app) = target else {
			return None;
		};
		let app = bar.groups.get(app)?.clone();
		let focused = app.windows.iter().find(|w| w.focused).map(|w| w.id);
		let active = self.state.screens[at].active;
		focused.or(app.next(active)).map(Command::Close)
	}

	/// Returns the window that should get the keyboard.
	pub fn focus(&mut self, monitor: isize) -> Option<HWND> {
		let at = self.state.screens.iter().position(|s| s.id == monitor)?;
		let active = self.state.screens[at].active;
		let bar = self.bars.get_mut(&monitor)?;
		if !bar.panel.is_shown() {
			return None;
		}
		bar.focus = Some(Target::Workspace(active));
		let window = bar.panel.window();
		self.draw(at);
		Some(window)
	}

	pub fn toggle_quick(&mut self, monitor: isize) {
		let Some(bar) = self.bars.get(&monitor).filter(|b| b.panel.is_shown()) else {
			return;
		};
		let margin = (MARGIN as f32 * bar.scale) as i32;
		let place = Rect {
			x: bar.bounds.x + margin,
			y: bar.top,
			w: bar.bounds.w - 2 * margin,
			h: (HEIGHT as f32 * bar.scale) as i32,
		};
		self.quick
			.toggle(self.window, place, bar.bounds.y, bar.scale);
	}

	pub fn quick_opened(&mut self, window: HWND) {
		self.quick.opened(window);
		self.draw_all();
	}

	pub fn stay_awake(&mut self, awake: bool) {
		self.quick.stay_awake(awake);
	}

	pub fn unfocus(&mut self, window: HWND) {
		if let Some((at, bar)) = self.find(window)
			&& bar.focus.take().is_some()
		{
			self.draw(at);
			self.label_hovered();
		}
	}

	/// `back` is whether Shift is held.
	pub fn key(&mut self, window: HWND, key: VIRTUAL_KEY, back: bool) -> Option<Command> {
		let (at, bar) = self.find(window)?;
		if key == VK_ESCAPE {
			// There may be no window that takes the keyboard.
			bar.focus = None;
			self.draw(at);
			self.label_hovered();
			return Some(Command::Leave);
		}
		let Some(focus) = bar.focus else {
			// Quick settings gave the keyboard back.
			bar.focus = Some(Target::Status);
			self.draw(at);
			return None;
		};
		let to = match key {
			VK_LEFT => bar::neighbour(&bar.places, focus, false),
			VK_RIGHT => bar::neighbour(&bar.places, focus, true),
			VK_TAB => bar::neighbour(&bar.places, focus, !back),
			VK_HOME => bar.places.first().map(|p| p.target),
			VK_END => bar.places.last().map(|p| p.target),
			VK_RETURN | VK_SPACE if focus == Target::Arrow => {
				let id = self.state.screens[at].id;
				self.toggle_grid(id);
				self.focus_grid();
				return None;
			}
			VK_RETURN | VK_SPACE => return self.press(window, focus),
			VK_P => {
				if let Target::Kept(at) = focus
					&& let Some(slot) = bar.kept.get(at).copied()
				{
					self.keep_or_remove(window, slot);
					self.label_hovered();
				}
				return None;
			}
			VK_DELETE => return self.close_window(window, focus),
			VK_UP | VK_DOWN if focus == Target::Status => {
				let step = if key == VK_UP {
					VOLUME_STEP
				} else {
					-VOLUME_STEP
				};
				self.change_volume(step);
				return None;
			}
			_ => return None,
		};
		bar.focus = to;
		self.draw(at);
		self.label_hovered();
		None
	}

	/// The menu key or Shift+F10.
	pub fn menu_key(&mut self, window: HWND) {
		if let Some((_, bar)) = self.find(window)
			&& let Some(Target::Kept(at)) = bar.focus
			&& let Some(slot) = bar.kept.get(at).copied()
		{
			self.use_icon(slot, Click::Menu);
		}
	}

	pub fn wheel(&mut self, window: HWND, delta: i16) {
		let over = self.find(window).and_then(|(_, bar)| bar.hover);
		if over != Some(Target::Status) {
			return;
		}
		self.scrolled += f32::from(delta) / WHEEL_DELTA as f32;
		let steps = self.scrolled.trunc();
		self.scrolled -= steps;
		if steps != 0.0 {
			self.change_volume(steps * VOLUME_STEP);
		}
	}

	pub fn sound_key(&mut self, key: VIRTUAL_KEY) {
		match key {
			VK_VOLUME_UP => self.change_volume(VOLUME_STEP),
			VK_VOLUME_DOWN => self.change_volume(-VOLUME_STEP),
			_ => {
				self.watcher.sound.toggle_mute();
				self.show_volume();
			}
		}
	}

	fn change_volume(&mut self, percent: f32) {
		self.watcher.sound.change_volume(percent);
		self.show_volume();
	}

	fn show_volume(&mut self) {
		self.status_changed();
		if let Some(volume) = self.status.volume {
			let output = self.watcher.sound.output_name();
			self.show_popup(&Level::Volume(volume, &output));
		}
	}

	/// The keys for this work without us, but only explorer would show it.
	pub fn brightness_changed(&mut self, percent: u8) {
		let before = self.brightness.replace(percent);
		// The charger can change it too, and quick settings show it themselves.
		let own = self.charger_changed.is_some_and(|t| t.elapsed() < CHARGER);
		if self.as_shell && before.is_some_and(|b| b != percent) && !own && !self.quick.is_open() {
			self.show_popup(&Level::Brightness(percent));
		}
	}

	/// On the monitor in use, unless a fullscreen program covers it.
	fn show_popup(&mut self, level: &Level) {
		let Some(screen) = self.state.screens.iter().find(|s| s.focused) else {
			return;
		};
		let Some(bar) = self.bars.get(&screen.id).filter(|b| b.panel.is_shown()) else {
			return;
		};
		if self.popup.is_none() {
			self.popup = quiet_panel(
				"memphis-popup",
				"Volume and brightness",
				Some(on_bar_message),
			);
		}
		let Some(panel) = &mut self.popup else {
			return;
		};
		let width = (popup::SIZE.w * bar.scale) as i32;
		let place = (
			screen.bounds.x + (screen.bounds.w - width) / 2,
			bar.top - ((popup::SIZE.h + popup::GAP) * bar.scale) as i32,
		);
		let _ = panel.show_at(place, popup::SIZE, bar.scale, |canvas| {
			popup::draw(canvas, &theme(), level);
		});
		access::announce(bar.panel.window(), &level.text());
		// SAFETY: a timer on our own window. Setting it again starts it over.
		unsafe { SetTimer(Some(self.window), POPUP_TIMER, POPUP_MS, None) };
	}

	pub fn hide_popup(&mut self) {
		// SAFETY: our own window and timer.
		let _ = unsafe { KillTimer(Some(self.window), POPUP_TIMER) };
		if let Some(panel) = &mut self.popup {
			panel.hide();
		}
	}

	/// Explorer moved things around.
	pub fn space_changed(&mut self) {
		for bar in self.bars.values_mut() {
			bar.bounds = Rect::default();
		}
		self.draw_all();
	}

	pub fn icons_arrived(&mut self) {
		self.icons.arrived();
		self.draw_all();
	}

	pub fn status_changed(&mut self) {
		let status = self.watcher.read();
		if status != self.status {
			let charging = |s: &Status| s.battery.map(|b| b.charging);
			if charging(&status) != charging(&self.status) {
				self.charger_changed = Some(Instant::now());
			}
			self.status = status;
			self.draw_all();
		}
	}

	pub fn settings_changed(&mut self) {
		self.clock = clock::now();
		self.draw_all();
	}

	/// Shows the time, and waits for the next minute.
	pub fn tick(&mut self) {
		let now = clock::now();
		// SAFETY: a timer on our own window.
		unsafe { SetTimer(Some(self.window), CLOCK_TIMER, now.next_ms, None) };
		if (&now.time, &now.date) != (&self.clock.time, &self.clock.date) {
			self.clock = now;
			self.draw_all();
		}
		// Some batteries don't say when they change.
		self.status_changed();
	}

	pub fn close(self) {
		for panel in self.popup.iter().chain(self.label.iter().map(|(p, _)| p)) {
			// SAFETY: our own window.
			let _ = unsafe { DestroyWindow(panel.window()) };
		}
		for bar in self.bars.into_values() {
			bar.close();
		}
	}
}

/// An icon for screen readers, with its place in pixels.
fn icon_control(
	tray: &Tray,
	looks: &HashMap<u32, Look>,
	slot: u32,
	(left, top): (f32, f32),
	(width, height): (f32, f32),
) -> access::Control {
	access::Control {
		id: format!("tray-{slot}"),
		name: label_text(tray, looks, slot),
		status: if dots(tray, &[slot]) { NOTICE } else { "" }.into(),
		kind: access::Kind::Button,
		place: access::Place {
			left: left.into(),
			top: top.into(),
			width: width.into(),
			height: height.into(),
		},
	}
}

/// Whether one of them has a notification.
fn dots(tray: &Tray, slots: &[u32]) -> bool {
	(slots.iter()).any(|slot| tray.get(*slot).is_some_and(|icon| icon.dot))
}

fn views<'a>(
	tray: &Tray,
	looks: &'a HashMap<u32, Look>,
	slots: &[u32],
	away: Option<u32>,
) -> Vec<IconView<'a>> {
	(slots.iter())
		.map(|slot| {
			let look = looks.get(slot);
			IconView {
				// Only needed without a picture, and slow.
				name: (look.filter(|l| l.image.is_none())).map_or("", Look::name),
				image: look.and_then(|l| l.image.as_ref()),
				away: away == Some(*slot),
				dot: dots(tray, &[*slot]),
			}
		})
		.collect()
}

fn label_text(tray: &Tray, looks: &HashMap<u32, Look>, slot: u32) -> String {
	let (Some(icon), Some(look)) = (tray.get(slot), looks.get(&slot)) else {
		return String::new();
	};
	let (name, rest) = look.label(&icon.tip);
	match rest.as_str() {
		"" => name,
		rest => format!("{name}, {rest}"),
	}
}

fn cursor() -> (i32, i32) {
	let mut at = POINT::default();
	// SAFETY: `at` is a local.
	let _ = unsafe { GetCursorPos(&mut at) };
	(at.x, at.y)
}

/// Asks for a message when the mouse leaves.
fn track(window: HWND) {
	let mut track = TRACKMOUSEEVENT {
		cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
		dwFlags: TME_LEAVE,
		hwndTrack: window,
		dwHoverTime: 0,
	};
	// SAFETY: `track` is a local.
	let _ = unsafe { TrackMouseEvent(&mut track) };
}

/// Id, name and status for screen readers.
fn describe(
	target: Target,
	screen: &Screen,
	apps: &[AppView],
	groups: &[Group],
) -> (String, String, String) {
	let (id, name, status) = match target {
		Target::Launcher => ("launcher".into(), "Launcher".into(), ""),
		Target::Workspace(n) => {
			let tab = screen
				.workspaces()
				.iter()
				.find(|(tab, _)| *tab == n)
				.map(|t| t.1);
			let status = match tab {
				Some(Tab::Active) => "active",
				Some(Tab::Empty) => "empty",
				_ => "",
			};
			(format!("workspace-{n}"), format!("Workspace {n}"), status)
		}
		Target::App(at) => {
			let name = match (apps[at].name, groups[at].windows.len()) {
				("", _) => "Unknown app".into(),
				(name, 1) => name.into(),
				(name, count) => format!("{name}, {count} windows"),
			};
			let status = if apps[at].focused { "in front" } else { "" };
			(format!("app-{}", groups[at].name), name, status)
		}
		Target::More(count) => ("more".into(), format!("{count} more apps"), ""),
		Target::Arrow => ("tray".into(), "Background apps".into(), ""),
		// Filled in by the caller.
		Target::Kept(_) => Default::default(),
		Target::Status => ("status".into(), String::new(), ""),
		Target::Clock => ("clock".into(), String::new(), ""),
	};
	(id, name, status.into())
}

fn groups(screen: &Screen, programs: &HashMap<WindowId, String>) -> Vec<Group> {
	screen.apps(|window| programs.get(&window).cloned().unwrap_or_default())
}
