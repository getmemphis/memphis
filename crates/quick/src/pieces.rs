//! What the pages of quick settings are made of.

use memphis_core::{
	quick::Area,
	svg,
	theme::{INK, PINK, Theme, YELLOW},
};
use memphis_ui::{Align, Canvas, Font, Rect};

use crate::draw::{grown, line_shape, rect};

macro_rules! icon {
	($name:literal) => {
		include_str!(concat!("../../../assets/icons/line/", $name, ".svg"))
	};
}
pub(crate) use icon;

#[derive(Clone, Copy)]
pub struct Pieces<'a> {
	pub canvas: &'a Canvas<'a>,
	pub theme: &'a Theme,
}

impl Pieces<'_> {
	pub fn title(&self, text: &str, x: f32, width: f32) {
		let at = Rect {
			x,
			y: 13.0,
			w: width,
			h: 36.0,
		};
		self.canvas
			.text(text, Font::Title, at, Align::Start, self.theme.text);
	}

	pub fn back(&self, at: Rect, hover: bool) {
		if hover {
			self.canvas.fill_rounded(at, 10.0, self.theme.active);
		}
		let back = line_shape("M10 3L5 8L10 13");
		let middle = (at.x + 10.0, at.y + 10.0);
		self.canvas
			.line_icon(&[back], middle, 24.0, self.theme.text, None);
	}

	/// Behind a line of a list with the mouse on it.
	pub fn hovered(&self, at: Rect) {
		self.canvas.fill_rounded(at, 10.0, self.theme.active);
		if self.theme.plain_icons {
			self.canvas.outline_rounded(at, 10.0, 1.0, self.theme.text);
		}
	}

	pub fn heading(&self, text: &str, at: Rect, align: Align) {
		let at = Rect {
			x: at.x + 8.0,
			y: at.y + 11.0,
			w: at.w - 16.0,
			h: 17.0,
		};
		self.canvas
			.text(text, Font::Small, at, align, self.theme.text_muted);
	}

	pub fn says(&self, text: &str, at: Rect) {
		let at = Rect {
			x: at.x + 8.0,
			w: at.w - 16.0,
			..at
		};
		self.canvas
			.text(text, Font::Note, at, Align::Start, self.theme.text_muted);
	}

	pub fn thumb(&self, at: Option<Area>) {
		if let Some(at) = at {
			self.canvas.fill_rounded(rect(at), 1.5, self.theme.outline);
		}
	}

	pub fn icon(&self, icon: &str, at: (f32, f32), size: f32, line: u32) {
		let fill = (!self.theme.plain_icons).then_some(self.theme.accent);
		let icon = svg::line(icon).unwrap_or_default();
		self.canvas.line_icon(&icon, at, size, line, fill);
	}

	pub fn switch(&self, at: Rect, on: bool) {
		let (canvas, theme) = (self.canvas, self.theme);
		let (back, edge, knob) = match on {
			true => (theme.action, theme.action, theme.on_action),
			false => (theme.card, theme.outline, theme.text_muted),
		};
		let body = grown(at, -1.0);
		canvas.fill_rounded(body, 11.0, back);
		canvas.outline_rounded(body, 11.0, 1.5, edge);
		let knob_at = Rect {
			x: at.x + if on { 25.0 } else { 5.0 },
			y: at.y + 5.0,
			w: 14.0,
			h: 14.0,
		};
		canvas.fill_rounded(knob_at, 7.0, knob);
	}

	pub fn card_button(&self, at: Rect, name: &str, hover: bool) {
		let (canvas, theme) = (self.canvas, self.theme);
		let (back, text) = match theme.plain_icons {
			true => (theme.card, theme.text),
			false => (INK, 0xffffff),
		};
		canvas.fill_rounded(at, 8.0, back);
		if hover {
			canvas.outline_rounded(grown(at, -3.0), 5.0, 1.0, text);
		}
		canvas.text(name, Font::NoteStrong, at, Align::Center, text);
	}

	/// The main one waits while something is going on.
	pub fn button(&self, at: Rect, name: &str, main: bool, waits: bool, hover: bool) {
		let (canvas, theme) = (self.canvas, self.theme);
		let waits = main && waits;
		let (back, text) = match (main, waits) {
			(true, false) => (theme.action, theme.on_action),
			(true, true) => (theme.active, theme.text_muted),
			_ if hover => (theme.active, theme.text),
			_ => (theme.card, theme.text),
		};
		canvas.fill_rounded(at, 8.0, back);
		if !main || theme.plain_icons {
			canvas.outline_rounded(at, 8.0, 1.0, theme.outline);
		}
		if hover && !waits && (main || theme.plain_icons) {
			canvas.outline_rounded(grown(at, -3.0), 5.0, 1.0, text);
		}
		canvas.text(name, Font::NoteStrong, at, Align::Center, text);
	}

	pub fn note_box(&self, at: Rect, warns: bool, strong: &str, rest: [&str; 2]) {
		let (canvas, theme) = (self.canvas, self.theme);
		let text = match theme.plain_icons {
			true => {
				canvas.outline_rounded(at, 8.0, 1.0, theme.text);
				theme.text
			}
			false => {
				canvas.fill_rounded(at, 8.0, YELLOW);
				INK
			}
		};
		let lines = 1 + rest.iter().filter(|r| !r.is_empty()).count();
		let mut y = at.y + (at.h - 18.0 * lines as f32) / 2.0;
		let icon = if warns {
			icon!("warning")
		} else {
			icon!("lock")
		};
		let icon = svg::line(icon).unwrap_or_default();
		let fill = (!theme.plain_icons).then_some(PINK);
		canvas.line_icon(&icon, (at.x + 12.0, y), 20.0, text, fill);
		let rows = [(strong, Font::NoteStrong)].into_iter();
		for (words, font) in rows.chain(rest.map(|r| (r, Font::Note))) {
			let row = Rect {
				x: at.x + 42.0,
				y,
				w: at.w - 50.0,
				h: 18.0,
			};
			canvas.text(words, font, row, Align::Start, text);
			y += 18.0;
		}
	}
}
