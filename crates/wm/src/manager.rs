//! Keeps the desktop model and the real windows in agreement.

use std::{
	cell::RefCell,
	collections::{HashMap, HashSet},
	ptr,
};

use memphis_core::{
	bar::{Command, State},
	config::{Bind, Config},
	desktop::{Action, Desktop, Placement, Request},
	geometry::{Rect, WindowId},
	parking::Monitor,
	wallpaper::Wallpaper,
};
use windows_sys::Win32::Foundation::{COLORREF, HWND};

use crate::{
	events::{Event, Follow},
	windows::{self, handle, id},
};

/// The action color of the light and dark themes, as 0x00BBGGRR.
const ACTION_LIGHT: COLORREF = 0x00e0_343b;
const ACTION_DARK: COLORREF = 0x00ff_525a;

/// How often to insist when a window doesn't go where it should.
const ATTEMPTS: u8 = 3;
/// How many checks to wait for a program that doesn't respond.
const WAITS: u8 = 60;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
	/// Leaving the maximized state. Its borders can't be measured until then.
	Restoring,
	Placing,
	/// It is where it should be.
	Settled,
	/// It insists on something else.
	Refused,
}

/// Where a window was last sent, and how that went.
struct Sent {
	rect: Rect,
	phase: Phase,
	attempts: u8,
	waits: u8,
	/// How often it was brought back after moving away on its own.
	corrections: u8,
	/// Where it was at the last check.
	seen: Option<Rect>,
}

impl Sent {
	fn is_pending(&self) -> bool {
		matches!(self.phase, Phase::Restoring | Phase::Placing)
	}
}

thread_local! {
	/// What `rescue` needs, kept apart so it also works in a panic.
	static RESCUE: RefCell<Vec<Placement>> = const { RefCell::new(Vec::new()) };
}

/// Puts every window back on screen, for when memphis ends.
pub fn rescue() {
	for p in RESCUE.take() {
		windows::set_border(handle(p.window), None);
		windows::bring_back(handle(p.window), p.rect);
	}
}

pub struct Manager {
	desktop: Desktop,
	config: Config,
	monitors: Vec<Monitor>,
	sent: HashMap<WindowId, Sent>,
	/// Hidden and minimized windows, and where they'd be on screen. They may
	/// still remember a parked place.
	away: HashMap<WindowId, Placement>,
	/// The window being dragged, and its scaling when that began.
	dragged: Option<(WindowId, u32)>,
	bordered: Option<WindowId>,
	color: COLORREF,
	follow: Follow,
	/// What had the keyboard when we last looked.
	foreground: HWND,
	/// Games that don't look fullscreen anymore, maybe only for a moment.
	leaving: HashSet<WindowId>,
}

impl Manager {
	pub fn new(config: Config) -> Self {
		let mut manager = Self {
			desktop: Desktop::new(Vec::new(), config.gaps, config.new_window),
			config,
			monitors: Vec::new(),
			sent: HashMap::new(),
			away: HashMap::new(),
			dragged: None,
			bordered: None,
			color: 0,
			follow: Follow::nothing(),
			foreground: ptr::null_mut(),
			leaving: HashSet::new(),
		};
		manager.refresh_system();
		manager
	}

	/// Takes in everything that is already open.
	pub fn adopt_all(&mut self) {
		for window in windows::all().into_iter().rev() {
			self.adopt(id(window), false);
		}
		self.sync_focus(true);
	}

	/// Monitors, taskbar, scaling or theme changed.
	pub fn refresh_system(&mut self) {
		let monitors = windows::monitors();
		// Can be empty for a moment while screens sleep.
		if !monitors.is_empty() {
			self.monitors = monitors;
			self.desktop.set_monitors(self.monitors.clone());
		}
		self.color = if windows::uses_light_theme() {
			ACTION_LIGHT
		} else {
			ACTION_DARK
		};
		self.sent.clear();
		self.bordered = None;
	}

	pub fn handle(&mut self, events: &[Event]) {
		let focused = self.desktop.focused();
		let mut opened = false;
		for event in events {
			match *event {
				Event::Gone(window) => self.forget_if_gone(window),
				Event::Shown(window) => opened |= self.adopt(window, true),
				Event::DragStarted(window) => {
					self.dragged = Some((window, windows::dpi(handle(window))));
				}
				Event::DragEnded(window) => self.end_drag(window),
				Event::Changed(window) => self.check_foreground(window),
				Event::Focused => (),
			}
		}
		self.away.retain(|w, _| windows::exists(handle(*w)));

		// Windows picks any window after the focused one closes, which could
		// be on another workspace.
		if let Some(window) = focused {
			let game = self.desktop.is_game(window);
			self.forget_if_gone(window);
			if !self.desktop.manages(window) {
				let now = windows::foreground();
				// A game that minimizes itself does so because the user chose
				// another window.
				let chosen = game && windows::is_minimized(handle(window));
				let ours = self.desktop.manages(id(now)) && !self.is_fullscreen(now);
				if windows::is_desktop(now) || id(now) == window || ours && !chosen {
					self.focus_model();
					return;
				}
			}
		}
		self.sync_focus(opened);
	}

	/// Checks on windows that were told to move.
	pub fn verify(&mut self) {
		for window in std::mem::take(&mut self.leaving) {
			if !self.is_fullscreen(handle(window)) {
				self.desktop.set_game(window, false);
			}
		}
		let pending = self.sent.iter().filter(|(_, sent)| sent.is_pending());
		for window in pending.map(|(w, _)| *w).collect::<Vec<_>>() {
			if !self.is_dragged(window) {
				self.check_arrival(window);
			}
		}
	}

	/// Returns what is left for the caller to do.
	pub fn run(&mut self, action: &Action) -> Option<Request> {
		let foreground = windows::foreground();
		let on_window = matches!(
			action,
			Action::CloseWindow
				| Action::FullscreenWindow
				| Action::MaximizeColumn
				| Action::ToggleWindowFloating
				| Action::SwitchColumnWidth
				| Action::MoveColumn(_)
				| Action::MoveColumnToWorkspace(_)
				| Action::MoveColumnToMonitor(_)
		);
		// With an admin window in front, these would hit one behind it.
		if on_window
			&& !windows::is_desktop(foreground)
			&& self.desktop.focused() != Some(id(foreground))
		{
			return None;
		}
		match self.desktop.apply(action) {
			Some(Request::Focus(_)) | None => {
				self.focus_model();
				None
			}
			request => request,
		}
	}

	/// A click in the bar. Returns what is left for the caller to do.
	pub fn command(&mut self, command: Command) -> Option<Request> {
		match self.desktop.command(command)? {
			Request::Focus(_) => {
				self.focus_model();
				None
			}
			request => Some(request),
		}
	}

	/// What the bar shows.
	pub fn state(&self) -> State {
		let mut state = self.desktop.state();
		for screen in &mut state.screens {
			screen.dpi = windows::bar_dpi(screen.dpi, &screen.bounds);
		}
		// It may be one we don't manage, like an admin's.
		let foreground = windows::foreground();
		if self.is_fullscreen(foreground)
			&& let Some(frame) = windows::frame(foreground)
		{
			for screen in &mut state.screens {
				screen.covered |= frame.contains(&screen.bounds);
			}
		}
		state
	}

	pub fn shows_bar(&self, as_shell: bool) -> bool {
		self.config.bar.is_shown(as_shell)
	}

	pub fn wallpaper(&self) -> &Wallpaper {
		&self.config.wallpaper
	}

	pub fn binds(&self) -> &[Bind] {
		&self.config.binds
	}

	pub fn configure(&mut self, config: Config) {
		self.desktop.configure(config.gaps, config.new_window);
		self.config = config;
	}

	/// Whether a fullscreen program has the keyboard.
	pub fn in_game(&self) -> bool {
		self.is_fullscreen(windows::foreground())
	}

	/// Sends every window where it belongs. Returns whether some still have
	/// to be checked on.
	pub fn lay_out(&mut self) -> bool {
		self.accept_changes();
		let placements = self.desktop.placements();
		for p in &placements {
			if self.is_dragged(p.window) {
				continue;
			}
			let window = handle(p.window);
			let last = self.sent.get(&p.window);
			let same = last.filter(|sent| sent.rect == p.rect);
			if same.is_some_and(|sent| sent.phase != Phase::Settled) {
				continue;
			}
			let arrived = windows::frame(window) == Some(p.rect) && !windows::is_maximized(window);
			// An earlier move could still be on its way.
			let corrections = same.map_or(0, |sent| sent.corrections + 1);
			let (phase, corrections) = if arrived && !last.is_some_and(Sent::is_pending) {
				(Phase::Settled, corrections.saturating_sub(1))
			} else if corrections > ATTEMPTS {
				(Phase::Refused, corrections)
			} else {
				(send(window, p.rect), corrections)
			};
			let sent = Sent {
				rect: p.rect,
				phase,
				attempts: 1,
				waits: 0,
				corrections,
				seen: None,
			};
			self.sent.insert(p.window, sent);
		}
		self.raise_floats(&placements);
		self.update_border();
		let away = self.away.values().copied();
		RESCUE.set(self.desktop.rescue().into_iter().chain(away).collect());
		!self.leaving.is_empty() || self.sent.values().any(Sent::is_pending)
	}

	/// Returns whether this window is new and wanted. One that is `opening`
	/// goes to the focused monitor, unless it has a reason to be elsewhere.
	fn adopt(&mut self, window: WindowId, opening: bool) -> bool {
		if self.desktop.manages(window) {
			return false;
		}
		let Some(found) = windows::describe(handle(window)) else {
			return false;
		};
		let bare = !found.has_title_bar && !found.info.resizable;
		let floats = self.config.floats(&found.info) || bare;
		if opening && !found.info.dialog && found.has_title_bar && !self.in_game() {
			self.desktop.open(window, found.rect, floats);
		} else {
			self.desktop.add(window, found.rect, floats);
		}
		if floats && !found.has_title_bar {
			// Splash screens and starting games know where they want to be.
			self.desktop.adjusted(window, found.rect);
		}
		self.away.remove(&window);
		self.check_fullscreen(window);
		true
	}

	fn forget_if_gone(&mut self, window: WindowId) {
		if !self.desktop.manages(window) || windows::is_open(handle(window)) {
			return;
		}
		if windows::exists(handle(window)) {
			let rescued = self.desktop.rescue();
			let place = rescued.into_iter().find(|p| p.window == window);
			self.away.extend(place.map(|p| (window, p)));
		}
		self.desktop.remove(window);
		self.sent.remove(&window);
		self.leaving.remove(&window);
		self.remove_border(window);
	}

	/// Follows the window that really has the keyboard, once it changes. If
	/// a window `opened` without getting it, it gets it now.
	fn sync_focus(&mut self, opened: bool) {
		let window = windows::foreground();
		self.follow.switch_to(window);
		self.adopt(id(window), true);
		let on_desktop = windows::is_desktop(window);
		let changed = window != self.foreground;
		// Not from games, admin windows or the start menu.
		let waits = !changed && self.desktop.manages(id(window)) && !self.is_fullscreen(window);
		if opened && (on_desktop || waits) {
			self.focus_model();
		} else if opened || changed {
			self.foreground = window;
			self.desktop.window_focused(id(window));
		}
	}

	/// Gives the keyboard to the window the model says, or to the desktop.
	fn focus_model(&mut self) {
		windows::focus(self.desktop.focused().map(handle));
		// Can still be the old one, which must not count as a new choice.
		self.foreground = windows::foreground();
		self.follow.switch_to(self.foreground);
	}

	/// The focused window moved, changed size or got maximized.
	fn check_foreground(&mut self, window: WindowId) {
		self.forget_if_gone(window);
		if self.is_dragged(window)
			|| !self.desktop.is_shown(window)
			|| handle(window) != windows::foreground()
		{
			return;
		}
		self.check_fullscreen(window);
		let restoring = |sent: &Sent| sent.phase == Phase::Restoring;
		let known = self.sent.get(&window).is_some_and(|sent| !restoring(sent));
		if known && !self.desktop.is_game(window) && windows::is_maximized(handle(window)) {
			self.desktop.window_focused(window);
			self.desktop.apply(&Action::MaximizeColumn);
		}
	}

	fn check_arrival(&mut self, window: WindowId) {
		self.forget_if_gone(window);
		self.check_fullscreen(window);
		let real = handle(window);
		let frame = windows::frame(real);
		let maximized = windows::is_maximized(real);
		let Some(sent) = self.sent.get_mut(&window) else {
			return;
		};
		if frame == Some(sent.rect) && !maximized {
			sent.phase = Phase::Settled;
			return;
		}
		// A busy program will still get to it.
		if !windows::responds(real) {
			sent.waits += 1;
			if sent.waits > WAITS {
				sent.phase = Phase::Refused;
			}
			return;
		}
		let first_place = sent.phase == Phase::Restoring && !maximized;
		let stable = sent.attempts > 1 && sent.seen == frame;
		if !first_place && (stable || sent.attempts >= ATTEMPTS) {
			sent.phase = Phase::Refused;
			sent.seen = frame;
			if let Some(frame) = frame.filter(|_| !maximized) {
				self.desktop.adjusted(window, frame);
			}
			return;
		}
		sent.attempts = if first_place { 1 } else { sent.attempts + 1 };
		sent.seen = frame;
		sent.phase = send(real, sent.rect);
	}

	/// Takes over what programs did to their windows after they were placed.
	fn accept_changes(&mut self) {
		let settled = self.sent.iter().filter(|(_, sent)| !sent.is_pending());
		for window in settled.map(|(w, _)| *w).collect::<Vec<_>>() {
			let real = handle(window);
			let Some(sent) = self.sent.get_mut(&window) else {
				continue;
			};
			let expected = match sent.phase {
				Phase::Refused => sent.seen,
				_ => Some(sent.rect),
			};
			let frame = windows::frame(real);
			if frame == expected || windows::is_maximized(real) {
				continue;
			}
			if sent.phase == Phase::Refused {
				sent.seen = frame;
			}
			if self.is_dragged(window) {
				continue;
			}
			self.check_fullscreen(window);
			if let Some(frame) = frame {
				self.desktop.adjusted(window, frame);
			}
		}
	}

	fn is_dragged(&self, window: WindowId) -> bool {
		self.dragged.is_some_and(|(w, _)| w == window)
	}

	fn end_drag(&mut self, window: WindowId) {
		let before = self.dragged.take();
		// Its place on screen is news either way.
		self.sent.remove(&window);
		let real = handle(window);
		if windows::is_maximized(real) {
			// Snapped to the top of the screen.
			self.desktop.window_focused(window);
			self.desktop.apply(&Action::MaximizeColumn);
			return;
		}
		// Windows rescales windows that are dragged to a monitor with other
		// scaling, which isn't a size the user picked.
		let rescaled = before.is_some_and(|(_, dpi)| dpi != windows::dpi(real));
		if let Some(rect) = windows::frame(real) {
			if rescaled {
				self.desktop.moved(window, rect);
			} else {
				self.desktop.drag_ended(window, rect);
			}
		}
	}

	fn is_fullscreen(&self, window: HWND) -> bool {
		!windows::is_desktop(window) && windows::is_fullscreen(window, &self.monitors)
	}

	/// Leaves fullscreen programs alone, unless memphis made them that size.
	fn check_fullscreen(&mut self, window: WindowId) {
		let sent = self.sent.get(&window).map(|sent| sent.rect);
		let ours = self.monitors.iter().any(|m| Some(m.bounds) == sent);
		let fullscreen = !ours && self.is_fullscreen(handle(window));
		if !self.desktop.is_game(window) {
			if fullscreen {
				self.desktop.set_game(window, true);
				self.sent.remove(&window);
				self.remove_border(window);
			}
		} else if fullscreen {
			self.leaving.remove(&window);
		} else {
			// Can be in the middle of a resolution change.
			self.leaving.insert(window);
		}
	}

	/// Clicking a tile brings it in front of the floating windows, so it has
	/// to go back behind them.
	fn raise_floats(&self, placements: &[Placement]) {
		let shown = || placements.iter().filter(|p| !p.parked);
		let covers = |p: &Placement| self.monitors.iter().any(|m| m.bounds == p.rect);
		if !shown().any(|p| p.floating) || shown().any(covers) || self.in_game() {
			return;
		}
		let order: Vec<_> = windows::all().into_iter().map(id).collect();
		let depth = |p: &Placement| order.iter().position(|w| *w == p.window);
		let Some(lowest) = shown().filter(|p| p.floating).max_by_key(|p| depth(p)) else {
			return;
		};
		for tile in shown().filter(|p| !p.floating) {
			if depth(tile) < depth(lowest) {
				windows::put_behind(handle(tile.window), handle(lowest.window));
			}
		}
	}

	fn remove_border(&mut self, window: WindowId) {
		if self.bordered == Some(window) {
			windows::set_border(handle(window), None);
			self.bordered = None;
		}
	}

	fn update_border(&mut self) {
		let focused = self.desktop.focused();
		let wanted = focused.filter(|w| !self.desktop.is_game(*w));
		if wanted == self.bordered {
			return;
		}
		if let Some(window) = self.bordered {
			windows::set_border(handle(window), None);
		}
		if let Some(window) = wanted {
			windows::set_border(handle(window), Some(self.color));
		}
		self.bordered = wanted;
	}
}

fn send(window: HWND, rect: Rect) -> Phase {
	if windows::is_maximized(window) {
		windows::unmaximize(window);
		Phase::Restoring
	} else {
		windows::place(window, rect);
		Phase::Placing
	}
}
