//! What quick settings look like. All sizes are pixels at 100% scaling.

use memphis_core::{
	bar::{Battery, Volume},
	quick::{Area, Layout, List, Power, Target, Tile, WIDTH, battery_text},
	svg::{self, Shape},
	theme::{DARK, INK, LIGHT, PINK, Theme, YELLOW},
};
use memphis_ui::{
	Align, Canvas, Font, Rect, Size,
	sound::{Choice, Kind},
};

const SHADOW: f32 = 8.0;
const CORNER: f32 = 16.0;

macro_rules! icon {
	($name:literal) => {
		include_str!(concat!("../../../assets/icons/line/", $name, ".svg"))
	};
}

pub struct View<'a> {
	pub theme: Theme,
	pub layout: &'a Layout,
	pub list: List,
	pub tiles: &'a [TileView],
	pub volume: Option<Volume>,
	pub outputs: &'a [Choice],
	pub brightness: Option<u8>,
	pub battery: Option<Battery>,
	pub seconds_left: Option<u32>,
	/// Below the mouse.
	pub hover: Option<Target>,
	/// Has the keyboard.
	pub focus: Option<Target>,
}

pub struct TileView {
	pub tile: Tile,
	pub on: bool,
	/// Like the name of the network.
	pub detail: String,
}

pub fn tile_name(tile: Tile) -> &'static str {
	match tile {
		Tile::Wifi => "Wi-Fi",
		Tile::Bluetooth => "Bluetooth",
		Tile::DarkMode => "Dark mode",
		Tile::StayAwake => "Stay awake",
	}
}

pub fn power_name(power: Power) -> &'static str {
	match power {
		Power::Lock => "Lock",
		Power::Sleep => "Sleep",
		Power::SignOut => "Sign out",
		Power::Restart => "Restart",
		Power::ShutDown => "Shut down",
	}
}

/// With the shadow.
pub fn size(layout: &Layout) -> Size {
	Size {
		w: WIDTH + SHADOW,
		h: layout.height + SHADOW,
	}
}

impl View<'_> {
	pub fn draw(&self, canvas: &Canvas) {
		let theme = &self.theme;
		frame(canvas, theme, self.layout.height, Some(self.layout.footer));
		self.draw_battery(canvas);

		for place in &self.layout.places {
			let at = rect(place.area);
			let hover = self.hover == Some(place.target);
			match place.target {
				Target::Tile(tile) => {
					if let Some(view) = self.tiles.iter().find(|t| t.tile == tile) {
						self.draw_tile(canvas, at, view, hover);
					}
				}
				Target::Open(tile) => {
					let on = self.tiles.iter().any(|t| t.tile == tile && t.on);
					let color = if on { theme.on_action } else { theme.text };
					let line = Rect {
						y: at.y + 10.0,
						w: 1.0,
						h: at.h - 20.0,
						..at
					};
					// The action color of the other theme is just different enough.
					let between = match (on, theme.plain_icons) {
						(true, true) => theme.on_action,
						(true, false) if theme.action == DARK.action => LIGHT.action,
						(true, false) => DARK.action,
						_ => theme.line,
					};
					canvas.fill(line, between);
					if hover {
						canvas.outline_rounded(grown(at, -3.0), 9.0, 1.0, color);
					}
					let arrow = line_shape("M6 3L11 8L6 13");
					canvas.line_icon(&[arrow], (at.x + 9.0, at.y + 20.0), 21.0, color, None);
				}
				// They have a page of their own.
				Target::Wifi(_) | Target::Bluetooth(_) => (),
				Target::Volume => {
					if let Some(volume) = self.volume {
						let (icon, percent) = match volume.muted {
							true => (icon!("mute"), 0),
							false => (icon!("sound"), volume.percent),
						};
						self.draw_slider(canvas, at, icon, percent, volume.percent);
					}
				}
				Target::Brightness => {
					let percent = self.brightness.unwrap_or(0);
					self.draw_slider(canvas, at, icon!("brightness"), percent, percent);
				}
				Target::Outputs => {
					let open = self.list == List::Outputs;
					self.draw_button(canvas, at, open, hover);
					let arrow = match open {
						true => "M3 10L8 5L13 10",
						false => "M3 6L8 11L13 6",
					};
					let size = 14.0 / 16.0 * 24.0;
					let middle = (at.x + 14.0, at.y + 14.0);
					canvas.line_icon(&[line_shape(arrow)], middle, size, theme.text, None);
				}
				Target::Output(n) => {
					if let Some(output) = self.outputs.get(n) {
						let icon = match output.kind {
							Kind::Speakers => icon!("sound"),
							Kind::Headphones => icon!("headphones"),
							Kind::Screen => icon!("tv"),
						};
						self.draw_row(canvas, at, icon, &output.name, output.chosen, hover);
					}
				}
				Target::Power(power) => {
					let icon = match power {
						Power::Lock => icon!("privacy"),
						Power::Sleep => icon!("sleep"),
						Power::SignOut => icon!("sign-out"),
						Power::Restart => icon!("restart"),
						Power::ShutDown => icon!("power"),
					};
					self.draw_row(canvas, at, icon, power_name(power), false, hover);
				}
				Target::Settings => {
					self.draw_button(canvas, at, false, hover);
					self.draw_icon(canvas, icon!("settings"), (at.x + 12.0, at.y + 12.0), 18.0);
				}
				Target::PowerMenu => {
					self.draw_button(canvas, at, self.list == List::Power, hover);
					self.draw_icon(canvas, icon!("power"), (at.x + 12.0, at.y + 12.0), 18.0);
				}
			}
			if self.focus == Some(place.target) {
				canvas.outline_rounded(grown(at, 4.0), 14.0, 2.0, theme.focus);
			}
		}
	}

	fn draw_tile(&self, canvas: &Canvas, at: Rect, view: &TileView, hover: bool) {
		let theme = &self.theme;
		// Below the part that opens the page.
		let page = self
			.layout
			.area(Target::Open(view.tile))
			.map_or(0.0, |a| a.w);
		let whole = Rect {
			w: at.w + page,
			..at
		};
		let (back, edge, text, note, fill) = match view.on {
			true => (
				theme.action,
				theme.action,
				theme.on_action,
				theme.on_action,
				PINK,
			),
			false => (
				if hover { theme.active } else { theme.window },
				theme.line,
				theme.text,
				theme.text_muted,
				theme.accent,
			),
		};
		canvas.fill_rounded(whole, 12.0, back);
		canvas.outline_rounded(whole, 12.0, 1.0, edge);
		if hover && (view.on || theme.plain_icons) {
			canvas.outline_rounded(grown(at, -3.0), 9.0, 1.0, text);
		}
		let icon = match view.tile {
			Tile::Wifi => icon!("network"),
			Tile::Bluetooth => icon!("bluetooth"),
			Tile::DarkMode => icon!("contrast"),
			Tile::StayAwake => icon!("stay-awake"),
		};
		let icon = svg::line(icon).unwrap_or_default();
		let fill = (!theme.plain_icons).then_some(fill);
		canvas.line_icon(&icon, (at.x + 15.0, at.y + 19.0), 22.0, text, fill);
		let line = |y, h| Rect {
			x: at.x + 49.0,
			y: at.y + y,
			w: at.w - 49.0 - 12.0,
			h,
		};
		let name = tile_name(view.tile);
		canvas.text(name, Font::NoteStrong, line(12.0, 20.0), Align::Start, text);
		canvas.text(
			&view.detail,
			Font::Small,
			line(31.0, 17.0),
			Align::Start,
			note,
		);
	}

	/// `filled` and `number` differ while muted.
	fn draw_slider(&self, canvas: &Canvas, at: Rect, icon: &str, filled: u8, number: u8) {
		let theme = &self.theme;
		let (back, fill, over) = match theme.plain_icons {
			true => (theme.card, theme.action, theme.text),
			false => (theme.line, YELLOW, INK),
		};
		canvas.fill_rounded(at, 12.0, back);
		let width = at.w * f32::from(filled) / 100.0;
		let part = Rect { w: width, ..at };
		let shape = Rect {
			w: width.max(24.0),
			..at
		};
		canvas.clipped(part, || canvas.fill_rounded(shape, 12.0, fill));
		if theme.plain_icons {
			canvas.outline_rounded(at, 12.0, 1.0, theme.text);
		}
		// The icon has to be readable on the filled and the empty part.
		let covered = width >= 32.0;
		let line = match (covered, theme.plain_icons) {
			(true, false) => over,
			(true, true) => theme.on_action,
			_ => theme.text,
		};
		let inside = (!theme.plain_icons).then_some(PINK);
		let icon = svg::line(icon).unwrap_or_default();
		canvas.line_icon(&icon, (at.x + 12.0, at.y + 10.0), 20.0, line, inside);
		let text = Rect {
			x: at.x + at.w,
			w: 36.0,
			..at
		};
		let number = number.to_string();
		canvas.text(&number, Font::NoteStrong, text, Align::End, theme.text);
	}

	fn draw_button(&self, canvas: &Canvas, at: Rect, on: bool, hover: bool) {
		let theme = &self.theme;
		if on || hover {
			canvas.fill_rounded(at, 10.0, theme.active);
		}
		canvas.outline_rounded(at, 10.0, 1.0, theme.line);
		if hover && theme.plain_icons {
			canvas.outline_rounded(grown(at, -3.0), 7.0, 1.0, theme.text);
		}
	}

	fn draw_row(
		&self,
		canvas: &Canvas,
		at: Rect,
		icon: &str,
		name: &str,
		chosen: bool,
		hover: bool,
	) {
		let theme = &self.theme;
		if chosen {
			canvas.fill_rounded(at, 8.0, theme.active);
		} else if hover {
			canvas.fill_rounded(at, 8.0, theme.window);
		}
		if hover {
			canvas.outline_rounded(at, 8.0, 1.0, theme.line);
		}
		self.draw_icon(canvas, icon, (at.x + 12.0, at.y + 11.0), 18.0);
		let text = Rect {
			x: at.x + 42.0,
			w: at.w - 42.0 - 36.0,
			..at
		};
		let font = if chosen { Font::NoteStrong } else { Font::Note };
		canvas.text(name, font, text, Align::Start, theme.text);
		if chosen {
			let check = line_shape("M3 8.5L6.5 12L13 4.5");
			let place = (at.x + at.w - 26.0, at.y + 13.0);
			canvas.line_icon(&[check], place, 14.0 / 16.0 * 24.0, theme.text, None);
		}
	}

	fn draw_icon(&self, canvas: &Canvas, icon: &str, at: (f32, f32), size: f32) {
		let theme = &self.theme;
		let fill = (!theme.plain_icons).then_some(theme.accent);
		let icon = svg::line(icon).unwrap_or_default();
		canvas.line_icon(&icon, at, size, theme.text, fill);
	}

	fn draw_battery(&self, canvas: &Canvas) {
		let Some(battery) = self.battery else {
			return;
		};
		let y = self.layout.footer + 24.0;
		self.draw_icon(canvas, icon!("battery"), (17.0, y), 20.0);
		let percent = format!("{}%", battery.percent);
		let line = Rect {
			x: 45.0,
			y,
			w: 200.0,
			h: 20.0,
		};
		let theme = &self.theme;
		canvas.text(&percent, Font::NoteStrong, line, Align::Start, theme.text);
		let rest = Rect {
			x: line.x + canvas.width(&percent, Font::NoteStrong) + 5.0,
			..line
		};
		let text = battery_text(battery.charging, self.seconds_left);
		canvas.text(&text, Font::Note, rest, Align::Start, theme.text_muted);
	}
}

/// The card with its shadow. The footer has another color.
pub fn frame(canvas: &Canvas, theme: &Theme, height: f32, footer: Option<f32>) {
	let card = Rect {
		x: 0.0,
		y: 0.0,
		w: WIDTH,
		h: height,
	};
	if !theme.plain_icons {
		let shadow = Rect {
			x: SHADOW,
			y: SHADOW,
			..card
		};
		canvas.fill_rounded(shadow, CORNER, INK);
	}
	match footer {
		None => canvas.fill_rounded(card, CORNER, theme.card),
		Some(footer) => {
			// Both share the corners of the card.
			canvas.fill_rounded(card, CORNER, theme.window);
			let top = Rect { h: footer, ..card };
			canvas.clipped(top, || canvas.fill_rounded(card, CORNER, theme.card));
			let line = Rect {
				x: 1.0,
				y: footer,
				w: WIDTH - 2.0,
				h: 1.0,
			};
			canvas.fill(line, theme.line);
		}
	}
	canvas.outline_rounded(card, CORNER, 1.0, theme.border);
}

pub fn line_shape(path: &str) -> Shape {
	Shape {
		path: svg::path(path).expect("a valid path"),
		offset: (0.0, 0.0),
		fill: None,
		line: Some(0),
	}
}

pub fn rect(area: Area) -> Rect {
	Rect {
		x: area.x,
		y: area.y,
		w: area.w,
		h: area.h,
	}
}

pub fn grown(at: Rect, by: f32) -> Rect {
	Rect {
		x: at.x - by,
		y: at.y - by,
		w: at.w + 2.0 * by,
		h: at.h + 2.0 * by,
	}
}
