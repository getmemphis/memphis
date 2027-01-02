//! What the bar shows, and how memphis-wm.exe and memphis-bar.exe tell each
//! other about it.

use std::fmt::Write;

use crate::{
	desktop::WORKSPACES,
	geometry::{Rect, WindowId},
};

/// All sizes are pixels at 100% scaling.
pub const HEIGHT: i32 = 56;
/// Between the bar and the edges of the monitor.
pub const MARGIN: i32 = 12;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
	pub screens: Vec<Screen>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
	/// Stays the same while the monitor is plugged in.
	pub id: isize,
	pub bounds: Rect,
	pub dpi: u32,
	/// The workspace on screen, counted from 1.
	pub active: u8,
	/// The keyboard is on this monitor.
	pub focused: bool,
	/// A fullscreen program covers it.
	pub covered: bool,
	/// By workspace, then from left to right.
	pub windows: Vec<Window>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
	pub id: WindowId,
	pub workspace: u8,
	pub focused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
	Active,
	Used,
	/// The next empty one.
	Empty,
}

/// Something clicked in the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
	/// On the monitor with this id, as are the workspaces.
	OpenLauncher(isize),
	Workspace(isize, u8),
	Focus(WindowId),
	Close(WindowId),
	/// The keyboard goes back to the window that had it.
	Leave,
}

/// The windows of one app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
	pub name: String,
	pub windows: Vec<Window>,
}

impl State {
	pub fn encode(&self) -> String {
		let mut text = String::new();
		for s in &self.screens {
			let Rect { x, y, w, h } = s.bounds;
			let (focused, covered) = (u8::from(s.focused), u8::from(s.covered));
			let _ = writeln!(
				text,
				"screen {} {x} {y} {w} {h} {} {} {focused} {covered}",
				s.id, s.dpi, s.active
			);
			for w in &s.windows {
				let focused = u8::from(w.focused);
				let _ = writeln!(text, "window {} {} {focused}", w.id, w.workspace);
			}
		}
		text
	}

	/// None if anything about it is wrong.
	pub fn decode(text: &str) -> Option<Self> {
		let mut screens: Vec<Screen> = Vec::new();
		for line in text.lines() {
			let mut words = line.split(' ');
			let kind = words.next()?;
			let numbers = words
				.map(|w| w.parse().ok())
				.collect::<Option<Vec<i64>>>()?;
			match (kind, &numbers[..]) {
				("screen", &[id, x, y, w, h, dpi, active, focused, covered]) => {
					screens.push(Screen {
						id: id.try_into().ok()?,
						bounds: Rect::new(
							x.try_into().ok()?,
							y.try_into().ok()?,
							w.try_into().ok()?,
							h.try_into().ok()?,
						),
						dpi: dpi.try_into().ok().filter(|d| *d > 0)?,
						active: workspace(active)?,
						focused: focused != 0,
						covered: covered != 0,
						windows: Vec::new(),
					});
				}
				("window", &[id, on, focused]) => screens.last_mut()?.windows.push(Window {
					id: id.try_into().ok()?,
					workspace: workspace(on)?,
					focused: focused != 0,
				}),
				_ => return None,
			}
		}
		Some(Self { screens })
	}
}

fn workspace(n: i64) -> Option<u8> {
	(1..=i64::from(WORKSPACES)).contains(&n).then_some(n as u8)
}

impl Screen {
	/// The workspaces to show: the one on screen, all with windows, and one
	/// more to go to.
	pub fn workspaces(&self) -> Vec<(u8, Tab)> {
		let used = |n| self.windows.iter().any(|w| w.workspace == n);
		let mut tabs: Vec<_> = (1..=WORKSPACES)
			.filter_map(|n| match () {
				() if n == self.active => Some((n, Tab::Active)),
				() if used(n) => Some((n, Tab::Used)),
				() => None,
			})
			.collect();
		// From an empty workspace there is no need for another one.
		if used(self.active) {
			let last = tabs.last().map_or(0, |(n, _)| *n);
			let free = (last + 1..=WORKSPACES)
				.next()
				.or_else(|| (1..=WORKSPACES).rev().find(|n| !used(*n)));
			tabs.extend(free.map(|n| (n, Tab::Empty)));
			tabs.sort_by_key(|(n, _)| *n);
		}
		tabs
	}

	/// The windows by app, in the order they first appear.
	pub fn apps(&self, name: impl Fn(WindowId) -> String) -> Vec<App> {
		let mut apps: Vec<App> = Vec::new();
		for window in &self.windows {
			let name = name(window.id);
			match apps.iter_mut().find(|a| a.name == name) {
				Some(app) => app.windows.push(*window),
				None => apps.push(App {
					name,
					windows: vec![*window],
				}),
			}
		}
		apps
	}
}

impl App {
	pub fn is_focused(&self) -> bool {
		self.windows.iter().any(|w| w.focused)
	}

	/// What a click focuses: one on screen, or the one after the focused one.
	pub fn next(&self, active: u8) -> Option<WindowId> {
		let window = match self.windows.iter().position(|w| w.focused) {
			Some(at) => self.windows.get((at + 1) % self.windows.len()),
			None => (self.windows.iter())
				.find(|w| w.workspace == active)
				.or(self.windows.first()),
		};
		window.map(|w| w.id)
	}
}

impl Command {
	pub fn encode(&self) -> String {
		match self {
			Self::OpenLauncher(screen) => format!("launcher {screen}"),
			Self::Workspace(screen, n) => format!("workspace {screen} {n}"),
			Self::Focus(window) => format!("focus {window}"),
			Self::Close(window) => format!("close {window}"),
			Self::Leave => "leave".into(),
		}
	}

	pub fn decode(text: &str) -> Option<Self> {
		let words: Vec<_> = text.split(' ').collect();
		Some(match words[..] {
			["launcher", screen] => Self::OpenLauncher(screen.parse().ok()?),
			["workspace", screen, n] => {
				Self::Workspace(screen.parse().ok()?, workspace(n.parse().ok()?)?)
			}
			["focus", window] => Self::Focus(window.parse().ok()?),
			["close", window] => Self::Close(window.parse().ok()?),
			["leave"] => Self::Leave,
			_ => return None,
		})
	}
}

/// What the icons on the right say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
	pub network: Network,
	/// None without anything that plays sound.
	pub volume: Option<Volume>,
	pub battery: Option<Battery>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Network {
	#[default]
	None,
	Wifi,
	Cable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
	pub percent: u8,
	pub muted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
	pub percent: u8,
	pub charging: bool,
}

impl Status {
	/// For screen readers.
	pub fn describe(&self) -> String {
		let mut parts = vec![
			match self.network {
				Network::None => "Not connected",
				Network::Wifi => "Wi-Fi connected",
				Network::Cable => "Cable connected",
			}
			.to_string(),
		];
		parts.extend(self.volume.map(|v| match v.muted {
			true => "sound muted".into(),
			false => format!("volume {}%", v.percent),
		}));
		parts.extend(self.battery.map(|b| match b.charging {
			true => format!("battery {}%, charging", b.percent),
			false => format!("battery {}%", b.percent),
		}));
		parts.join(", ")
	}
}

/// A part of the bar that can be clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
	Launcher,
	Workspace(u8),
	/// Counted from the left.
	App(usize),
	/// Stands for this many apps that don't fit.
	More(usize),
	/// Opens the grid of tray icons.
	Arrow,
	/// A tray icon on the bar, counted from the left.
	Kept(usize),
	Status,
	Clock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
	pub target: Target,
	pub x: f32,
	pub w: f32,
}

impl Place {
	pub fn right(&self) -> f32 {
		self.x + self.w
	}
}

/// Where everything goes in a bar this wide. `status` and `clock` are the
/// widths of what is in them, `tray` is whether the grid has icons and how many
/// are on the bar. Those go into the grid too before an app is left out.
pub fn places(
	width: f32,
	tabs: &[u8],
	apps: usize,
	(arrow, kept): (bool, usize),
	status: f32,
	clock: f32,
) -> Vec<Place> {
	const TAB: f32 = 32.0;
	const APP: f32 = 36.0;
	const APP_STEP: f32 = 48.0;
	/// Between the groups.
	const SPACE: f32 = 16.0;
	const PADDING: f32 = 12.0;
	const TRAY: f32 = 32.0;
	const TRAY_STEP: f32 = 36.0;

	let mut places = vec![Place {
		target: Target::Launcher,
		x: 13.0,
		w: 32.0,
	}];
	places.extend(tabs.iter().enumerate().map(|(i, n)| Place {
		target: Target::Workspace(*n),
		x: 70.0 + i as f32 * (TAB + 4.0),
		w: TAB,
	}));
	let left = places.last().map_or(0.0, Place::right) + SPACE;

	let clock = clock + 2.0 * PADDING;
	let clock = Place {
		target: Target::Clock,
		x: width - 8.0 - clock,
		w: clock,
	};
	let status = status + 2.0 * PADDING;
	let status = Place {
		target: Target::Status,
		x: clock.x - 4.0 - status,
		w: status,
	};

	let tray = |shown: usize| {
		let arrow = (arrow || shown < kept).then_some(Target::Arrow);
		let all: Vec<_> = arrow
			.into_iter()
			.chain((0..shown).map(Target::Kept))
			.collect();
		let wide = all.len() as f32 * TRAY_STEP - (TRAY_STEP - TRAY);
		let start = status.x - PADDING - wide;
		(all.into_iter().enumerate())
			.map(|(i, target)| Place {
				target,
				x: start + i as f32 * TRAY_STEP,
				w: TRAY,
			})
			.collect::<Vec<_>>()
	};
	let space = |tray: &[Place]| tray.first().map_or(status.x, |p| p.x) - SPACE - left;
	let fits = |space: f32| ((space + APP_STEP - APP) / APP_STEP).max(0.0) as usize;
	let tray = (0..=kept)
		.rev()
		.map(tray)
		.find(|tray| space(tray) >= 0.0 && apps <= fits(space(tray)))
		.unwrap_or_else(|| tray(0));
	let space = space(&tray);
	let fits = fits(space);
	let slots = apps.min(fits);
	let shown = if apps > fits {
		slots.saturating_sub(1)
	} else {
		slots
	};
	let needed = slots as f32 * APP_STEP - (APP_STEP - APP);
	// In the middle of the screen, unless something is in the way.
	let most = (left + space - needed).max(left);
	let start = ((width - needed) / 2.0).clamp(left, most);
	places.extend((0..slots).map(|i| Place {
		target: match i < shown {
			true => Target::App(i),
			false => Target::More(apps - shown),
		},
		x: start + i as f32 * APP_STEP,
		w: APP,
	}));
	places.extend(tray);
	places.extend([status, clock]);
	places
}

/// Before which of the kept icons something dropped at `x` goes, and where that
/// is. Needs the arrow or a kept icon.
pub fn gap(places: &[Place], x: f32) -> Option<(usize, f32)> {
	/// Half of what is between two icons.
	const HALF: f32 = 2.0;
	let kept = || {
		places
			.iter()
			.filter(|p| matches!(p.target, Target::Kept(_)))
	};
	let at = kept().filter(|p| p.x + p.w / 2.0 < x).count();
	let last = places
		.iter()
		.rfind(|p| matches!(p.target, Target::Kept(_) | Target::Arrow))?;
	let middle = kept()
		.nth(at)
		.map_or(last.right() + HALF, |next| next.x - HALF);
	Some((at, middle))
}

/// The scaling for a bar on a monitor this wide, with the text size from
/// Windows' settings. Bigger only as long as everything still fits.
pub fn scaled_dpi(dpi: u32, text_percent: u32, width: i32) -> u32 {
	/// At 100% scaling, for all workspaces and some apps.
	const NEEDED: u32 = 900;
	let most = width.max(0) as u32 * 96 / NEEDED;
	(dpi * text_percent.clamp(100, 225) / 100).min(most.max(dpi))
}

/// Where an arrow key goes from here.
pub fn neighbour(places: &[Place], from: Target, right: bool) -> Option<Target> {
	let stops: Vec<_> = (places.iter().map(|p| p.target))
		.filter(|t| !matches!(t, Target::More(_)))
		.collect();
	let last = stops.len().checked_sub(1)?;
	// It can have gone while the focus was on it.
	let at = stops.iter().position(|t| *t == from).unwrap_or(0);
	let to = match right {
		true if at == last => 0,
		true => at + 1,
		false if at == 0 => last,
		false => at - 1,
	};
	stops.get(to).copied()
}

/// What is at this place.
pub fn target(places: &[Place], x: f32) -> Option<Target> {
	let at = places.iter().find(|p| x >= p.x && x < p.right())?;
	Some(at.target)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn overlap(places: &[Place]) -> bool {
		places.windows(2).any(|p| p[0].right() > p[1].x)
	}

	#[test]
	fn places_match_the_mockup() {
		let places = places(1256.0, &[1, 2, 3, 4], 5, (false, 0), 118.0, 85.0);
		let x = |target| places.iter().find(|p| p.target == target).unwrap().x;
		assert_eq!(x(Target::Launcher), 13.0);
		assert_eq!(x(Target::Workspace(1)), 70.0);
		assert_eq!(x(Target::Workspace(4)), 178.0);
		assert_eq!(x(Target::App(0)), 514.0);
		assert_eq!(x(Target::App(4)), 706.0);
		assert!(!overlap(&places));
		assert_eq!(target(&places, 520.0), Some(Target::App(0)));
		assert_eq!(target(&places, 555.0), None);
		assert_eq!(target(&places, 0.0), None);
	}

	#[test]
	fn describes_the_status() {
		let mut status = Status::default();
		assert_eq!(status.describe(), "Not connected");
		status.network = Network::Wifi;
		status.volume = Some(Volume {
			percent: 64,
			muted: false,
		});
		status.battery = Some(Battery {
			percent: 80,
			charging: true,
		});
		assert_eq!(
			status.describe(),
			"Wi-Fi connected, volume 64%, battery 80%, charging"
		);
	}

	#[test]
	fn arrow_keys_go_around() {
		let places = places(700.0, &[1, 2], 40, (false, 0), 118.0, 85.0);
		assert!(places.iter().any(|p| matches!(p.target, Target::More(_))));
		let mut at = Target::Launcher;
		let mut seen = vec![at];
		loop {
			let next = neighbour(&places, at, true).unwrap();
			assert_eq!(neighbour(&places, next, false), Some(at));
			if next == Target::Launcher {
				break;
			}
			seen.push(next);
			at = next;
		}
		assert_eq!(seen.last(), Some(&Target::Clock));
		assert_eq!(seen.len(), places.len() - 1);
		assert!(neighbour(&places, Target::App(99), true).is_some());
		assert_eq!(neighbour(&[], Target::Clock, true), None);
	}

	#[test]
	fn text_size_makes_it_bigger_while_it_fits() {
		assert_eq!(scaled_dpi(96, 100, 1920), 96);
		assert_eq!(scaled_dpi(96, 150, 1920), 144);
		assert_eq!(scaled_dpi(96, 225, 1920), 204);
		assert_eq!(scaled_dpi(96, 225, 800), 96);
		assert_eq!(scaled_dpi(144, 100, 1080), 144);
		assert_eq!(scaled_dpi(96, 0, 1920), 96);
	}

	#[test]
	fn nothing_overlaps_when_it_gets_full() {
		let tabs = [1, 2, 3, 4, 5, 6, 7, 8, 9];
		for width in [776.0, 1000.0, 1256.0, 1896.0] {
			for (apps, kept) in (0..60).flat_map(|a| (0..6).map(move |k| (a, k))) {
				let places = places(width, &tabs, apps, (true, kept), 118.0, 85.0);
				assert!(!overlap(&places), "{width} {apps} {kept}");
				let shown = places.iter().map(|p| match p.target {
					Target::App(_) => 1,
					Target::More(n) => n,
					_ => 0,
				});
				assert_eq!(shown.sum::<usize>(), apps, "{width} {apps}");
			}
		}
	}

	#[test]
	fn the_tray_is_left_of_the_status() {
		let places = places(1256.0, &[1], 2, (true, 2), 118.0, 85.0);
		let order: Vec<_> = places.iter().rev().map(|p| p.target).collect();
		assert_eq!(
			order[..5],
			[
				Target::Clock,
				Target::Status,
				Target::Kept(1),
				Target::Kept(0),
				Target::Arrow
			]
		);
		let [arrow, first, second, status] = places[places.len() - 5..places.len() - 1] else {
			panic!("the tray is missing");
		};
		assert_eq!((arrow.w, first.w, second.w), (32.0, 32.0, 32.0));
		assert_eq!(first.x - arrow.right(), 4.0);
		assert_eq!(second.x - first.right(), 4.0);
		assert_eq!(status.x - second.right(), 12.0);
	}

	#[test]
	fn a_dropped_icon_goes_into_the_closest_gap() {
		let all = places(1256.0, &[1], 2, (true, 2), 118.0, 85.0);
		let x = |target| all.iter().find(|p| p.target == target).unwrap().x;
		let (first, second) = (x(Target::Kept(0)), x(Target::Kept(1)));
		assert_eq!(gap(&all, 0.0), Some((0, first - 2.0)));
		assert_eq!(gap(&all, first + 15.0), Some((0, first - 2.0)));
		assert_eq!(gap(&all, first + 17.0), Some((1, second - 2.0)));
		assert_eq!(gap(&all, 9999.0), Some((2, second + 34.0)));
		let empty = places(1256.0, &[1], 2, (true, 0), 118.0, 85.0);
		let arrow = empty.iter().find(|p| p.target == Target::Arrow).unwrap();
		assert_eq!(gap(&empty, 500.0), Some((0, arrow.right() + 2.0)));
		let none = places(1256.0, &[1], 2, (false, 0), 118.0, 85.0);
		assert_eq!(gap(&none, 500.0), None);
	}

	#[test]
	fn kept_icons_give_way_before_apps() {
		for width in [776.0, 900.0, 1000.0, 1256.0] {
			for (apps, kept) in (0..30).flat_map(|a| (1..6).map(move |k| (a, k))) {
				for arrow in [false, true] {
					let places = places(width, &[1, 2], apps, (arrow, kept), 118.0, 85.0);
					let count =
						|f: fn(&Target) -> bool| places.iter().filter(|p| f(&p.target)).count();
					let shown = count(|t| matches!(t, Target::Kept(_)));
					let more = count(|t| matches!(t, Target::More(_)));
					let arrows = count(|t| *t == Target::Arrow);
					let about = format!("{width} {apps} {kept} {arrow}");
					assert!(more == 0 || shown == 0, "{about}");
					assert_eq!(arrows, usize::from(arrow || shown < kept), "{about}");
				}
			}
		}
	}

	/// A screen with windows 10, 11, ... on these workspaces.
	fn screen(active: u8, on: &[u8]) -> Screen {
		let window = |(i, n): (usize, &u8)| Window {
			id: 10 + i as isize,
			workspace: *n,
			focused: false,
		};
		Screen {
			id: -5,
			bounds: Rect::new(-1920, 0, 1920, 1080),
			dpi: 144,
			active,
			focused: true,
			covered: false,
			windows: on.iter().enumerate().map(window).collect(),
		}
	}

	#[test]
	fn state_survives_the_trip() {
		let mut second = screen(9, &[]);
		second.covered = true;
		second.focused = false;
		let mut first = screen(1, &[1, 1, 3]);
		first.windows[1].focused = true;
		let state = State {
			screens: vec![first, second],
		};
		assert_eq!(State::decode(&state.encode()), Some(state));
		assert_eq!(State::decode(""), Some(State::default()));
	}

	#[test]
	fn broken_states_are_refused() {
		for text in [
			"window 1 1 0",
			"screen 1 0 0 1920 1080 96 0 0 0",
			"screen 1 0 0 1920 1080 96 10 0 0",
			"screen 1 0 0 1920 1080 0 1 0 0",
			"screen 1 0 0 1920",
			"screen 1 0 0 1920 1080 96 one 0 0",
			"something 1",
			"\n",
		] {
			assert_eq!(State::decode(text), None, "{text}");
		}
	}

	#[test]
	fn commands_survive_the_trip() {
		for command in [
			Command::OpenLauncher(-7),
			Command::Workspace(3, 9),
			Command::Focus(1234),
			Command::Close(-1),
			Command::Leave,
		] {
			assert_eq!(Command::decode(&command.encode()), Some(command));
		}
		for text in ["", "focus", "focus x", "workspace 1 0", "workspace 1 10"] {
			assert_eq!(Command::decode(text), None, "{text}");
		}
	}

	#[test]
	fn shows_used_workspaces_and_one_more() {
		use Tab::*;
		let tabs = |active, on: &[u8]| screen(active, on).workspaces();
		assert_eq!(
			tabs(1, &[1, 2, 3]),
			[(1, Active), (2, Used), (3, Used), (4, Empty)]
		);
		assert_eq!(tabs(1, &[]), [(1, Active)]);
		assert_eq!(tabs(4, &[1, 2]), [(1, Used), (2, Used), (4, Active)]);
		assert_eq!(tabs(2, &[2, 5]), [(2, Active), (5, Used), (6, Empty)]);
		// Nothing above 9, so one in between.
		assert_eq!(tabs(9, &[1, 9]), [(1, Used), (8, Empty), (9, Active)]);
		assert_eq!(tabs(9, &[1, 2, 3, 4, 5, 6, 7, 8, 9]).len(), 9);
	}

	#[test]
	fn groups_windows_by_app() {
		let screen = screen(2, &[1, 1, 2, 2]);
		let name = |w| if w == 11 { "b" } else { "a" }.to_string();
		let apps = screen.apps(name);
		let ids = |app: &App| app.windows.iter().map(|w| w.id).collect::<Vec<_>>();
		assert_eq!(apps.len(), 2);
		assert_eq!((&apps[0].name[..], ids(&apps[0])), ("a", vec![10, 12, 13]));
		assert_eq!((&apps[1].name[..], ids(&apps[1])), ("b", vec![11]));
	}

	#[test]
	fn clicks_go_through_the_windows_of_an_app() {
		let mut app = App {
			name: String::new(),
			windows: screen(2, &[1, 2, 3]).windows,
		};
		assert_eq!(app.next(2), Some(11));
		assert_eq!(app.next(7), Some(10));
		app.windows[1].focused = true;
		assert_eq!(app.next(2), Some(12));
		app.windows[1].focused = false;
		app.windows[2].focused = true;
		assert_eq!(app.next(2), Some(10));
	}
}
