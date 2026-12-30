//! What the panel looks like. All sizes are pixels at 100% scaling.

use std::collections::HashMap;

use memphis_core::{
	launcher::{
		Entry, Icon, Mode,
		field::Field,
		list::List,
		sum::{Sum, grouped},
	},
	svg::{self, Tile},
	theme::{INK, Theme},
};
use memphis_ui::{Align, Canvas, Font, Image, Marks, Rect, Screen, Size};

pub const MAX_ROWS: usize = 6;

const WIDTH: f32 = 602.0;
const SHADOW: f32 = 8.0;
const CORNER: f32 = 16.0;
/// From the top to the first row, with the lines around it.
const HEADER: f32 = 82.0;
const ROW: f32 = 48.0;
const FOOTER: f32 = 50.0;
const TEXT_LEFT: f32 = 73.0;
const NAME_LEFT: f32 = 61.0;
const RIGHT: f32 = 25.0;
/// Height of the result of a sum.
const SUM: f32 = 144.0;

const MODES: [(&str, &str, Mode); 3] = [
	(">", "Run", Mode::Run),
	("=", "Sum", Mode::Sum),
	(":", "Power", Mode::Power),
];

/// Everything there is to show.
pub struct View<'a> {
	pub theme: Theme,
	pub field: &'a Field,
	pub mode: Mode,
	pub list: &'a List,
	pub sum: &'a Sum,
	/// Shown when there are no results.
	pub empty: &'a str,
	/// Replaces the help at the bottom.
	pub hint: Option<&'a str>,
	/// Icons that were loaded so far, by entry.
	pub icons: &'a HashMap<String, Image>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
	/// A byte position in the text.
	Text(usize),
	/// Counted from the first visible one.
	Row(usize),
	Mode(Mode),
}

pub struct Layout {
	pub width: f32,
	pub rows: usize,
}

impl Layout {
	pub fn on(screen: &Screen) -> Self {
		let space = screen.size();
		let height = space.h * 0.88 - HEADER - FOOTER - 3.0 * SHADOW;
		Self {
			width: WIDTH.min(space.w - 5.0 * SHADOW),
			rows: ((height / ROW) as usize).clamp(1, MAX_ROWS),
		}
	}

	fn height(&self, view: &View) -> f32 {
		let content = match view.mode {
			Mode::Sum => SUM,
			_ => view.list.visible().len().max(1) as f32 * ROW + SHADOW,
		};
		HEADER + content + FOOTER
	}

	/// With the shadow.
	pub fn size(&self, view: &View) -> Size {
		Size {
			w: self.width + SHADOW,
			h: self.height(view) + SHADOW,
		}
	}

	pub fn row(&self, row: usize) -> Rect {
		Rect {
			x: 9.0,
			y: HEADER + row as f32 * ROW,
			w: self.width - 18.0,
			h: ROW,
		}
	}

	pub fn text(&self) -> Rect {
		Rect {
			x: TEXT_LEFT,
			y: 1.0,
			w: self.width - TEXT_LEFT - RIGHT,
			h: 72.0,
		}
	}

	/// What is at this place.
	pub fn target(&self, canvas: &Canvas, view: &View, x: f32, y: f32) -> Option<Target> {
		let text = self.text();
		if y < HEADER {
			let x = x - text.x + scrolled(canvas, view.field, text.w);
			let at = canvas.position_at(view.field.text(), Font::Title, x);
			return Some(Target::Text(at));
		}
		let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
		if view.mode != Mode::Sum {
			let rows = 0..view.list.visible().len();
			if let Some(row) = rows.into_iter().find(|row| inside(&self.row(*row))) {
				return Some(Target::Row(row));
			}
		}
		let footer = self.height(view) - FOOTER;
		let modes = modes(canvas, footer);
		let mode = modes.iter().find(|(area, ..)| inside(area))?;
		Some(Target::Mode(mode.1.2))
	}

	pub fn draw(&self, canvas: &Canvas, view: &View) {
		let theme = &view.theme;
		let card = Rect {
			x: 0.0,
			y: 0.0,
			w: self.width,
			h: self.height(view),
		};
		if !theme.plain_icons {
			let shadow = Rect {
				x: SHADOW,
				y: SHADOW,
				..card
			};
			canvas.fill_rounded(shadow, CORNER, INK);
		}
		// The footer has another color, but shares the corners of the card.
		canvas.fill_rounded(card, CORNER, theme.window);
		let footer = card.h - FOOTER;
		let top = Rect { h: footer, ..card };
		canvas.clipped(top, || canvas.fill_rounded(card, CORNER, theme.card));
		for y in [73.0, footer] {
			let line = Rect {
				x: 1.0,
				y,
				w: self.width - 2.0,
				h: 1.0,
			};
			canvas.fill(line, theme.line);
		}
		canvas.outline_rounded(card, CORNER, 1.0, theme.border);

		self.draw_header(canvas, view);
		if view.mode == Mode::Sum {
			self.draw_sum(canvas, view);
		} else if view.list.count() == 0 {
			let line = Rect {
				x: TEXT_LEFT,
				w: self.width - TEXT_LEFT - RIGHT,
				..self.row(0)
			};
			canvas.text(view.empty, Font::Body, line, Align::Start, theme.text_muted);
		} else {
			for (row, entry) in view.list.visible().iter().enumerate() {
				self.draw_row(canvas, view, row, entry);
			}
		}
		self.draw_footer(canvas, view, footer);
	}

	fn draw_header(&self, canvas: &Canvas, view: &View) {
		let theme = &view.theme;
		let icon = match view.mode {
			Mode::Search => "launcher-search",
			Mode::Run => "launcher-run",
			Mode::Sum => "calc",
			Mode::Power => "launcher-power",
		};
		if let Some(tile) = tile(icon) {
			canvas.tile(&tile, (17.0, 17.0), 40.0, theme, theme.text);
		}
		let area = self.text();
		let field = view.field;
		let text = field.text();
		if text.is_empty() {
			let hint = "Open something";
			canvas.text(hint, Font::Title, area, Align::Start, theme.outline);
		}
		let start = area.x - scrolled(canvas, field, area.w);
		let x = |at: usize| start + canvas.width(&text[..at], Font::Title);
		// A bit of room for the cursor at the end.
		let clip = Rect {
			x: area.x - 1.0,
			w: area.w + 4.0,
			..area
		};
		canvas.clipped(clip, || {
			let selection = field.selection();
			if !selection.is_empty() {
				let left = x(selection.start);
				let part = Rect {
					x: left,
					y: 21.0,
					w: x(selection.end) - left,
					h: 32.0,
				};
				canvas.fill_rounded(part, 4.0, theme.action);
			}
			let whole = Rect {
				x: start,
				w: f32::from(u16::MAX),
				..area
			};
			canvas.text(text, Font::Title, whole, Align::Start, theme.text);
			if !selection.is_empty() {
				let left = x(selection.start);
				let part = Rect {
					x: left,
					w: x(selection.end) - left,
					..area
				};
				canvas.clipped(part, || {
					canvas.text(text, Font::Title, whole, Align::Start, theme.on_action);
				});
			}
			let cursor = Rect {
				x: x(field.cursor()) - 1.0,
				y: 23.0,
				w: 2.0,
				h: 28.0,
			};
			canvas.fill(cursor, theme.focus);
		});
	}

	fn draw_sum(&self, canvas: &Canvas, view: &View) {
		let theme = &view.theme;
		let line = |y, h| Rect {
			x: RIGHT,
			y,
			w: self.width - 2.0 * RIGHT,
			h,
		};
		match view.sum {
			Sum::Unfinished => (),
			Sum::Result(result) => {
				let label = line(102.0, 20.0);
				canvas.text(
					"Enter copies it",
					Font::Note,
					label,
					Align::Start,
					theme.text_muted,
				);
				let result = grouped(result);
				let fits = canvas.width(&result, Font::Huge) <= line(0.0, 0.0).w;
				let font = if fits { Font::Huge } else { Font::Title };
				canvas.text(&result, font, line(122.0, 76.0), Align::Start, theme.text);
			}
			Sum::Problem(problem) => {
				let whole = line(HEADER, SUM - SHADOW);
				canvas.text(problem, Font::Title, whole, Align::Start, theme.text);
			}
		}
	}

	fn draw_row(&self, canvas: &Canvas, view: &View, row: usize, entry: &Entry) {
		let theme = &view.theme;
		let area = self.row(row);
		let selected = row == view.list.selected_row();
		let (text, muted, mark) = if selected {
			canvas.fill_rounded(area, 10.0, theme.action);
			(theme.on_action, theme.on_action, theme.mark_on_action)
		} else {
			(theme.text, theme.text_muted, theme.mark)
		};

		let at = (area.x + 8.0, area.y + 8.0);
		let place = Rect {
			x: at.0,
			y: at.1,
			w: 32.0,
			h: 32.0,
		};
		match (&entry.icon, view.icons.get(&entry.id)) {
			(Icon::Tile(name), _) => {
				if selected && !theme.plain_icons {
					let ring = Rect {
						x: at.0 - 2.0,
						y: at.1 - 2.0,
						w: 36.0,
						h: 36.0,
					};
					canvas.fill_rounded(ring, 9.2, 0xffffff);
				}
				if let Some(tile) = tile(name) {
					canvas.tile(&tile, at, 32.0, theme, text);
				}
			}
			(_, Some(image)) => canvas.image(image, place),
			// Not loaded yet, or there is none.
			(_, None) => {
				let first = entry.name.chars().find(|c| c.is_alphanumeric());
				let first: String = first.into_iter().flat_map(char::to_uppercase).collect();
				canvas.fill_rounded(place, 7.2, theme.active);
				canvas.text(&first, Font::Strong, place, Align::Center, theme.text);
			}
		}

		let right = area.x + area.w - 16.0;
		let detail = canvas
			.width(&entry.detail, Font::Small)
			.min(area.w / 2.0)
			.ceil();
		let end = Rect {
			x: right - detail,
			w: detail + 1.0,
			..area
		};
		canvas.text(&entry.detail, Font::Small, end, Align::End, muted);
		let gap = if detail > 0.0 { 16.0 } else { 0.0 };
		let name = Rect {
			x: NAME_LEFT,
			w: right - detail - gap - NAME_LEFT,
			..area
		};
		let marks = Marks {
			positions: &entry.matched,
			color: mark,
		};
		let font = if selected { Font::Strong } else { Font::Body };
		canvas.marked_text(&entry.name, font, name, Align::Start, text, marks);
	}

	fn draw_footer(&self, canvas: &Canvas, view: &View, top: f32) {
		let theme = &view.theme;
		let mut end = 0.0;
		for (area, (sign, label, mode)) in modes(canvas, top) {
			if mode == view.mode {
				canvas.fill_rounded(area, 8.0, theme.active);
				if theme.plain_icons {
					canvas.outline_rounded(area, 8.0, 1.0, theme.text);
				}
			}
			let key = Rect {
				x: area.x + 8.0,
				y: top + 15.0,
				w: 20.0,
				h: 20.0,
			};
			canvas.outline_rounded(key, 5.0, 1.0, theme.outline);
			canvas.text(sign, Font::Small, key, Align::Center, theme.text);
			let label_area = Rect {
				x: area.x + 34.0,
				w: area.w,
				..area
			};
			canvas.text(
				label,
				Font::Small,
				label_area,
				Align::Start,
				theme.text_muted,
			);
			end = area.x + area.w;
		}
		let hint = view.hint.unwrap_or(match view.mode {
			Mode::Sum => "Esc to clear",
			_ => "Up and down to move, Enter to open",
		});
		let space = Rect {
			x: end + 8.0,
			y: top + 9.0,
			w: self.width - 13.0 - end - 8.0,
			h: 32.0,
		};
		// Rather nothing than half of it.
		if canvas.width(hint, Font::Small) <= space.w {
			canvas.text(hint, Font::Small, space, Align::End, theme.text_muted);
		}
	}
}

type ModeInfo = (&'static str, &'static str, Mode);

fn modes(canvas: &Canvas, top: f32) -> [(Rect, ModeInfo); 3] {
	let mut x = 9.0;
	MODES.map(|info| {
		let area = Rect {
			x,
			y: top + 9.0,
			w: 42.0 + canvas.width(info.1, Font::Small),
			h: 32.0,
		};
		x += area.w + 4.0;
		(area, info)
	})
}

/// How far the text is moved left to keep the cursor visible.
fn scrolled(canvas: &Canvas, field: &Field, width: f32) -> f32 {
	let before = &field.text()[..field.cursor()];
	(canvas.width(before, Font::Title) - width).max(0.0)
}

/// The drawn icons.
fn tile(name: &str) -> Option<Tile> {
	macro_rules! tiles {
		($($name:literal),*) => {
			match name {
				$($name => include_str!(concat!("../../../assets/icons/tile/", $name, ".svg")),)*
				_ => return None,
			}
		};
	}
	svg::tile(tiles!(
		"launcher-search",
		"launcher-run",
		"launcher-power",
		"calc",
		"terminal",
		"folder",
		"gamepad",
		"sign-in",
		"sleep",
		"sign-out",
		"restart",
		"power",
		"desktop",
		"startup"
	))
}
