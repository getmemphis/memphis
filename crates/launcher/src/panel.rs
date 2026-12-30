use memphis_ui::{Canvas, Color, Font, Panel, Rect, Size};
use windows::{Win32::Graphics::Gdi::HMONITOR, core::Result};

const WIDTH: f32 = 600.0;
const SHADOW: f32 = 8.0;
const HEADER: f32 = 72.0;
const ROW: f32 = 48.0;
const FOOTER: f32 = 48.0;

pub fn show(panel: &mut Panel, monitor: HMONITOR) -> Result<()> {
	let height = HEADER + 6.0 * ROW + FOOTER;
	let size = Size {
		w: WIDTH + SHADOW,
		h: height + SHADOW,
	};
	panel.show(monitor, size, |canvas| draw(canvas, height))
}

fn draw(canvas: &Canvas, height: f32) {
	let ink = Color(0x14103d);
	let card = Rect {
		x: 0.0,
		y: 0.0,
		w: WIDTH,
		h: height,
	};
	let shadow = Rect {
		x: SHADOW,
		y: SHADOW,
		..card
	};
	canvas.fill_rounded(shadow, 16.0, ink);
	canvas.fill_rounded(card, 16.0, Color(0xffffff));
	canvas.outline_rounded(card, 16.0, 1.0, ink);
	let line = |y, h| Rect {
		x: 72.0,
		y,
		w: 500.0,
		h,
	};
	canvas.text(
		"Open something",
		Font::Title,
		line(0.0, HEADER),
		Color(0x8a86ad),
	);
	canvas.text("Żółw Browser", Font::Body, line(HEADER, ROW), ink);
	canvas.text("Strong", Font::Strong, line(HEADER + ROW, ROW), ink);
	canvas.text(
		"Last opened",
		Font::Small,
		line(HEADER + 2.0 * ROW, ROW),
		ink,
	);
}
