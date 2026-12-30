//! The popups for volume and brightness. All sizes are pixels at 100% scaling.

use memphis_core::{
	bar::Volume,
	rainbow::{self, RADII, band, filled, stroke},
	sunrise,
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

/// What a popup shows.
pub enum Level<'a> {
	/// With the name of the output.
	Volume(Volume, &'a str),
	/// In percent.
	Brightness(u8),
}

impl Level<'_> {
	/// For screen readers.
	pub fn text(&self) -> String {
		match self {
			Self::Volume(volume, _) if volume.muted => "Muted".into(),
			Self::Volume(volume, _) => format!("Volume {}%", volume.percent),
			Self::Brightness(percent) => format!("Brightness {percent}%"),
		}
	}
}

pub fn draw(canvas: &Canvas, theme: &Theme, level: &Level) {
	let colors = theme.bar();
	let all = Rect {
		x: 0.0,
		y: 0.0,
		w: SIZE.w,
		h: SIZE.h,
	};
	canvas.fill_rounded(all, CORNER, colors.back);
	canvas.outline_rounded(all, CORNER, 1.0, colors.edge);

	let (number, name) = match *level {
		Level::Volume(volume, output) => {
			rainbow(canvas, theme, volume);
			let muted = volume.muted.then(|| "Muted".into());
			(muted.unwrap_or_else(|| volume.percent.to_string()), output)
		}
		Level::Brightness(percent) => {
			sun(canvas, theme, percent);
			(percent.to_string(), "Brightness")
		}
	};
	let row = |y, h| Rect {
		x: 16.0,
		y,
		w: SIZE.w - 32.0,
		h,
	};
	canvas.text(
		&number,
		Font::Large,
		row(122.0, 48.0),
		Align::Center,
		colors.text,
	);
	canvas.text(
		name,
		Font::Small,
		row(166.0, 20.0),
		Align::Center,
		colors.text_muted,
	);
}

fn sun(canvas: &Canvas, theme: &Theme, percent: u8) {
	let colors = theme.bar();
	let [yellow, pink, ..] = theme.rainbow();
	let part = |x: f32, y: f32, w: f32, h: f32| Rect {
		x: AT.0 + x * SCALE,
		y: AT.1 + y * SCALE,
		w: w * SCALE,
		h: h * SCALE,
	};
	let line = |from, to, width, color| {
		let shape = Shape {
			path: stroke(from, to, width),
			offset: (0.0, 0.0),
			fill: Some(color),
			line: None,
		};
		canvas.line_icon(&[shape], AT, 24.0 * SCALE, 0, Some(color));
	};
	for (from, to) in sunrise::rays(percent) {
		line(from, to, 6.0, yellow);
	}
	let (r, (x, y)) = (sunrise::RADIUS, sunrise::center(percent));
	let disc = part(x - r, y - r, 2.0 * r, 2.0 * r);
	canvas.fill_rounded(disc, r * SCALE, yellow);
	for (below, height) in sunrise::STRIPES {
		canvas.fill(part(60.0, y + below, 80.0, height), colors.back);
	}
	// Whatever hasn't risen yet.
	canvas.fill(part(0.0, sunrise::HORIZON, 200.0, r + 4.0), colors.back);
	line((16.0, 101.0), (184.0, 101.0), 7.0, pink);
}

fn rainbow(canvas: &Canvas, theme: &Theme, volume: Volume) {
	let colors = theme.bar();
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
}
