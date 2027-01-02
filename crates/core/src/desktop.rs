use std::collections::{HashMap, HashSet};

use crate::{
	bar,
	geometry::{Rect, WindowId},
	parking::{Monitor, park, settle},
	strip::{Side, Strip, Width},
};

pub const WORKSPACES: u8 = 9;

/// Something a shortcut can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
	Spawn(Vec<String>),
	OpenLauncher,
	FocusBar,
	OpenQuickSettings,
	CloseWindow,
	FullscreenWindow,
	MaximizeColumn,
	ToggleWindowFloating,
	SwitchColumnWidth,
	FocusColumn(Side),
	MoveColumn(Side),
	/// Workspaces count from 1.
	FocusWorkspace(u8),
	FocusWorkspaceUp,
	FocusWorkspaceDown,
	MoveColumnToWorkspace(u8),
	FocusMonitor(Side),
	MoveColumnToMonitor(Side),
	Quit,
}

/// What the caller has to do after an action, besides applying placements.
#[derive(Debug)]
pub enum Request {
	Focus(WindowId),
	Close(WindowId),
	/// On the monitor that covers this.
	OpenLauncher(Rect),
	/// On the monitor with this id.
	FocusBar(isize),
	/// On the monitor with this id.
	OpenQuickSettings(isize),
	Spawn(Vec<String>),
	Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
	pub window: WindowId,
	pub rect: Rect,
	pub parked: bool,
	pub floating: bool,
}

#[derive(Default)]
struct Workspace {
	strip: Strip,
	floats: Vec<(WindowId, Rect)>,
	/// Set while a floating window has focus instead of the strip.
	focused_float: Option<WindowId>,
	fullscreen: Option<WindowId>,
}

impl Workspace {
	fn focused(&self) -> Option<WindowId> {
		self.focused_float.or(self.strip.focused())
	}

	fn windows(&self) -> Vec<WindowId> {
		let floats = self.floats.iter().map(|(w, _)| *w);
		self.strip.windows().chain(floats).collect()
	}

	fn has(&self, window: WindowId) -> bool {
		self.strip.windows().any(|w| w == window) || self.float(window).is_some()
	}

	fn float(&self, window: WindowId) -> Option<Rect> {
		let found = self.floats.iter().find(|(w, _)| *w == window);
		found.map(|(_, rect)| *rect)
	}

	fn focus(&mut self, window: WindowId) {
		self.focused_float = self.float(window).map(|_| window);
		self.strip.focus(window);
		self.end_fullscreen_of_others();
	}

	fn end_fullscreen_of_others(&mut self) {
		if self.fullscreen != self.focused() {
			self.fullscreen = None;
		}
	}

	fn insert(&mut self, window: WindowId, slot: Slot) {
		match slot {
			Slot::Tile(width) => {
				self.strip.insert(window, width);
				self.focused_float = None;
			}
			Slot::Float(rect) => {
				self.floats.push((window, rect));
				self.focused_float = Some(window);
			}
		}
		self.end_fullscreen_of_others();
	}

	fn take(&mut self, window: WindowId) -> Option<Slot> {
		let slot = match self.float(window) {
			Some(rect) => Slot::Float(rect),
			None => Slot::Tile(self.strip.width(window)?),
		};
		self.strip.remove(window);
		self.floats.retain(|(w, _)| *w != window);
		if self.focused_float == Some(window) {
			self.focused_float = None;
		}
		if self.fullscreen == Some(window) {
			self.fullscreen = None;
		}
		Some(slot)
	}
}

/// How a window sits in a workspace.
#[derive(Clone, Copy)]
enum Slot {
	Tile(Width),
	Float(Rect),
}

impl Slot {
	fn centred_on(self, area: &Rect) -> Self {
		match self {
			Self::Float(rect) => Self::Float(rect.centred_on(area)),
			tile => tile,
		}
	}
}

struct Screen {
	monitor: Monitor,
	workspaces: [Workspace; WORKSPACES as usize],
	active: usize,
}

impl Screen {
	fn new(monitor: Monitor) -> Self {
		Self {
			monitor,
			workspaces: Default::default(),
			active: 0,
		}
	}

	fn workspace(&mut self) -> &mut Workspace {
		&mut self.workspaces[self.active]
	}

	fn forget_actual(&mut self) {
		for space in &mut self.workspaces {
			space.strip.forget_actual();
		}
	}

	fn gap(&self, gaps: i32) -> i32 {
		let gap = gaps * self.monitor.dpi as i32 / 96;
		gap.min(self.monitor.work.w.min(self.monitor.work.h) / 4)
	}
}

/// Every monitor, workspace and window memphis manages.
pub struct Desktop {
	screens: Vec<Screen>,
	focused: usize,
	gaps: i32,
	new_window: Width,
	/// Fullscreen programs, which are left alone.
	games: HashSet<WindowId>,
	/// Widths to return to after maximizing.
	unmaximized: HashMap<WindowId, Width>,
	/// The monitor and workspace of windows whose monitor is gone.
	homes: HashMap<WindowId, (isize, usize)>,
	/// The workspace that was shown on monitors that are gone.
	shown: HashMap<isize, usize>,
}

impl Desktop {
	pub fn new(monitors: Vec<Monitor>, gaps: i32, new_window: Width) -> Self {
		let mut desktop = Self {
			screens: Vec::new(),
			focused: 0,
			gaps,
			new_window,
			games: HashSet::new(),
			unmaximized: HashMap::new(),
			homes: HashMap::new(),
			shown: HashMap::new(),
		};
		desktop.set_monitors(monitors);
		desktop
	}

	pub fn configure(&mut self, gaps: i32, new_window: Width) {
		self.gaps = gaps;
		self.new_window = new_window;
		self.screens.iter_mut().for_each(Screen::forget_actual);
	}

	/// Windows from monitors that are gone move to the main one, until their
	/// monitor returns. An empty
	/// list, as Windows briefly reports when screens sleep, is ignored.
	pub fn set_monitors(&mut self, mut monitors: Vec<Monitor>) {
		if monitors.is_empty() {
			return;
		}
		monitors.sort_by_key(|m| (m.bounds.x, m.bounds.y));
		for screen in &self.screens {
			let id = screen.monitor.id;
			if monitors.iter().all(|m| m.id != id) {
				self.shown.insert(id, screen.active);
				for (i, space) in screen.workspaces.iter().enumerate() {
					for window in space.windows() {
						self.homes.entry(window).or_insert((id, i));
					}
				}
			}
		}
		let mut focused = self.screens.get(self.focused).map(|s| s.monitor.id);
		let mut old = std::mem::take(&mut self.screens);
		if !monitors
			.iter()
			.any(|m| old.iter().any(|s| s.monitor.id == m.id))
		{
			// Sleeping monitors can be replaced by a placeholder. Keep the main
			// one's workspaces as they are.
			let from = old.iter().position(|s| s.monitor.primary).unwrap_or(0);
			let to = monitors.iter().find(|m| m.primary).unwrap_or(&monitors[0]);
			if let Some(screen) = old.get_mut(from) {
				if focused == Some(screen.monitor.id) {
					focused = Some(to.id);
				}
				screen.monitor.id = to.id;
			}
		}
		for monitor in monitors {
			let known = old.iter().position(|s| s.monitor.id == monitor.id);
			let mut screen = match known {
				Some(at) => old.remove(at),
				None => Screen::new(monitor.clone()),
			};
			if screen.monitor.bounds != monitor.bounds {
				let old = screen.monitor.work;
				for space in &mut screen.workspaces {
					for (_, rect) in &mut space.floats {
						*rect = rect.carried_over(&old, &monitor.work);
					}
				}
			}
			if screen.monitor != monitor {
				screen.forget_actual();
			}
			if let Some(active) = self.shown.remove(&monitor.id) {
				screen.active = active;
			}
			screen.monitor = monitor;
			self.screens.push(screen);
		}

		let primary = self.screens.iter().position(|s| s.monitor.primary);
		let primary = primary.unwrap_or(0);
		let work = self.screens[primary].monitor.work;
		for mut gone in old {
			recentre(&mut gone, &work);
			for (from, to) in gone
				.workspaces
				.iter_mut()
				.zip(&mut self.screens[primary].workspaces)
			{
				let focused = to.focused();
				for window in from.windows() {
					if let Some(slot) = from.take(window) {
						to.insert(window, slot);
					}
				}
				if let Some(window) = focused {
					to.focus(window);
				}
			}
		}
		self.focused = self
			.screens
			.iter()
			.position(|s| Some(s.monitor.id) == focused)
			.unwrap_or(primary);
		self.send_home();
	}

	/// Returns windows to monitors that are back.
	fn send_home(&mut self) {
		let windows: Vec<_> = self
			.screens
			.iter()
			.flat_map(|s| &s.workspaces)
			.flat_map(Workspace::windows)
			.collect();
		for window in windows {
			let Some(&(id, workspace)) = self.homes.get(&window) else {
				continue;
			};
			let Some(to) = self.screens.iter().position(|s| s.monitor.id == id) else {
				continue;
			};
			self.homes.remove(&window);
			let Some((from, now)) = self.find(window).filter(|(from, _)| *from != to) else {
				continue;
			};
			let space = &mut self.screens[from].workspaces[now];
			let focused = space.focused();
			let Some(slot) = space.take(window) else {
				continue;
			};
			if let Some(focused) = focused.filter(|w| *w != window) {
				space.focus(focused);
			}
			let screen = &mut self.screens[to];
			let slot = slot.centred_on(&screen.monitor.work);
			screen.workspaces[workspace].insert(window, slot);
		}
	}

	/// Takes in a window on the monitor it is on, and focuses it.
	pub fn add(&mut self, window: WindowId, rect: Rect, floating: bool) {
		self.insert(self.nearest(&rect), window, rect, floating);
	}

	/// Takes in a window on the focused monitor, and focuses it.
	pub fn open(&mut self, window: WindowId, rect: Rect, floating: bool) {
		self.insert(self.focused, window, rect, floating);
	}

	fn insert(&mut self, screen: usize, window: WindowId, rect: Rect, floating: bool) {
		if self.screens.is_empty() || self.find(window).is_some() {
			return;
		}
		self.focused = screen;
		let screen = &mut self.screens[self.focused];
		let slot = if floating {
			Slot::Float(rect.centred_on(&screen.monitor.work))
		} else {
			Slot::Tile(self.new_window)
		};
		screen.workspace().insert(window, slot);
	}

	pub fn remove(&mut self, window: WindowId) {
		if let Some((screen, workspace)) = self.find(window) {
			self.screens[screen].workspaces[workspace].take(window);
		}
		self.games.remove(&window);
		self.unmaximized.remove(&window);
		self.homes.remove(&window);
	}

	/// The user or a program focused this window, wherever it is.
	pub fn window_focused(&mut self, window: WindowId) {
		if let Some((screen, workspace)) = self.find(window) {
			self.focused = screen;
			self.screens[screen].active = workspace;
			self.screens[screen].workspace().focus(window);
		}
	}

	/// The user let go of a window after moving or resizing it.
	pub fn drag_ended(&mut self, window: WindowId, rect: Rect) {
		let Some(at) = self.find_adjustable(window) else {
			return;
		};
		let nearest = self.nearest(&rect);
		let (gap, area) = self.gap_and_width(at);
		let space = self.screens[at].workspace();
		if let Some(pixels) = space.strip.pixels(window, area, gap) {
			if pixels != rect.w {
				let width = Width::Pixels(Width::Pixels(rect.w).resolve(area, gap));
				space.strip.set_width(window, width);
			}
			return;
		}
		space.take(window);
		if nearest != at {
			self.homes.remove(&window);
		}
		let to = self.screens[nearest].workspace();
		to.insert(window, Slot::Float(rect));
		self.focused = nearest;
	}

	/// Like `drag_ended`, but the size isn't the user's choice.
	pub fn moved(&mut self, window: WindowId, rect: Rect) {
		let floats = self.find_adjustable(window).is_some_and(|at| {
			let screen = &self.screens[at];
			screen.workspaces[screen.active].float(window).is_some()
		});
		if floats {
			self.drag_ended(window, rect);
		}
	}

	/// The program chose this size or place itself, against ours.
	pub fn adjusted(&mut self, window: WindowId, rect: Rect) {
		let Some(at) = self.find_adjustable(window) else {
			return;
		};
		let (gap, area) = self.gap_and_width(at);
		let space = self.screens[at].workspace();
		if let Some((_, float)) = space.floats.iter_mut().find(|(w, _)| *w == window) {
			*float = rect;
		} else if space.strip.pixels(window, area, gap) != Some(rect.w) {
			space.strip.set_actual(window, rect.w);
		}
	}

	/// The screen of a window whose size can be taken over: on screen, and
	/// not fullscreen.
	fn find_adjustable(&self, window: WindowId) -> Option<usize> {
		let (at, workspace) = self.find(window)?;
		let screen = &self.screens[at];
		let fullscreen = screen.workspaces[workspace].fullscreen == Some(window);
		let adjustable = screen.active == workspace && !fullscreen && !self.games.contains(&window);
		adjustable.then_some(at)
	}

	fn gap_and_width(&self, screen: usize) -> (i32, i32) {
		let screen = &self.screens[screen];
		(screen.gap(self.gaps), screen.monitor.work.w)
	}

	pub fn set_game(&mut self, window: WindowId, game: bool) {
		if !game {
			self.games.remove(&window);
		} else if self.find(window).is_some() {
			self.games.insert(window);
		}
	}

	pub fn is_game(&self, window: WindowId) -> bool {
		self.games.contains(&window)
	}

	/// Whether this window is in a workspace that is on screen.
	pub fn is_shown(&self, window: WindowId) -> bool {
		self.find(window)
			.is_some_and(|(screen, workspace)| self.screens[screen].active == workspace)
	}

	pub fn manages(&self, window: WindowId) -> bool {
		self.find(window).is_some()
	}

	/// What the bar shows.
	pub fn state(&self) -> bar::State {
		let focused = self.focused();
		let screens = self.screens.iter().enumerate().map(|(at, screen)| {
			let spaces = screen.workspaces.iter().zip(1..);
			let windows = spaces.flat_map(|(space, workspace)| {
				let window = move |id| bar::Window {
					id,
					workspace,
					focused: focused == Some(id),
				};
				space.windows().into_iter().map(window)
			});
			let space = &screen.workspaces[screen.active];
			let game = space.windows().iter().any(|w| self.games.contains(w));
			bar::Screen {
				id: screen.monitor.id,
				bounds: screen.monitor.bounds,
				dpi: screen.monitor.dpi,
				active: screen.active as u8 + 1,
				focused: at == self.focused,
				covered: game || space.fullscreen.is_some(),
				windows: windows.collect(),
			}
		});
		bar::State {
			screens: screens.collect(),
		}
	}

	/// A click in the bar. Returns what is left for the caller to do.
	pub fn command(&mut self, command: bar::Command) -> Option<Request> {
		let find = |id| self.screens.iter().position(|s| s.monitor.id == id);
		match command {
			bar::Command::OpenLauncher(screen) => {
				self.focused = find(screen)?;
				self.apply(&Action::OpenLauncher)
			}
			bar::Command::Workspace(screen, n) => {
				self.focused = find(screen)?;
				self.apply(&Action::FocusWorkspace(n))
			}
			bar::Command::Focus(window) => {
				self.find(window)?;
				self.window_focused(window);
				Some(Request::Focus(window))
			}
			bar::Command::Leave => self.focused().map(Request::Focus),
			bar::Command::Close(window) => self.find(window).map(|_| Request::Close(window)),
		}
	}

	pub fn focused(&self) -> Option<WindowId> {
		let screen = self.screens.get(self.focused)?;
		screen.workspaces[screen.active].focused()
	}

	pub fn apply(&mut self, action: &Action) -> Option<Request> {
		if self.screens.is_empty() {
			return None;
		}
		let last = WORKSPACES as usize - 1;
		let active = self.screens[self.focused].active;
		match action {
			Action::Spawn(command) => return Some(Request::Spawn(command.clone())),
			Action::OpenLauncher => {
				let monitor = self.screens[self.focused].monitor.bounds;
				return Some(Request::OpenLauncher(monitor));
			}
			Action::FocusBar => {
				return Some(Request::FocusBar(self.screens[self.focused].monitor.id));
			}
			Action::OpenQuickSettings => {
				let id = self.screens[self.focused].monitor.id;
				return Some(Request::OpenQuickSettings(id));
			}
			Action::Quit => return Some(Request::Quit),
			Action::CloseWindow => return self.focused().map(Request::Close),
			Action::FullscreenWindow => {
				let space = self.space();
				space.fullscreen = match space.fullscreen {
					Some(_) => None,
					None => space.focused(),
				};
			}
			Action::MaximizeColumn => self.toggle_maximized(),
			Action::ToggleWindowFloating => self.toggle_floating(),
			Action::SwitchColumnWidth => {
				if let Some((window, width)) = self.focused_tile() {
					self.space().strip.set_width(window, width.next_preset());
					self.unmaximized.remove(&window);
				}
			}
			Action::FocusColumn(side) => {
				let space = self.space();
				// From a floating window, go back to the tiles first.
				if space.focused_float.take().is_none() || space.strip.focused().is_none() {
					space.strip.focus_side(*side);
				}
				space.end_fullscreen_of_others();
			}
			Action::MoveColumn(side) => {
				if self.focused_tile().is_some() {
					self.space().strip.move_focused(*side);
				}
			}
			Action::FocusWorkspace(n) => self.show_workspace((*n as usize).clamp(1, last + 1) - 1),
			Action::FocusWorkspaceUp => self.show_workspace(active.saturating_sub(1)),
			Action::FocusWorkspaceDown => self.show_workspace((active + 1).min(last)),
			Action::MoveColumnToWorkspace(n) => {
				let to = (*n as usize).clamp(1, last + 1) - 1;
				self.move_focused_to(self.focused, to);
			}
			Action::FocusMonitor(side) => self.focused = self.neighbour(*side),
			Action::MoveColumnToMonitor(side) => {
				let to = self.neighbour(*side);
				self.move_focused_to(to, self.screens[to].active);
			}
		}
		self.focused().map(Request::Focus)
	}

	/// Where every window belongs now. Games are left out.
	pub fn placements(&mut self) -> Vec<Placement> {
		let all: Vec<_> = self.screens.iter().map(|s| s.monitor.clone()).collect();
		let mut placements = Vec::new();
		for screen in &mut self.screens {
			let gap = screen.gap(self.gaps);
			let home = &screen.monitor;
			for (i, space) in screen.workspaces.iter_mut().enumerate() {
				let shown = i == screen.active;
				let focused = space.strip.focused();
				let tiles = space.strip.place(home.work, gap).into_iter();
				let tiles = tiles.map(|(window, rect)| (window, rect, true));
				let floats = space.floats.iter().map(|(w, rect)| (*w, *rect, false));
				for (window, target, tiled) in tiles.chain(floats) {
					let (rect, parked) = if !shown {
						(park(target, home, &all), true)
					} else if space.fullscreen == Some(window) {
						(home.bounds, false)
					} else if tiled && focused != Some(window) {
						settle(target, home, &all)
					} else {
						(target, false)
					};
					if !self.games.contains(&window) {
						placements.push(Placement {
							window,
							rect,
							parked,
							floating: !tiled,
						});
					}
				}
			}
		}
		placements
	}

	/// Places that make every window reachable without memphis.
	pub fn rescue(&self) -> Vec<Placement> {
		let mut placements = Vec::new();
		for screen in &self.screens {
			let work = screen.monitor.work;
			let gap = screen.gap(self.gaps);
			for space in &screen.workspaces {
				let tiles = space.strip.windows().map(|window| {
					let width = space.strip.width(window).unwrap_or(self.new_window);
					let size = Rect::new(0, 0, width.resolve(work.w, gap), work.h - 2 * gap);
					(window, size.centred_on(&work))
				});
				for (window, rect) in tiles.chain(space.floats.iter().copied()) {
					let mut rect = rect;
					let floating = space.float(window).is_some();
					rect.w = rect.w.min(work.w);
					rect.h = rect.h.min(work.h);
					if !work.contains(&rect) {
						rect = rect.centred_on(&work);
					}
					if !self.games.contains(&window) {
						placements.push(Placement {
							window,
							rect,
							parked: false,
							floating,
						});
					}
				}
			}
		}
		placements
	}

	fn space(&mut self) -> &mut Workspace {
		self.screens[self.focused].workspace()
	}

	fn find(&self, window: WindowId) -> Option<(usize, usize)> {
		self.screens.iter().enumerate().find_map(|(s, screen)| {
			let w = screen.workspaces.iter().position(|w| w.has(window))?;
			Some((s, w))
		})
	}

	fn nearest(&self, rect: &Rect) -> usize {
		let centre = Rect::new(rect.x + rect.w / 2, rect.y + rect.h / 2, 1, 1);
		(0..self.screens.len())
			.min_by_key(|i| centre.distance(&self.screens[*i].monitor.bounds))
			.unwrap_or(0)
	}

	/// The monitor on that side, or the same one at the end.
	fn neighbour(&self, side: Side) -> usize {
		match side {
			Side::Left => self.focused.saturating_sub(1),
			Side::Right => (self.focused + 1).min(self.screens.len() - 1),
		}
	}

	fn focused_tile(&mut self) -> Option<(WindowId, Width)> {
		let space = self.space();
		let window = space.focused()?;
		Some((window, space.strip.width(window)?))
	}

	fn show_workspace(&mut self, index: usize) {
		self.screens[self.focused].active = index;
	}

	fn move_focused_to(&mut self, screen: usize, workspace: usize) {
		let Some(window) = self.focused() else {
			return;
		};
		let Some(slot) = self.space().take(window) else {
			return;
		};
		let slot = if screen == self.focused {
			slot
		} else {
			slot.centred_on(&self.screens[screen].monitor.work)
		};
		self.homes.remove(&window);
		self.focused = screen;
		self.screens[screen].active = workspace;
		self.space().insert(window, slot);
	}

	fn toggle_maximized(&mut self) {
		let Some((window, width)) = self.focused_tile() else {
			return;
		};
		let new = if width == Width::Full {
			self.unmaximized.remove(&window).unwrap_or(Width::Half)
		} else {
			self.unmaximized.insert(window, width);
			Width::Full
		};
		self.space().strip.set_width(window, new);
	}

	fn toggle_floating(&mut self) {
		let gaps = self.gaps;
		let new_window = self.new_window;
		let screen = &mut self.screens[self.focused];
		let (gap, work) = (screen.gap(gaps), screen.monitor.work);
		let space = screen.workspace();
		let Some(window) = space.focused() else {
			return;
		};
		let slot = match space.take(window) {
			Some(Slot::Tile(width)) => {
				let size = Rect::new(0, 0, width.resolve(work.w, gap), work.h * 2 / 3);
				Slot::Float(size.centred_on(&work))
			}
			Some(Slot::Float(_)) => Slot::Tile(new_window),
			None => return,
		};
		space.insert(window, slot);
	}
}

fn recentre(screen: &mut Screen, work: &Rect) {
	for space in &mut screen.workspaces {
		for (_, rect) in &mut space.floats {
			*rect = rect.centred_on(work);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const MAIN: Rect = Rect::new(0, 0, 1920, 1080);

	fn monitor(id: isize, x: i32, dpi: u32) -> Monitor {
		Monitor {
			id,
			bounds: Rect::new(x, 0, 1920, 1080),
			work: Rect::new(x, 0, 1920, 1040),
			dpi,
			primary: id == 1,
		}
	}

	/// Windows 1..=n tiled on the main one of `monitors` monitors.
	fn desktop(monitors: usize, windows: isize) -> Desktop {
		let all = [monitor(1, 0, 96), monitor(2, 1920, 96)];
		let mut d = Desktop::new(all[..monitors].to_vec(), 10, Width::Half);
		for window in 1..=windows {
			d.add(window, Rect::new(100, 100, 500, 400), false);
		}
		d
	}

	fn at(d: &mut Desktop, window: WindowId) -> Placement {
		let found = d.placements().into_iter().find(|p| p.window == window);
		found.unwrap_or_else(|| panic!("{window} has no place"))
	}

	fn visible(d: &mut Desktop) -> Vec<WindowId> {
		let shown = d.placements().into_iter().filter(|p| !p.parked);
		shown.map(|p| p.window).collect()
	}

	fn focus(request: Option<Request>) -> WindowId {
		match request {
			Some(Request::Focus(window)) => window,
			other => panic!("expected a focus request, got {other:?}"),
		}
	}

	#[test]
	fn tells_the_bar_what_is_open() {
		let mut d = desktop(2, 2);
		d.apply(&Action::MoveColumnToWorkspace(3));
		let state = d.state();
		let on: Vec<_> = (state.screens[0].windows.iter())
			.map(|w| (w.id, w.workspace))
			.collect();
		assert_eq!(on, [(1, 1), (2, 3)]);
		let focused = state.screens.iter().map(|s| s.focused);
		assert_eq!(focused.collect::<Vec<_>>(), [true, false]);
		assert!(state.screens[1].windows.is_empty());

		d.command(bar::Command::Focus(2));
		let screen = &d.state().screens[0];
		assert_eq!(screen.active, 3);
		assert!(screen.windows[1].focused && !screen.windows[0].focused);
		assert!(!screen.covered);
		d.set_game(2, true);
		assert!(d.state().screens[0].covered);
		// On another workspace it covers nothing.
		d.command(bar::Command::Workspace(1, 1));
		assert!(!d.state().screens[0].covered);
	}

	#[test]
	fn ignores_clicks_on_what_is_gone() {
		let mut d = desktop(1, 1);
		let before = d.state();
		for command in [
			bar::Command::OpenLauncher(7),
			bar::Command::Workspace(7, 2),
			bar::Command::Focus(7),
			bar::Command::Close(7),
		] {
			assert!(d.command(command).is_none());
		}
		assert_eq!(d.state(), before);
	}

	#[test]
	fn new_windows_tile_and_get_focus() {
		let mut d = desktop(1, 2);
		assert_eq!(d.focused(), Some(2));
		assert_eq!(at(&mut d, 1).rect, Rect::new(10, 10, 945, 1020));
		assert_eq!(at(&mut d, 2).rect, Rect::new(965, 10, 945, 1020));
	}

	#[test]
	fn window_goes_to_the_monitor_it_is_on() {
		let mut d = desktop(2, 1);
		d.add(5, Rect::new(2500, 100, 500, 400), false);
		assert_eq!(at(&mut d, 5).rect.x, 1930);
	}

	#[test]
	fn other_workspaces_are_parked() {
		let mut d = desktop(1, 2);
		assert!(d.apply(&Action::FocusWorkspace(2)).is_none());
		assert_eq!(d.focused(), None);
		assert!(visible(&mut d).is_empty());
		assert!(!at(&mut d, 1).rect.intersects(&MAIN));
		assert_eq!(focus(d.apply(&Action::FocusWorkspace(1))), 2);
		assert_eq!(visible(&mut d), [1, 2]);
	}

	#[test]
	fn focusing_a_parked_window_switches_to_it() {
		let mut d = desktop(1, 4);
		d.apply(&Action::FocusWorkspace(3));
		d.window_focused(1);
		assert_eq!(d.focused(), Some(1));
		assert_eq!(at(&mut d, 1).rect.x, 10);
	}

	#[test]
	fn moving_to_a_workspace_keeps_width_and_follows() {
		let mut d = desktop(1, 2);
		d.apply(&Action::SwitchColumnWidth);
		let before = at(&mut d, 2).rect.w;
		assert_eq!(focus(d.apply(&Action::MoveColumnToWorkspace(4))), 2);
		assert_eq!(visible(&mut d), [2]);
		assert_eq!(at(&mut d, 2).rect.w, before);
		assert_ne!(before, 945);
		assert_eq!(focus(d.apply(&Action::FocusWorkspace(1))), 1);
	}

	#[test]
	fn workspace_up_stops_at_1_and_down_at_9() {
		let mut d = desktop(1, 1);
		d.apply(&Action::FocusWorkspaceUp);
		assert_eq!(d.focused(), Some(1));
		for _ in 0..20 {
			d.apply(&Action::FocusWorkspaceDown);
		}
		d.add(9, MAIN, false);
		d.apply(&Action::FocusWorkspace(1));
		assert_eq!(focus(d.apply(&Action::FocusWorkspace(9))), 9);
	}

	#[test]
	fn floating_window_is_centred_and_returns_to_its_place() {
		let mut d = desktop(1, 1);
		d.add(7, Rect::new(0, 0, 400, 240), true);
		let centred = Rect::new(760, 400, 400, 240);
		assert_eq!(at(&mut d, 7).rect, centred);
		assert_eq!(at(&mut d, 1).rect.x, 10);
		let moved = Rect::new(50, 60, 420, 240);
		d.drag_ended(7, moved);
		d.apply(&Action::FocusWorkspace(2));
		assert!(at(&mut d, 7).parked);
		assert!(!d.is_shown(7));
		d.apply(&Action::FocusWorkspace(1));
		assert_eq!(at(&mut d, 7).rect, moved);
		assert!(d.is_shown(7) && !d.is_shown(99));
		assert_eq!(d.focused(), Some(7));
	}

	#[test]
	fn floats_keep_their_side_when_the_resolution_changes() {
		let mut d = desktop(1, 0);
		d.add(7, Rect::new(0, 0, 400, 240), true);
		d.drag_ended(7, Rect::new(1520, 0, 400, 240));
		let mut smaller = monitor(1, 0, 96);
		smaller.bounds = Rect::new(0, 0, 1280, 720);
		smaller.work = Rect::new(0, 0, 1280, 680);
		d.set_monitors(vec![smaller]);
		assert_eq!(at(&mut d, 7).rect, Rect::new(880, 0, 400, 240));
		d.set_monitors(vec![monitor(1, 0, 96)]);
		assert_eq!(at(&mut d, 7).rect, Rect::new(1520, 0, 400, 240));
	}

	#[test]
	fn dragging_a_float_to_another_monitor_hands_it_over() {
		let mut d = desktop(2, 0);
		d.add(7, Rect::new(0, 0, 400, 240), true);
		d.drag_ended(7, Rect::new(2500, 60, 400, 240));
		d.apply(&Action::FocusMonitor(Side::Left));
		d.apply(&Action::FocusWorkspace(2));
		assert_eq!(visible(&mut d), [7]);
	}

	#[test]
	fn toggle_floating_both_ways() {
		let mut d = desktop(1, 2);
		d.apply(&Action::ToggleWindowFloating);
		let rect = at(&mut d, 2).rect;
		assert_eq!(rect, rect.centred_on(&Rect::new(0, 0, 1920, 1040)));
		assert!(rect.h < 1020);
		assert_eq!(at(&mut d, 1).rect.x, 10);
		assert_eq!(d.focused(), Some(2));
		d.apply(&Action::ToggleWindowFloating);
		assert_eq!(at(&mut d, 2).rect, Rect::new(965, 10, 945, 1020));
	}

	#[test]
	fn focus_moves_from_a_float_back_to_the_tiles() {
		let mut d = desktop(1, 2);
		d.add(7, Rect::new(0, 0, 400, 240), true);
		assert_eq!(focus(d.apply(&Action::FocusColumn(Side::Left))), 2);
		assert_eq!(focus(d.apply(&Action::FocusColumn(Side::Left))), 1);
	}

	#[test]
	fn maximize_toggles_back_to_the_old_width() {
		let mut d = desktop(1, 1);
		d.drag_ended(1, Rect::new(10, 10, 700, 1020));
		d.apply(&Action::MaximizeColumn);
		assert_eq!(at(&mut d, 1).rect.w, 1900);
		d.apply(&Action::MaximizeColumn);
		assert_eq!(at(&mut d, 1).rect.w, 700);
	}

	#[test]
	fn fullscreen_covers_monitor_bounds_until_focus_moves() {
		let mut d = desktop(1, 2);
		d.apply(&Action::FullscreenWindow);
		assert_eq!(at(&mut d, 2).rect, MAIN);
		d.drag_ended(2, MAIN);
		d.apply(&Action::FocusColumn(Side::Left));
		assert_eq!(at(&mut d, 2).rect.w, 945);
	}

	#[test]
	fn games_are_never_placed() {
		let mut d = desktop(1, 2);
		d.set_game(2, true);
		d.apply(&Action::FocusWorkspace(2));
		assert!(d.placements().iter().all(|p| p.window != 2));
		assert!(d.rescue().iter().all(|p| p.window != 2));
		d.set_game(2, false);
		assert!(at(&mut d, 2).parked);
	}

	#[test]
	fn unplugged_monitor_moves_windows_to_same_workspace_on_primary() {
		let mut d = desktop(2, 1);
		d.window_focused(1);
		d.apply(&Action::FocusMonitor(Side::Right));
		d.apply(&Action::FocusWorkspace(3));
		d.add(5, Rect::new(2500, 100, 500, 400), false);
		d.add(6, Rect::new(2500, 100, 400, 240), true);
		d.set_monitors(vec![monitor(1, 0, 96)]);
		assert_eq!(visible(&mut d), [1]);
		d.apply(&Action::FocusWorkspace(3));
		assert_eq!(visible(&mut d), [5, 6]);
		assert!(MAIN.contains(&at(&mut d, 6).rect));
	}

	#[test]
	fn no_monitors_for_a_moment_loses_nothing() {
		let mut d = desktop(1, 2);
		d.set_monitors(vec![]);
		d.set_monitors(vec![monitor(1, 0, 96)]);
		assert_eq!(visible(&mut d), [1, 2]);
	}

	#[test]
	fn move_between_monitors_follows() {
		let mut d = desktop(2, 2);
		assert_eq!(focus(d.apply(&Action::MoveColumnToMonitor(Side::Right))), 2);
		assert_eq!(at(&mut d, 2).rect.x, 1930);
		assert_eq!(focus(d.apply(&Action::FocusMonitor(Side::Left))), 1);
	}

	#[test]
	fn gaps_scale_with_dpi() {
		let mut d = Desktop::new(vec![monitor(1, 0, 144)], 10, Width::Full);
		d.add(1, MAIN, false);
		assert_eq!(at(&mut d, 1).rect, Rect::new(15, 15, 1890, 1010));
	}

	#[test]
	fn configure_applies_to_open_and_new_windows() {
		let mut d = desktop(1, 1);
		d.configure(0, Width::Full);
		assert_eq!(at(&mut d, 1).rect, Rect::new(0, 0, 960, 1040));
		d.add(2, MAIN, false);
		assert_eq!(at(&mut d, 2).rect.w, 1920);
	}

	#[test]
	fn rescue_puts_everything_on_screen() {
		let mut d = desktop(2, 5);
		d.add(7, Rect::new(0, 0, 400, 5000), true);
		d.apply(&Action::FocusWorkspace(2));
		let rescued = d.rescue();
		assert_eq!(rescued.len(), 6);
		for p in rescued {
			assert!(Rect::new(0, 0, 1920, 1040).contains(&p.rect), "{p:?}");
			assert!(!p.parked);
		}
	}

	#[test]
	fn nothing_open_is_fine() {
		let mut d = desktop(2, 0);
		for action in [
			Action::CloseWindow,
			Action::FullscreenWindow,
			Action::MaximizeColumn,
			Action::ToggleWindowFloating,
			Action::SwitchColumnWidth,
			Action::FocusColumn(Side::Left),
			Action::MoveColumn(Side::Right),
			Action::MoveColumnToWorkspace(3),
			Action::MoveColumnToMonitor(Side::Right),
			Action::FocusMonitor(Side::Left),
		] {
			assert!(d.apply(&action).is_none(), "{action:?}");
		}
		assert!(d.placements().is_empty());
	}

	#[test]
	fn unknown_and_repeated_windows_are_fine() {
		let mut d = desktop(1, 1);
		d.remove(99);
		d.window_focused(99);
		d.drag_ended(99, MAIN);
		d.add(1, MAIN, true);
		assert_eq!(d.placements().len(), 1);
		d.remove(1);
		assert!(d.placements().is_empty());
	}

	#[test]
	fn spawn_close_and_quit_are_passed_on() {
		let mut d = desktop(1, 1);
		assert!(matches!(
			d.apply(&Action::CloseWindow),
			Some(Request::Close(1))
		));
		assert!(matches!(d.apply(&Action::Quit), Some(Request::Quit)));
		let launcher = d.apply(&Action::OpenLauncher);
		let focused = d.screens[d.focused].monitor.bounds;
		assert!(matches!(launcher, Some(Request::OpenLauncher(m)) if m == focused));
		let spawn = d.apply(&Action::Spawn(vec!["cmd.exe".into()]));
		assert!(matches!(spawn, Some(Request::Spawn(s)) if s == ["cmd.exe"]));
	}

	#[test]
	fn opened_windows_go_to_the_focused_monitor() {
		let mut d = desktop(2, 1);
		d.apply(&Action::FocusMonitor(Side::Right));
		d.open(5, Rect::new(100, 100, 500, 400), false);
		assert_eq!(at(&mut d, 5).rect.x, 1930);
	}

	#[test]
	fn refused_width_keeps_the_wanted_one() {
		let mut d = desktop(1, 1);
		d.adjusted(1, Rect::new(10, 10, 1010, 1020));
		assert_eq!(at(&mut d, 1).rect.w, 1010);
		d.apply(&Action::SwitchColumnWidth);
		assert_eq!(at(&mut d, 1).rect.w, 1263);
		d.apply(&Action::MaximizeColumn);
		d.adjusted(1, Rect::new(10, 10, 1899, 1020));
		d.apply(&Action::MaximizeColumn);
		assert_eq!(at(&mut d, 1).rect.w, 1263);
	}

	#[test]
	fn refused_width_is_forgotten_when_the_monitor_changes() {
		let mut d = desktop(1, 1);
		d.adjusted(1, Rect::new(10, 10, 1010, 1020));
		let mut changed = monitor(1, 0, 96);
		changed.work.h -= 10;
		d.set_monitors(vec![changed]);
		assert_eq!(at(&mut d, 1).rect.w, 945);
	}

	#[test]
	fn a_rescaled_tile_keeps_its_width_and_a_float_moves() {
		let mut d = desktop(2, 1);
		d.moved(1, Rect::new(2500, 60, 1417, 1020));
		assert_eq!(at(&mut d, 1).rect.w, 945);
		d.add(7, Rect::new(0, 0, 400, 240), true);
		let there = Rect::new(2500, 60, 600, 360);
		d.moved(7, there);
		assert_eq!(at(&mut d, 7).rect, there);
	}

	#[test]
	fn dragging_a_tile_without_resizing_keeps_its_width() {
		let mut d = desktop(1, 1);
		d.adjusted(1, Rect::new(10, 10, 1010, 1020));
		d.drag_ended(1, Rect::new(300, 10, 1010, 1020));
		d.apply(&Action::SwitchColumnWidth);
		assert_eq!(at(&mut d, 1).rect.w, 1263);
	}

	#[test]
	fn a_float_changing_itself_takes_no_focus() {
		let mut d = desktop(2, 1);
		d.add(7, Rect::new(0, 0, 400, 240), true);
		d.window_focused(1);
		let grown = Rect::new(2500, 60, 600, 500);
		d.adjusted(7, grown);
		assert_eq!(at(&mut d, 7).rect, grown);
		assert_eq!(d.focused(), Some(1));
		d.apply(&Action::FocusWorkspace(2));
		let before = at(&mut d, 7);
		d.adjusted(7, before.rect);
		d.apply(&Action::FocusWorkspace(1));
		assert_eq!(at(&mut d, 7).rect, grown);
	}

	#[test]
	fn the_focused_column_is_never_parked() {
		let mut d = desktop(2, 1);
		d.window_focused(1);
		d.drag_ended(1, Rect::new(10, 10, 2100, 1020));
		assert_eq!(at(&mut d, 1).rect.w, 1900);
		d.adjusted(1, Rect::new(10, 10, 2100, 1020));
		let p = at(&mut d, 1);
		assert_eq!((p.rect.x, p.rect.w, p.parked), (10, 2100, false));
	}

	#[test]
	fn a_renamed_monitor_keeps_everything() {
		let mut d = desktop(1, 2);
		d.apply(&Action::FocusWorkspace(3));
		d.add(5, MAIN, false);
		for id in [99, 1] {
			let mut other = monitor(id, 0, 96);
			other.primary = true;
			d.set_monitors(vec![other]);
			assert_eq!(visible(&mut d), [5]);
		}
	}

	#[test]
	fn windows_return_to_a_monitor_that_comes_back() {
		let both = || vec![monitor(1, 0, 96), monitor(2, 1920, 96)];
		// Gone for a while, both replaced by a placeholder, or waking up in turn.
		let mut placeholder = monitor(99, 0, 96);
		placeholder.primary = true;
		for steps in [
			vec![vec![monitor(1, 0, 96)]],
			vec![vec![placeholder]],
			vec![vec![monitor(99, 0, 96)], vec![monitor(2, 0, 96)]],
		] {
			let mut d = desktop(2, 2);
			d.apply(&Action::FocusMonitor(Side::Right));
			d.apply(&Action::FocusWorkspace(3));
			d.open(5, MAIN, false);
			d.open(6, MAIN, false);
			for step in steps {
				d.set_monitors(step);
			}
			d.set_monitors(both());
			assert_eq!(visible(&mut d), [1, 2, 5, 6]);
			assert_eq!(at(&mut d, 5).rect.x, 1930);
			assert_eq!(at(&mut d, 1).rect.x, 10);
		}
	}

	#[test]
	fn windows_moved_by_hand_stay_when_the_monitor_comes_back() {
		let mut d = desktop(2, 0);
		d.apply(&Action::FocusMonitor(Side::Right));
		d.open(5, MAIN, false);
		d.set_monitors(vec![monitor(1, 0, 96)]);
		d.window_focused(5);
		d.apply(&Action::MoveColumnToWorkspace(4));
		d.set_monitors(vec![monitor(1, 0, 96), monitor(2, 1920, 96)]);
		assert_eq!(at(&mut d, 5).rect.x, 10);
	}

	#[test]
	fn huge_gaps_leave_room_for_windows() {
		let mut d = desktop(1, 2);
		d.configure(10_000, Width::Half);
		for p in d.placements().into_iter().chain(d.rescue()) {
			assert!(p.rect.w > 100 && p.rect.h > 100, "{p:?}");
		}
	}

	#[test]
	fn placements_tell_floats_apart() {
		let mut d = desktop(1, 1);
		d.add(7, Rect::new(0, 0, 400, 240), true);
		assert!(at(&mut d, 7).floating && !at(&mut d, 1).floating);
	}
}
