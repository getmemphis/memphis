//! What the bar looks like. All sizes are pixels at 100% scaling.

use memphis_core::{
	bar::{self, Battery, HEIGHT, Network, Place, Screen, Status, Tab, Target, Volume},
	svg::{self, Shape, Tile},
	theme::{BarColors, Theme},
};
use memphis_ui::{Align, Canvas, Font, Image, Rect};

use crate::grid::{self, IconView, draw_dot, draw_icon};

const TALL: f32 = HEIGHT as f32;
const CORNER: f32 = 16.0;
const ICON: f32 = 18.0;
/// Between two icons on the right.
const ICON_STEP: f32 = 30.0;
const PINK: u32 = 0xff6f9f;
const BLUE: u32 = 0x3b34e0;

/// Everything there is to show on one monitor.
pub struct View<'a> {
	pub theme: Theme,
	pub screen: &'a Screen,
	pub apps: &'a [AppView<'a>],
	pub tray: TrayView<'a>,
	pub status: Status,
	pub time: &'a str,
	pub date: &'a str,
	/// Below the mouse.
	pub hover: Option<Target>,
	/// Quick settings are.
	pub open: bool,
	/// Has the keyboard.
	pub focus: Option<Target>,
}

#[derive(Clone, Copy, Default)]
pub struct TrayView<'a> {
	/// On the bar. Whatever doesn't fit goes into the grid.
	pub kept: &'a [IconView<'a>],
	/// Whether there are others.
	pub more: bool,
	/// Whether one of those has a dot.
	pub dot: bool,
	/// The grid is.
	pub open: bool,
	/// Where a dragged icon would go.
	pub gap: Option<f32>,
	pub scale: f32,
}

pub struct AppView<'a> {
	pub name: &'a str,
	/// None until it is loaded, or if there is none.
	pub icon: Option<&'a Image>,
	pub focused: bool,
}

impl View<'_> {
	pub fn places(&self, canvas: &Canvas, width: f32) -> Vec<Place> {
		let tabs: Vec<u8> = self.screen.workspaces().iter().map(|(n, _)| *n).collect();
		let icons = icons(&self.status).len() as f32;
		let battery = self.battery_text();
		let status = match battery {
			Some(text) => icons * ICON_STEP + canvas.width(&text, Font::Note),
			None => icons * ICON_STEP - (ICON_STEP - ICON),
		};
		let clock =
			canvas.width(self.time, Font::NoteStrong) + 10.0 + canvas.width(self.date, Font::Note);
		let tray = (self.tray.more, self.tray.kept.len());
		bar::places(width, &tabs, self.apps.len(), tray, status, clock)
	}

	pub fn draw(&self, canvas: &Canvas, width: f32) {
		let colors = self.theme.bar();
		let all = area(0.0, width);
		canvas.fill_rounded(all, CORNER, colors.back);
		canvas.outline_rounded(all, CORNER, 1.0, colors.edge);
		let line = Rect {
			x: 59.0,
			y: 16.0,
			w: 1.0,
			h: 24.0,
		};
		canvas.fill(line, colors.edge);
		let tabs = self.screen.workspaces();
		for place in self.places(canvas, width) {
			self.draw_hover(canvas, &colors, &place);
			match place.target {
				Target::Launcher => self.draw_logo(canvas, &colors, place.x),
				Target::Workspace(n) => {
					let tab = tabs.iter().find(|(tab, _)| *tab == n);
					let tab = tab.map_or(Tab::Used, |(_, tab)| *tab);
					draw_tab(canvas, &colors, &place, n, tab);
				}
				Target::App(at) => draw_app(canvas, &colors, &place, &self.apps[at]),
				Target::More(count) => {
					let text = format!("+{count}");
					let place = area(place.x, place.w);
					canvas.text(&text, Font::NoteStrong, place, Align::Center, colors.text);
				}
				Target::Arrow => self.draw_arrow(canvas, &colors, &place),
				Target::Kept(at) => {
					let cell = area(place.x, place.w);
					draw_icon(
						canvas,
						cell,
						self.tray.scale,
						&self.tray.kept[at],
						self.icon_colors(&colors, place.target),
					);
				}
				Target::Status => self.draw_status(canvas, &colors, &place),
				Target::Clock => self.draw_clock(canvas, &colors, &place),
			}
		}
		if let Some(x) = self.tray.gap {
			let line = Rect {
				x: x - 2.0,
				y: 14.0,
				w: 4.0,
				h: 28.0,
			};
			canvas.fill_rounded(line, 2.0, colors.active);
		}
	}

	fn draw_hover(&self, canvas: &Canvas, colors: &BarColors, place: &Place) {
		let wide = Rect {
			y: 8.0,
			h: TALL - 16.0,
			..area(place.x, place.w)
		};
		let active = place.target == Target::Workspace(self.screen.active);
		let open = match place.target {
			Target::Status => self.open,
			Target::Arrow => self.tray.open,
			_ => false,
		};
		if (self.hover == Some(place.target) || open) && !active {
			let around = match place.target {
				Target::App(_) | Target::Launcher => grown(wide, 4.0),
				Target::Arrow | Target::Kept(_) => grown(wide, 2.0),
				_ => wide,
			};
			canvas.fill_rounded(around, 8.0, colors.hover);
			if self.theme.plain_icons {
				canvas.outline_rounded(around, 8.0, 1.0, colors.text);
			}
		}
		if self.focus == Some(place.target) {
			canvas.outline_rounded(grown(wide, 5.0), 10.0, 2.0, colors.active);
		}
	}

	fn draw_logo(&self, canvas: &Canvas, colors: &BarColors, x: f32) {
		let at = (x, 12.0);
		if self.theme.plain_icons {
			let m = "M4 19V9.5a4 4 0 0 1 8 0V19M12 9.5a4 4 0 0 1 8 0V19";
			canvas.line_icon(&[shape(m, 0, false)], at, 32.0, colors.text, None);
			return;
		}
		let logo = Tile {
			background: BLUE,
			shapes: vec![
				shape(
					"M17.5 32.5V16.25A8.75 8.75 0 0 1 35 16.25V32.5H30V16.25A3.75 3.75 0 0 0 22.5 16.25V32.5Z",
					0xffd02e,
					true,
				),
				shape("M30 22.5H35V32.5H30Z", 0xffffff, true),
				shape(
					"M5 32.5V16.25A8.75 8.75 0 0 1 22.5 16.25V32.5H17.5V16.25A3.75 3.75 0 0 0 10 16.25V32.5Z",
					PINK,
					true,
				),
			],
		};
		canvas.tile(&logo, at, 32.0, &self.theme, colors.text);
	}

	fn icon_colors(&self, colors: &BarColors, target: Target) -> grid::Colors {
		let lit = self.hover == Some(target) || (self.tray.open && target == Target::Arrow);
		grid::Colors {
			text: colors.text,
			outline: colors.faint,
			dot: colors.active,
			behind: if lit { colors.hover } else { colors.back },
		}
	}

	fn draw_arrow(&self, canvas: &Canvas, colors: &BarColors, place: &Place) {
		let arrow = match self.tray.open {
			true => "M4.5 9L12 16.5L19.5 9",
			false => "M4.5 15L12 7.5L19.5 15",
		};
		let at = (place.x + (place.w - 16.0) / 2.0, 20.0);
		canvas.line_icon(&[shape(arrow, 0, false)], at, 16.0, colors.text, None);
		if self.tray.dot {
			let colors = self.icon_colors(colors, place.target);
			draw_dot(canvas, area(place.x, place.w), colors);
		}
	}

	fn draw_status(&self, canvas: &Canvas, colors: &BarColors, place: &Place) {
		let mut x = place.x + 12.0;
		for (icon, on) in icons(&self.status) {
			let Some(icon) = svg::line(icon) else {
				continue;
			};
			let (line, fill) = match on {
				true => (colors.text, colors.icon),
				false => (colors.faint, None),
			};
			canvas.line_icon(&icon, (x, 19.0), ICON, line, fill);
			if !on {
				let strike = shape("M4 4L20 20", 0, false);
				canvas.line_icon(&[strike], (x, 19.0), ICON, line, None);
			}
			x += ICON_STEP;
		}
		if let Some(text) = self.battery_text() {
			let rest = area(x, place.right() - x);
			canvas.text(&text, Font::Note, rest, Align::Start, colors.text);
		}
	}

	fn draw_clock(&self, canvas: &Canvas, colors: &BarColors, place: &Place) {
		let inside = area(place.x + 12.0, place.w - 24.0);
		canvas.text(
			self.time,
			Font::NoteStrong,
			inside,
			Align::Start,
			colors.text,
		);
		canvas.text(self.date, Font::Note, inside, Align::End, colors.text_muted);
	}

	fn battery_text(&self) -> Option<String> {
		self.status.battery.map(|b| format!("{}%", b.percent))
	}
}

/// The icons on the right, and whether what they show works.
fn icons(status: &Status) -> Vec<(&'static str, bool)> {
	macro_rules! icon {
		($name:literal) => {
			include_str!(concat!("../../../assets/icons/line/", $name, ".svg"))
		};
	}
	let mut icons = vec![match status.network {
		Network::None => (icon!("network"), false),
		Network::Wifi => (icon!("network"), true),
		Network::Cable => (icon!("cable"), true),
	}];
	icons.extend(status.volume.map(|v: Volume| match v.muted {
		true => (icon!("mute"), true),
		false => (icon!("sound"), true),
	}));
	icons.extend(status.battery.map(|_: Battery| (icon!("battery"), true)));
	icons
}

fn draw_tab(canvas: &Canvas, colors: &BarColors, place: &Place, n: u8, tab: Tab) {
	let mut number = area(place.x, place.w);
	let color = match tab {
		Tab::Active => {
			let arch = "M0 33V16a16 16 0 0 1 32 0V33a5 5 0 0 1 -5 5H5a5 5 0 0 1 -5 -5Z";
			let arch = shape(arch, 0, true);
			canvas.line_icon(&[arch], (place.x, 9.0), 24.0, 0, Some(colors.active));
			number.y += 3.0;
			colors.on_active
		}
		Tab::Used => colors.text,
		Tab::Empty => colors.faint,
	};
	canvas.text(&n.to_string(), Font::Number, number, Align::Center, color);
}

fn draw_app(canvas: &Canvas, colors: &BarColors, place: &Place, app: &AppView) {
	let icon = Rect {
		x: place.x,
		y: 10.0,
		w: place.w,
		h: place.w,
	};
	match app.icon {
		Some(image) => canvas.image(image, icon),
		None => {
			let first = app.name.chars().find(|c| c.is_alphanumeric());
			let first: String = first.into_iter().flat_map(char::to_uppercase).collect();
			canvas.fill_rounded(icon, 8.0, colors.hover);
			canvas.text(&first, Font::Strong, icon, Align::Center, colors.text);
		}
	}
	let (width, color) = match app.focused {
		true => (20.0, colors.active),
		false => (6.0, colors.faint),
	};
	let mark = Rect {
		x: place.x + (place.w - width) / 2.0,
		y: 48.0,
		w: width,
		h: 4.0,
	};
	canvas.fill_rounded(mark, 2.0, color);
}

fn shape(path: &str, color: u32, fill: bool) -> Shape {
	Shape {
		path: svg::path(path).expect("a valid path"),
		offset: (0.0, 0.0),
		fill: fill.then_some(color),
		line: (!fill).then_some(color),
	}
}

/// The full height of the bar.
fn area(x: f32, w: f32) -> Rect {
	Rect {
		x,
		y: 0.0,
		w,
		h: TALL,
	}
}

fn grown(rect: Rect, by: f32) -> Rect {
	Rect {
		x: rect.x - by,
		w: rect.w + 2.0 * by,
		..rect
	}
}
