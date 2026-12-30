use std::collections::HashMap;

use memphis_core::{
	bar::{self, App as Group, Command, HEIGHT, MARGIN, Place, Screen, State, Status, Target},
	geometry::{Rect, WindowId},
};
use memphis_ui::{Panel, Size, theme};
use windows::Win32::{
	Foundation::HWND,
	UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

use crate::{
	CLOCK_TIMER, REST_TIMER, Wm, appbar,
	clock::{self, Clock},
	draw::{AppView, View},
	icons::{Icons, program},
	on_bar_message,
	status::Watcher,
};

/// How long the fonts stay loaded after the last change.
const REST_AFTER_MS: u32 = 3000;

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
}

/// The bar on one monitor.
struct Bar {
	panel: Panel,
	places: Vec<Place>,
	groups: Vec<Group>,
	hover: Option<Target>,
	/// Where explorer lets it go, as top and bottom.
	space: Option<(i32, i32)>,
	bounds: Rect,
	scale: f32,
}

impl Bar {
	fn new() -> Option<Self> {
		let panel = Panel::new("memphis-bar", "Bar", Some(on_bar_message)).ok()?;
		// SAFETY: our own window.
		unsafe {
			let style = GetWindowLongPtrW(panel.window(), GWL_EXSTYLE);
			SetWindowLongPtrW(
				panel.window(),
				GWL_EXSTYLE,
				style | WS_EX_NOACTIVATE.0 as isize,
			);
		}
		Some(Self {
			panel,
			places: Vec::new(),
			groups: Vec::new(),
			hover: None,
			space: None,
			bounds: Rect::default(),
			scale: 1.0,
		})
	}

	fn target(&self, x: i32) -> Option<Target> {
		bar::target(&self.places, x as f32 / self.scale)
	}

	fn close(self) {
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
		for at in 0..self.state.screens.len() {
			self.draw(at);
		}
	}

	fn draw(&mut self, at: usize) {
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
			bar.hover = None;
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
		let view = View {
			theme: theme(),
			screen,
			apps: &apps,
			status: self.status,
			time: &self.clock.time,
			date: &self.clock.date,
			hover: bar.hover,
			focus: None,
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
		// SAFETY: a timer on our own window. Setting it again starts it over.
		unsafe { SetTimer(Some(self.window), REST_TIMER, REST_AFTER_MS, None) };
	}

	/// Nothing changed for a while.
	pub fn rest(&mut self) {
		// SAFETY: our own window and timer.
		let _ = unsafe { KillTimer(Some(self.window), REST_TIMER) };
		for bar in self.bars.values_mut() {
			bar.panel.rest();
		}
	}

	fn find(&mut self, window: HWND) -> Option<(usize, &mut Bar)> {
		let (id, bar) = (self.bars.iter_mut()).find(|(_, b)| b.panel.window() == window)?;
		let at = self.state.screens.iter().position(|s| s.id == *id)?;
		Some((at, bar))
	}

	pub fn mouse_moved(&mut self, window: HWND, x: i32) {
		let Some((at, bar)) = self.find(window) else {
			return;
		};
		let hover = bar.target(x).filter(|t| !matches!(t, Target::More(_)));
		if bar.hover == hover {
			return;
		}
		if bar.hover.is_none() {
			let mut track = TRACKMOUSEEVENT {
				cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
				dwFlags: TME_LEAVE,
				hwndTrack: window,
				dwHoverTime: 0,
			};
			// SAFETY: `track` is a local.
			let _ = unsafe { TrackMouseEvent(&mut track) };
		}
		bar.hover = hover;
		self.draw(at);
	}

	pub fn mouse_left(&mut self, window: HWND) {
		if let Some((at, bar)) = self.find(window)
			&& bar.hover.take().is_some()
		{
			self.draw(at);
		}
	}

	pub fn clicked(&mut self, window: HWND, x: i32) -> Option<Command> {
		let (at, bar) = self.find(window)?;
		let target = bar.target(x)?;
		let app = match target {
			Target::App(app) => bar.groups.get(app).cloned(),
			_ => None,
		};
		let screen = &self.state.screens[at];
		match target {
			Target::Launcher => Some(Command::OpenLauncher(screen.id)),
			Target::Workspace(n) => Some(Command::Workspace(screen.id, n)),
			Target::App(_) => app?.next(screen.active).map(Command::Focus),
			Target::More(_) | Target::Status | Target::Clock => None,
		}
	}

	pub fn middle_clicked(&mut self, window: HWND, x: i32) -> Option<Command> {
		let (at, bar) = self.find(window)?;
		let Target::App(app) = bar.target(x)? else {
			return None;
		};
		let app = bar.groups.get(app)?.clone();
		let focused = app.windows.iter().find(|w| w.focused).map(|w| w.id);
		let active = self.state.screens[at].active;
		focused.or(app.next(active)).map(Command::Close)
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
			self.watcher.change_volume(steps * VOLUME_STEP);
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
	}

	pub fn close(self) {
		for bar in self.bars.into_values() {
			bar.close();
		}
	}
}

fn groups(screen: &Screen, programs: &HashMap<WindowId, String>) -> Vec<Group> {
	screen.apps(|window| programs.get(&window).cloned().unwrap_or_default())
}
