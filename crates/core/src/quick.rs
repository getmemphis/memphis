//! Where everything is in quick settings. All sizes are pixels at 100% scaling.

use crate::{bluetooth, wifi};

/// Messages to the bar, above `WM_APP`. The window of quick settings, or 0 when
/// it closes, is in `wparam`.
pub const OPENED: u32 = 0x8000 + 10;
/// Whether the PC should stay awake is in `wparam`.
pub const AWAKE: u32 = 0x8000 + 11;

pub const WIDTH: f32 = 392.0;
/// The most it ever needs.
pub const MOST_HEIGHT: f32 = 660.0;

const LEFT: f32 = 17.0;
const INNER: f32 = WIDTH - 2.0 * LEFT;
const TILE: (f32, f32) = (175.0, 60.0);
/// The part of a tile that opens its page.
pub const OPEN: f32 = 38.0;
const TILE_GAP: f32 = 8.0;
const ROW: f32 = 40.0;
/// Between the parts of the panel.
const GAP: f32 = 12.0;
const BUTTON: f32 = 42.0;
const FOOTER: f32 = 67.0;
/// For the number next to a slider.
const NUMBER: f32 = 36.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
	Wifi,
	Bluetooth,
	DarkMode,
	StayAwake,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
	Lock,
	Sleep,
	SignOut,
	Restart,
	ShutDown,
}

impl Power {
	pub const ALL: [Self; 5] = [
		Self::Lock,
		Self::Sleep,
		Self::SignOut,
		Self::Restart,
		Self::ShutDown,
	];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
	Tile(Tile),
	/// Opens the page of a tile.
	Open(Tile),
	/// On the page for Wi-Fi.
	Wifi(wifi::Part),
	/// On the page for bluetooth.
	Bluetooth(bluetooth::Part),
	Volume,
	/// Opens and closes the list of outputs.
	Outputs,
	Output(usize),
	Brightness,
	Power(Power),
	Settings,
	/// Opens and closes the list of ways to end.
	PowerMenu,
}

/// Which list is open. Only one at a time, to stay on small screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum List {
	#[default]
	None,
	Outputs,
	Power,
}

/// What there is to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
	pub tiles: Vec<Tile>,
	pub volume: bool,
	/// How many can be chosen from.
	pub outputs: usize,
	pub brightness: bool,
	pub list: List,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
	pub x: f32,
	pub y: f32,
	pub w: f32,
	pub h: f32,
}

impl Area {
	fn right(&self) -> f32 {
		self.x + self.w
	}

	fn bottom(&self) -> f32 {
		self.y + self.h
	}

	fn has(&self, x: f32, y: f32) -> bool {
		x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
	}
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
	pub target: Target,
	pub area: Area,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
	/// In reading order.
	pub places: Vec<Place>,
	/// Where the footer begins.
	pub footer: f32,
	pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
	Left,
	Right,
	Up,
	Down,
}

impl Layout {
	pub fn new(shown: &Shown) -> Self {
		let mut places = Vec::new();
		let mut add = |target, x, y, w, h| {
			places.push(Place {
				target,
				area: Area { x, y, w, h },
			});
		};
		let mut y = LEFT;
		for (at, tile) in shown.tiles.iter().enumerate() {
			let x = LEFT + (at % 2) as f32 * (TILE.0 + TILE_GAP);
			let top = y + (at / 2) as f32 * (TILE.1 + TILE_GAP);
			// Only this one has a page.
			let page = match tile {
				Tile::Wifi | Tile::Bluetooth => OPEN,
				_ => 0.0,
			};
			add(Target::Tile(*tile), x, top, TILE.0 - page, TILE.1);
			if page > 0.0 {
				add(Target::Open(*tile), x + TILE.0 - page, top, page, TILE.1);
			}
		}
		let rows = shown.tiles.len().div_ceil(2) as f32;
		if rows > 0.0 {
			y += rows * (TILE.1 + TILE_GAP) - TILE_GAP + GAP;
		}
		if shown.volume {
			// One output leaves nothing to choose.
			let choice = shown.outputs > 1;
			let button = if choice { BUTTON + 6.0 } else { 0.0 };
			add(Target::Volume, LEFT, y, INNER - NUMBER - button, ROW);
			if choice {
				let x = LEFT + INNER - BUTTON;
				add(Target::Outputs, x, y - 1.0, BUTTON, BUTTON);
			}
			y += ROW;
			if choice && shown.list == List::Outputs {
				y += 8.0;
				for at in 0..shown.outputs {
					add(Target::Output(at), LEFT, y, INNER, ROW);
					y += ROW + 2.0;
				}
				y -= 2.0;
			}
			y += GAP;
		}
		if shown.brightness {
			add(Target::Brightness, LEFT, y, INNER - NUMBER, ROW);
			y += ROW + GAP;
		}
		if shown.list == List::Power {
			for power in Power::ALL {
				add(Target::Power(power), LEFT, y, INNER, ROW);
				y += ROW + 2.0;
			}
			y += GAP - 2.0;
		}
		let footer = y + 4.0;
		let right = LEFT + INNER;
		for (target, x) in [
			(Target::Settings, right - 2.0 * BUTTON - TILE_GAP),
			(Target::PowerMenu, right - BUTTON),
		] {
			add(target, x, footer + 13.0, BUTTON, BUTTON);
		}
		Self {
			places,
			footer,
			height: footer + FOOTER + 1.0,
		}
	}

	pub fn target(&self, x: f32, y: f32) -> Option<Target> {
		let place = self.places.iter().find(|p| p.area.has(x, y));
		place.map(|p| p.target)
	}

	pub fn area(&self, target: Target) -> Option<Area> {
		let place = self.places.iter().find(|p| p.target == target);
		place.map(|p| p.area)
	}

	/// For Tab, which goes through everything and around.
	pub fn next(&self, from: Option<Target>, back: bool) -> Option<Target> {
		let count = self.places.len();
		let at = self.places.iter().position(|p| Some(p.target) == from);
		let to = match (at, back) {
			(None, false) => 0,
			(None, true) => count.checked_sub(1)?,
			(Some(at), false) => (at + 1) % count,
			(Some(at), true) => (at + count - 1) % count,
		};
		self.places.get(to).map(|p| p.target)
	}

	/// For the arrow keys. Stays where it is at the edge.
	pub fn neighbour(&self, from: Target, way: Way) -> Option<Target> {
		let here = self.area(from)?;
		let center = |a: &Area| (a.x + a.w / 2.0, a.y + a.h / 2.0);
		let beside = |a: &Area| a.y < here.bottom() && here.y < a.bottom();
		// The closest row or column first, then what is straight ahead.
		let distance = |a: &Area| {
			let ahead = match way {
				Way::Left if beside(a) => here.x - a.right(),
				Way::Right if beside(a) => a.x - here.right(),
				Way::Up => here.y - a.bottom(),
				Way::Down => a.y - here.bottom(),
				_ => return None,
			};
			let aside = (center(a).0 - center(&here).0).abs();
			(ahead >= 0.0).then_some((ahead.round(), aside))
		};
		let ahead = self.places.iter();
		let ahead = ahead.filter_map(|p| Some((distance(&p.area)?, p.target)));
		let closest = ahead.min_by(|(a, _), (b, _)| a.partial_cmp(b).expect("no NaN"));
		closest.map(|(_, target)| target)
	}
}

/// The percentage below the mouse.
pub fn slider_value(area: Area, x: f32) -> u8 {
	((x - area.x) / area.w * 100.0).round().clamp(0.0, 100.0) as u8
}

/// What stands next to the battery's percentage.
pub fn battery_text(charging: bool, seconds_left: Option<u32>) -> String {
	match (charging, seconds_left.map(|s| s / 60)) {
		(true, _) => "charging".into(),
		(false, None) => String::new(),
		(false, Some(minutes @ 0..60)) => format!("about {minutes} min left"),
		(false, Some(minutes)) => format!("about {} h left", (minutes + 30) / 60),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn all(list: List) -> Shown {
		Shown {
			tiles: vec![Tile::Wifi, Tile::Bluetooth, Tile::DarkMode, Tile::StayAwake],
			volume: true,
			outputs: 3,
			brightness: true,
			list,
		}
	}

	#[test]
	fn nothing_overlaps_and_all_is_inside() {
		let desktop = Shown {
			tiles: vec![Tile::DarkMode, Tile::StayAwake],
			volume: true,
			outputs: 1,
			..Shown::default()
		};
		let shown = [
			all(List::None),
			all(List::Outputs),
			all(List::Power),
			desktop,
			Shown::default(),
		];
		for shown in shown {
			let layout = Layout::new(&shown);
			for (i, a) in layout.places.iter().enumerate() {
				let a = a.area;
				assert!(a.x >= LEFT && a.right() <= WIDTH - LEFT, "{a:?}");
				assert!(a.y >= LEFT && a.bottom() < layout.height, "{a:?}");
				for b in &layout.places[i + 1..] {
					let b = b.area;
					let apart = a.right() <= b.x
						|| b.right() <= a.x
						|| a.bottom() <= b.y
						|| b.bottom() <= a.y;
					assert!(apart, "{a:?} {b:?}");
				}
			}
			assert!(layout.height < MOST_HEIGHT, "{}", layout.height);
		}
	}

	#[test]
	fn matches_the_mockup() {
		// It has one more row of tiles.
		let layout = Layout::new(&all(List::Outputs));
		let top = |t| layout.area(t).unwrap().y + TILE.1 + TILE_GAP + 183.0;
		assert_eq!(top(Target::Volume), 408.0);
		assert_eq!(top(Target::Output(0)), 456.0);
		assert_eq!(top(Target::Brightness), 592.0);
		assert_eq!(layout.footer + 68.0 + 183.0, 648.0);
		assert_eq!(layout.height + 68.0, 533.0);
	}

	#[test]
	fn one_output_is_no_choice() {
		let shown = Shown {
			outputs: 1,
			..all(List::Outputs)
		};
		let layout = Layout::new(&shown);
		assert_eq!(layout.area(Target::Outputs), None);
		assert_eq!(layout.area(Target::Output(0)), None);
	}

	#[test]
	fn arrow_keys_go_where_they_point() {
		let layout = Layout::new(&all(List::None));
		let go = |from, way| layout.neighbour(from, way);
		let wifi = Target::Tile(Tile::Wifi);
		let bluetooth = Target::Tile(Tile::Bluetooth);
		let awake = Target::Tile(Tile::StayAwake);
		let open = Target::Open(Tile::Wifi);
		assert_eq!(go(wifi, Way::Right), Some(open));
		assert_eq!(go(open, Way::Right), Some(bluetooth));
		assert_eq!(go(open, Way::Left), Some(wifi));
		assert_eq!(go(wifi, Way::Left), None);
		assert_eq!(go(wifi, Way::Up), None);
		assert_eq!(go(bluetooth, Way::Down), Some(awake));
		assert_eq!(go(Target::Volume, Way::Right), Some(Target::Outputs));
		assert_eq!(go(Target::Volume, Way::Down), Some(Target::Brightness));
		assert_eq!(go(Target::PowerMenu, Way::Left), Some(Target::Settings));
		assert_eq!(go(Target::PowerMenu, Way::Down), None);
	}

	#[test]
	fn arrow_keys_reach_everything() {
		for list in [List::None, List::Outputs, List::Power] {
			let layout = Layout::new(&all(list));
			let mut seen = vec![layout.places[0].target];
			let mut at = 0;
			while let Some(from) = seen.get(at).copied() {
				for way in [Way::Left, Way::Right, Way::Up, Way::Down] {
					if let Some(to) = layout.neighbour(from, way)
						&& !seen.contains(&to)
					{
						seen.push(to);
					}
				}
				at += 1;
			}
			assert_eq!(seen.len(), layout.places.len());
		}
	}

	#[test]
	fn tab_goes_around() {
		let layout = Layout::new(&all(List::Power));
		let first = layout.places[0].target;
		assert_eq!(layout.next(None, false), Some(first));
		assert_eq!(layout.next(Some(first), true), Some(Target::PowerMenu));
		assert_eq!(layout.next(Some(Target::PowerMenu), false), Some(first));
	}

	#[test]
	fn says_how_long_the_battery_lasts() {
		assert_eq!(battery_text(true, Some(500)), "charging");
		assert_eq!(battery_text(false, None), "");
		assert_eq!(battery_text(false, Some(45 * 60)), "about 45 min left");
		assert_eq!(battery_text(false, Some(5 * 3600 + 600)), "about 5 h left");
	}

	#[test]
	fn sliders_end_at_their_edges() {
		let area = Area {
			x: 17.0,
			y: 0.0,
			w: 200.0,
			h: 40.0,
		};
		assert_eq!(slider_value(area, 0.0), 0);
		assert_eq!(slider_value(area, 117.0), 50);
		assert_eq!(slider_value(area, 500.0), 100);
	}
}
