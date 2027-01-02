//! The grid of tray icons and the label above it. All sizes are pixels at
//! 100% scaling.

use memphis_core::{
	theme::{INK, Theme},
	tray::Grid,
};
use memphis_ui::{Align, Canvas, Font, Image, Rect, Size};

/// Between the grid and the bar, and the label and what it is about.
pub const GAP: f32 = 9.0;
/// To the sides of the monitor.
pub const MARGIN: f32 = 12.0;
pub const LABEL_HEIGHT: f32 = 30.0;

const CORNER: f32 = 14.0;
const SHADOW: f32 = 4.0;
/// Bigger pictures are made smaller.
const PICTURE: f32 = 24.0;
const PADDING: f32 = 12.0;
/// Between the name and the rest.
const SPACE: f32 = 5.0;
/// Of an icon that is being dragged.
pub const DRAGGED: Size = Size { w: 36.0, h: 36.0 };

pub struct IconView<'a> {
	pub name: &'a str,
	pub image: Option<&'a Image>,
	/// It is being dragged, only its place is left.
	pub away: bool,
}

/// With the shadow.
pub fn size(grid: &Grid) -> Size {
	let (w, h) = grid.size();
	Size {
		w: w + SHADOW,
		h: h + SHADOW,
	}
}

pub fn draw(
	canvas: &Canvas,
	theme: &Theme,
	scale: f32,
	grid: &Grid,
	icons: &[IconView],
	hover: Option<usize>,
) {
	let (w, h) = grid.size();
	let card = Rect {
		x: 0.0,
		y: 0.0,
		w,
		h,
	};
	if !theme.plain_icons {
		let shadow = Rect {
			x: SHADOW,
			y: SHADOW,
			..card
		};
		canvas.fill_rounded(shadow, CORNER, INK);
	}
	canvas.fill_rounded(card, CORNER, theme.card);
	canvas.outline_rounded(card, CORNER, 1.0, theme.border);
	// Only to drop something into.
	let empty = [IconView {
		name: "",
		image: None,
		away: true,
	}];
	let icons = if icons.is_empty() { &empty } else { icons };
	for (at, icon) in icons.iter().enumerate() {
		let cell = grid.cell(at);
		let cell = Rect {
			x: cell.x,
			y: cell.y,
			w: cell.w,
			h: cell.h,
		};
		if hover == Some(at) {
			canvas.fill_rounded(cell, 10.0, theme.active);
			if theme.plain_icons {
				canvas.outline_rounded(cell, 10.0, 1.0, theme.text);
			}
		}
		draw_icon(canvas, cell, scale, icon, (theme.text, theme.outline));
	}
}

/// In the middle of `cell`, on whole pixels so it stays sharp. The colors are
/// for text and for outlines.
pub fn draw_icon(
	canvas: &Canvas,
	cell: Rect,
	scale: f32,
	icon: &IconView,
	(text, outline): (u32, u32),
) {
	if icon.away {
		let size = cell.w.min(cell.h) - 4.0;
		let place = Rect {
			x: cell.x + (cell.w - size) / 2.0,
			y: cell.y + (cell.h - size) / 2.0,
			w: size,
			h: size,
		};
		canvas.dashed_rounded(place, 8.0, 1.5, outline);
		return;
	}
	let Some(image) = icon.image else {
		let first = icon.name.chars().find(|c| c.is_alphanumeric());
		let first: String = first.into_iter().flat_map(char::to_uppercase).collect();
		let (x, y) = (cell.x + cell.w / 2.0, cell.y + cell.h / 2.0);
		let around = Rect {
			x: x - 11.0,
			y: y - 11.0,
			w: 22.0,
			h: 22.0,
		};
		canvas.outline_rounded(around, 5.0, 1.0, text);
		canvas.text(&first, Font::NoteStrong, cell, Align::Center, text);
		return;
	};
	let (w, h) = (image.width as f32 / scale, image.height as f32 / scale);
	let smaller = (PICTURE / w.max(h)).min(1.0);
	let (w, h) = (w * smaller, h * smaller);
	let whole = |at: f32| (at * scale).round() / scale;
	canvas.image(
		image,
		Rect {
			x: whole(cell.x + (cell.w - w) / 2.0),
			y: whole(cell.y + (cell.h - h) / 2.0),
			w,
			h,
		},
	);
}

pub fn label_width(canvas: &Canvas, name: &str, rest: &str) -> f32 {
	let rest = match rest {
		"" => 0.0,
		rest => SPACE + canvas.width(rest, Font::Note),
	};
	// Rounded up, or the last letter turns into dots.
	(2.0 * PADDING + canvas.width(name, Font::NoteStrong) + rest).ceil() + 1.0
}

pub fn draw_label(canvas: &Canvas, theme: &Theme, width: f32, name: &str, rest: &str) {
	let colors = theme.bar();
	let all = Rect {
		x: 0.0,
		y: 0.0,
		w: width,
		h: LABEL_HEIGHT,
	};
	canvas.fill_rounded(all, 8.0, colors.back);
	canvas.outline_rounded(all, 8.0, 1.0, colors.edge);
	let inside = Rect {
		x: PADDING,
		w: width - 2.0 * PADDING,
		..all
	};
	canvas.text(name, Font::NoteStrong, inside, Align::Start, colors.text);
	let after = canvas.width(name, Font::NoteStrong) + SPACE;
	if !rest.is_empty() && after < inside.w {
		let inside = Rect {
			x: inside.x + after,
			w: inside.w - after,
			..inside
		};
		canvas.text(rest, Font::Note, inside, Align::Start, colors.text_muted);
	}
}
