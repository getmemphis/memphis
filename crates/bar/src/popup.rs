//! The volume popup. All sizes are pixels at 100% scaling.

use memphis_core::{
	bar::Volume,
	rainbow::{self, RADII, band, filled, stroke},
	svg::{Segment, Shape},
	theme::Theme,
};
use memphis_ui::{Align, Canvas, Font, Rect, Size};

pub const SIZE: Size = Size { w: 216.0, h: 208.0 };
/// Between the popup and the bar.
pub const GAP: f32 = 32.0;

const CORNER: f32 = 20.0;
/// Where the rainbow is.
const AT: (f32, f32) = (20.0, 21.0);
const SCALE: f32 = 0.88;

pub fn draw(canvas: &Canvas, theme: &Theme, volume: Volume, output: &str) {
	let colors = theme.bar();
	let all = Rect {
		x: 0.0,
		y: 0.0,
		w: SIZE.w,
		h: SIZE.h,
	};
	canvas.fill_rounded(all, CORNER, colors.back);
	canvas.outline_rounded(all, CORNER, 1.0, colors.edge);

	let fill = |path, color| {
		let shape = Shape {
			path,
			offset: (0.0, 0.0),
			fill: Some(color),
			line: None,
		};
		// Icons are 24 wide.
		canvas.line_icon(&[shape], AT, 24.0 * SCALE, 0, Some(color));
	};
	let edge = |path| {
		let shape = Shape {
			path,
			offset: (0.0, 0.0),
			fill: None,
			line: Some(0),
		};
		canvas.line_icon(&[shape], AT, 24.0 * SCALE, colors.edge, None);
	};
	let bright = |color| if volume.muted { colors.faint } else { color };
	let arcs = RADII.into_iter().zip(filled(volume.percent));
	for ((radius, share), color) in arcs.zip(theme.rainbow()) {
		match theme.plain_icons {
			true => edge(band(radius, 1.0)),
			false => fill(band(radius, 1.0), colors.hover),
		}
		if share > 0.0 {
			fill(band(radius, share), bright(color));
		}
	}
	fill(rainbow::middle(), bright(colors.text));
	if volume.muted {
		let line = |width| -> Vec<Segment> { stroke((30.0, 14.0), (170.0, 104.0), width) };
		fill(line(16.0), colors.back);
		fill(line(7.0), colors.icon.unwrap_or(colors.text));
	}

	let row = |y, h| Rect {
		x: 16.0,
		y,
		w: SIZE.w - 32.0,
		h,
	};
	let text = match volume.muted {
		true => "Muted".into(),
		false => volume.percent.to_string(),
	};
	canvas.text(
		&text,
		Font::Large,
		row(122.0, 48.0),
		Align::Center,
		colors.text,
	);
	canvas.text(
		output,
		Font::Small,
		row(166.0, 20.0),
		Align::Center,
		colors.text_muted,
	);
}
