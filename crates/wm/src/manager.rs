//! Keeps the desktop model and the real windows in agreement.

use std::{cell::RefCell, collections::HashMap};

use memphis_core::{
	config::Config,
	desktop::{Action, Desktop, Placement},
	geometry::{Rect, WindowId},
	parking::Monitor,
};
use windows_sys::Win32::Foundation::COLORREF;

use crate::{
	events::{Event, Follow},
	windows::{self, handle, id},
};

/// The action color of the light and dark themes, as 0x00BBGGRR.
const ACTION_LIGHT: COLORREF = 0x00e0_343b;
const ACTION_DARK: COLORREF = 0x00ff_525a;

/// How often to insist when a window doesn't go where it should.
const ATTEMPTS: u8 = 3;

/// Where a window was last sent.
struct Sent {
	rect: Rect,
	attempts: u8,
	/// Still leaving the maximized state. Its borders can't be measured yet,
	/// so it is placed in the next round.
	restoring: bool,
}

thread_local! {
	/// What `rescue` needs, kept apart so it also works in a panic.
	static RESCUE: RefCell<Vec<Placement>> = const { RefCell::new(Vec::new()) };
}

/// Puts every window back on screen, for when memphis ends.
pub fn rescue() {
	for p in RESCUE.take() {
		windows::set_border(handle(p.window), None);
		windows::place(handle(p.window), p.rect);
	}
}

pub struct Manager {
	desktop: Desktop,
	config: Config,
	monitors: Vec<Monitor>,
	sent: HashMap<WindowId, Sent>,
	dragged: Option<WindowId>,
	bordered: Option<WindowId>,
	color: COLORREF,
	follow: Follow,
}

impl Manager {
	pub fn new(config: Config) -> Self {
		let monitors = windows::monitors();
		let mut manager = Self {
			desktop: Desktop::new(monitors.clone(), config.gaps, config.new_window),
			config,
			monitors,
			sent: HashMap::new(),
			dragged: None,
			bordered: None,
			color: 0,
			follow: Follow::nothing(),
		};
		manager.refresh_system();
		manager
	}

	/// Takes in everything that is already open.
	pub fn adopt_all(&mut self) {
		for window in windows::all().into_iter().rev() {
			self.adopt(id(window));
		}
		self.sync_focus();
	}

	/// Monitors, taskbar, scaling or theme changed.
	pub fn refresh_system(&mut self) {
		self.monitors = windows::monitors();
		self.desktop.set_monitors(self.monitors.clone());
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
		for event in events {
			match *event {
				Event::Gone(window) => self.forget_if_gone(window),
				Event::Shown(window) => self.adopt(window),
				Event::DragStarted(window) => self.dragged = Some(window),
				Event::DragEnded(window) => {
					self.dragged = None;
					self.take_over_size(window);
				}
				Event::Changed(window) if self.dragged != Some(window) => self.check(window),
				Event::Changed(_) | Event::Focused => (),
			}
		}
		// Windows picks any window after the focused one closes, which could
		// be on another workspace.
		if let Some(window) = focused {
			self.forget_if_gone(window);
			if !self.desktop.manages(window) {
				self.focus_model();
				return;
			}
		}
		self.sync_focus();
	}

	/// Checks where windows ended up. Ones that refuse a size keep their own.
	pub fn verify(&mut self) {
		for window in self.sent.keys().copied().collect::<Vec<_>>() {
			if self.dragged != Some(window) {
				self.check(window);
			}
		}
	}

	/// Sends every window where it belongs. Returns whether any had to move.
	pub fn lay_out(&mut self) -> bool {
		let mut moved = false;
		for p in self.desktop.placements() {
			let window = handle(p.window);
			let mut sent = Sent {
				rect: p.rect,
				attempts: 0,
				restoring: false,
			};
			if self.dragged != Some(p.window) && windows::frame(window) != Some(p.rect) {
				sent.attempts = match self.sent.get(&p.window) {
					Some(last) if last.rect == p.rect => last.attempts + 1,
					_ => 1,
				};
				if sent.attempts > ATTEMPTS {
					continue;
				}
				sent.restoring = windows::is_maximized(window);
				if sent.restoring {
					windows::unmaximize(window);
				} else {
					windows::place(window, p.rect);
				}
				moved = true;
			}
			self.sent.insert(p.window, sent);
		}
		self.update_border();
		RESCUE.set(self.desktop.rescue());
		moved
	}

	fn adopt(&mut self, window: WindowId) {
		if self.desktop.manages(window) {
			return;
		}
		let Some(found) = windows::describe(handle(window)) else {
			return;
		};
		let floats =
			self.config.floats(&found.info) || !found.has_title_bar && !found.info.resizable;
		self.desktop.add(window, found.rect, floats);
		if floats && !found.has_title_bar {
			// Splash screens and starting games know where they want to be.
			self.desktop.window_resized(window, found.rect);
		}
		self.check_fullscreen(window);
	}

	fn forget_if_gone(&mut self, window: WindowId) {
		if self.desktop.manages(window) && !windows::is_open(handle(window)) {
			self.desktop.remove(window);
			self.sent.remove(&window);
			if self.bordered == Some(window) {
				windows::set_border(handle(window), None);
				self.bordered = None;
			}
		}
	}

	/// Follows the window that really has the keyboard.
	fn sync_focus(&mut self) {
		let window = windows::foreground();
		self.follow.switch_to(window);
		self.adopt(id(window));
		if self.desktop.focused() != Some(id(window)) {
			self.desktop.window_focused(id(window));
		}
	}

	/// Gives the keyboard to the window the model says.
	fn focus_model(&mut self) {
		windows::focus(self.desktop.focused().map(handle));
	}

	fn check(&mut self, window: WindowId) {
		self.forget_if_gone(window);
		if !self.desktop.manages(window) || !self.desktop.is_shown(window) {
			return;
		}
		self.check_fullscreen(window);
		if self.desktop.is_game(window) {
			return;
		}
		let Some(sent) = self.sent.get(&window) else {
			return;
		};
		if sent.restoring {
			return;
		}
		if windows::is_maximized(handle(window)) {
			self.desktop.window_focused(window);
			self.desktop.apply(&Action::MaximizeColumn);
			return;
		}
		// Only the size is up to the window, and only after it was asked.
		let wanted = (sent.rect.w, sent.rect.h);
		if windows::frame(handle(window)).is_some_and(|f| (f.w, f.h) != wanted) {
			self.take_over_size(window);
		}
	}

	fn take_over_size(&mut self, window: WindowId) {
		if let Some(rect) = windows::frame(handle(window)) {
			self.desktop.window_resized(window, rect);
		}
	}

	/// Leaves fullscreen programs alone, unless memphis made them that size.
	fn check_fullscreen(&mut self, window: WindowId) {
		let sent = self.sent.get(&window).map(|s| s.rect);
		let ours = self.monitors.iter().any(|m| Some(m.bounds) == sent);
		let game = !ours && windows::is_fullscreen(handle(window), &self.monitors);
		if game != self.desktop.is_game(window) {
			self.desktop.set_game(window, game);
			self.sent.remove(&window);
			if game && self.bordered == Some(window) {
				windows::set_border(handle(window), None);
				self.bordered = None;
			}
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
