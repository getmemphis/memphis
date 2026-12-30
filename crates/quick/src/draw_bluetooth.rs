//! What the bluetooth page looks like. All sizes are pixels at 100% scaling.

use memphis_core::{
	bluetooth::{Device, Kind, Line, Page, Part, Step, View},
	quick::{Target, WIDTH},
	svg::{self, Segment, Shape},
	theme::{INK, PINK, Theme, YELLOW},
};
use memphis_ui::{Align, Canvas, Font, Rect};

use crate::{
	draw::{frame, grown, rect},
	pieces::{Pieces, icon},
};

const MINT: u32 = 0x5fe0c8;
const LEFT: f32 = 17.0;
const WIDE: f32 = WIDTH - 2.0 * LEFT;

struct Drawer<'a> {
	pieces: Pieces<'a>,
	canvas: &'a Canvas<'a>,
	theme: &'a Theme,
	page: &'a Page,
	hover: Option<Part>,
}

pub fn draw(
	canvas: &Canvas,
	theme: &Theme,
	page: &Page,
	view: &View,
	hover: Option<Target>,
	focus: Option<Target>,
) {
	let part = |t: Option<Target>| match t {
		Some(Target::Bluetooth(part)) => Some(part),
		_ => None,
	};
	let drawer = Drawer {
		pieces: Pieces { canvas, theme },
		canvas,
		theme,
		page,
		hover: part(hover),
	};
	drawer.draw(view, part(focus));
}

fn icon_of(kind: Kind) -> &'static str {
	match kind {
		Kind::Headphones => icon!("headphones"),
		Kind::Speaker => icon!("speaker"),
		Kind::Mouse => icon!("mouse"),
		Kind::Keyboard => icon!("keyboard"),
		Kind::Controller => icon!("controller"),
		Kind::Phone => icon!("phone"),
		Kind::Computer => icon!("display"),
		Kind::Tv => icon!("tv"),
		Kind::Other => icon!("bluetooth"),
	}
}

fn centered(y: f32, h: f32) -> Rect {
	Rect {
		x: LEFT,
		y,
		w: WIDE,
		h,
	}
}

impl Drawer<'_> {
	fn draw(&self, view: &View, focus: Option<Part>) {
		let (canvas, theme, page) = (self.canvas, self.theme, self.page);
		frame(canvas, theme, view.layout.height, None);
		let x = if page.step == Step::Forget {
			LEFT
		} else {
			49.0
		};
		self.pieces.title(&page.title(), x, WIDTH - x - LEFT - 50.0);
		if let (Some(card), Some(device)) = (view.card, page.card()) {
			self.card(rect(card), device);
		}
		for (line, area) in &view.lines {
			self.line(*line, rect(*area));
		}
		self.step(view);
		self.pieces.thumb(view.thumb);
		let (cancel, go) = page.buttons();
		for place in &view.layout.places {
			let Target::Bluetooth(part) = place.target else {
				continue;
			};
			let at = rect(place.area);
			let hover = self.hover == Some(part);
			match part {
				Part::Back => self.pieces.back(at, hover),
				Part::Switch => self.pieces.switch(at, page.on),
				Part::Disconnect => self.pieces.card_button(at, "Disconnect", hover),
				Part::Forget => self.pieces.card_button(at, "Forget", hover),
				Part::TurnOn => self.pieces.button(at, "Turn it on", true, false, hover),
				Part::Cancel => self.pieces.button(at, cancel, false, false, hover),
				Part::Go if page.step == Step::Forget => self.danger(at, go, hover),
				Part::Go => self.pieces.button(at, go, true, page.agreed, hover),
				Part::Device(_) => (),
			}
			if focus == Some(part) {
				let (by, corner) = match part {
					Part::Device(_) => (-2.0, 9.0),
					_ => (3.0, 12.0),
				};
				let color = match part {
					Part::Disconnect | Part::Forget => theme.on_action,
					_ => theme.focus,
				};
				canvas.outline_rounded(grown(at, by), corner, 2.0, color);
			}
		}
	}

	fn danger(&self, at: Rect, name: &str, hover: bool) {
		let (canvas, theme) = (self.canvas, self.theme);
		canvas.fill_rounded(at, 8.0, theme.danger);
		if hover {
			canvas.outline_rounded(grown(at, -3.0), 5.0, 1.0, theme.on_danger);
		}
		canvas.text(name, Font::NoteStrong, at, Align::Center, theme.on_danger);
	}

	fn card(&self, at: Rect, device: &Device) {
		let (canvas, theme) = (self.canvas, self.theme);
		canvas.fill_rounded(at, 12.0, theme.action);
		let on = theme.on_action;
		let fill = (!theme.plain_icons).then_some(PINK);
		let icon = svg::line(icon_of(device.kind)).unwrap_or_default();
		canvas.line_icon(&icon, (at.x + 16.0, at.y + 16.0), 28.0, on, fill);
		let battery = Rect { h: 56.0, ..at };
		let used = device.battery.map_or(16.0, |b| {
			let color = if theme.plain_icons { on } else { YELLOW };
			self.battery(battery, b, on, color)
		});
		let row = |y, h| Rect {
			x: at.x + 56.0,
			y: at.y + y,
			w: at.w - 56.0 - used,
			h,
		};
		let name = row(12.0, 20.0);
		canvas.text(&device.name, Font::NoteStrong, name, Align::Start, on);
		let detail = self.page.detail(device);
		canvas.text(detail, Font::Small, row(31.0, 17.0), Align::Start, on);
	}

	/// At the right end of `at`. Returns how much room it took.
	fn battery(&self, at: Rect, percent: u8, line: u32, inside: u32) -> f32 {
		let canvas = self.canvas;
		let text = format!("{percent}%");
		let wide = canvas.width(&text, Font::NoteStrong).ceil() + 1.0;
		let words = Rect {
			x: at.x + at.w - 14.0 - wide,
			w: wide,
			..at
		};
		canvas.text(&text, Font::NoteStrong, words, Align::Start, line);
		let body = Rect {
			x: words.x - 34.0,
			y: at.y + (at.h - 13.0) / 2.0,
			w: 24.0,
			h: 13.0,
		};
		canvas.outline_rounded(body, 3.5, 1.5, line);
		let knob = Rect {
			x: body.x + 25.0,
			y: body.y + 4.0,
			w: 2.0,
			h: 5.0,
		};
		canvas.fill_rounded(knob, 1.0, line);
		let full = grown(body, -3.0);
		let level = Rect {
			w: (full.w * f32::from(percent.min(100)) / 100.0).max(2.0),
			..full
		};
		canvas.fill_rounded(level, 1.0, inside);
		wide + 14.0 + 42.0
	}

	fn line(&self, line: Line, at: Rect) {
		let (canvas, theme, page) = (self.canvas, self.theme, self.page);
		match line {
			Line::Heading(text, more) => {
				self.pieces.heading(text, at, Align::Start);
				self.pieces.heading(more, at, Align::End);
			}
			Line::Says(text) => self.pieces.says(text, at),
			Line::Off => {
				let place = ((WIDTH - 50.0) / 2.0, at.y + 18.0);
				let off = (!theme.plain_icons).then_some(theme.outline);
				let icon = svg::line(icon!("bluetooth")).unwrap_or_default();
				canvas.line_icon(&icon, place, 50.0, theme.text, off);
				let strong = centered(at.y + 78.0, 32.0);
				let words = "Bluetooth is off";
				canvas.text(words, Font::Title, strong, Align::Center, theme.text);
				let below = centered(at.y + 110.0, 20.0);
				let words = page.needed_by();
				canvas.text(&words, Font::Note, below, Align::Center, theme.text_muted);
			}
			Line::Device(n) => {
				if let Some(device) = page.state.devices.get(n) {
					self.device(device, n, at);
				}
			}
		}
	}

	fn device(&self, device: &Device, n: usize, at: Rect) {
		let (canvas, theme, page) = (self.canvas, self.theme, self.page);
		let hover = self.hover == Some(Part::Device(n));
		if hover {
			self.pieces.hovered(at);
		}
		let place = (at.x + 12.0, at.y + 14.0);
		self.pieces
			.icon(icon_of(device.kind), place, 24.0, theme.text);
		let busy = page.busy.as_ref() == Some(&device.id);
		let used = if !device.paired && !busy {
			let button = Rect {
				x: at.x + at.w - 64.0,
				y: at.y + 10.0,
				w: 52.0,
				h: 32.0,
			};
			let first = page.state.devices.iter().find(|d| !d.paired);
			let main = page.busy.is_none() && first == Some(device);
			self.pieces.button(button, "Pair", main, false, false);
			72.0
		} else if let Some(battery) = device.battery.filter(|_| device.connected) {
			let inside = match (theme.plain_icons, battery) {
				(true, _) => theme.text,
				(_, ..=20) => theme.danger,
				_ => theme.action,
			};
			self.battery(at, battery, theme.text, inside)
		} else {
			12.0
		};
		let row = |y: f32, h: f32| Rect {
			x: at.x + 48.0,
			y: at.y + y,
			w: at.w - 48.0 - used,
			h,
		};
		let name = row(8.0, 20.0);
		canvas.text(&device.name, Font::Note, name, Align::Start, theme.text);
		let (below, detail) = (row(27.0, 17.0), page.detail(device));
		canvas.text(detail, Font::Small, below, Align::Start, theme.text_muted);
	}

	fn step(&self, view: &View) {
		let (canvas, theme, page) = (self.canvas, self.theme, self.page);
		let (strong, [first, second]) = page.words();
		match &page.step {
			Step::List => (),
			Step::Type(_) | Step::Compare(_) => {
				self.rainbow();
				let title = centered(186.0, 32.0);
				canvas.text(&strong, Font::Title, title, Align::Center, theme.text);
				let below = centered(219.0, 20.0);
				canvas.text(&first, Font::Note, below, Align::Center, theme.text_muted);
				if let Step::Type(pin) = &page.step {
					self.digits(pin);
				}
			}
			Step::Forget => {
				let at = centered(59.0, 20.0);
				canvas.text(&first, Font::Note, at, Align::Start, theme.text_muted);
			}
			Step::NotConnected | Step::NotPaired => {
				if let Some(note) = view.note {
					let rest = [first.as_str(), second.as_str()];
					self.pieces.note_box(rect(note), true, &strong, rest);
				}
			}
		}
	}

	fn digits(&self, pin: &str) {
		let (canvas, theme) = (self.canvas, self.theme);
		let count = pin.chars().count() as f32;
		let step = 48.0f32.min(WIDE / count.max(1.0));
		let start = (WIDTH - step * count + 7.0) / 2.0;
		for (n, digit) in pin.chars().enumerate() {
			let at = Rect {
				x: start + step * n as f32,
				y: 254.0,
				w: step - 7.0,
				h: 50.0,
			};
			canvas.fill_rounded(at, 8.0, theme.window);
			canvas.outline_rounded(at, 8.0, 1.0, theme.outline);
			let digit = digit.to_string();
			canvas.text(&digit, Font::Title, at, Align::Center, theme.text);
		}
	}

	/// Around the icon of the device.
	fn rainbow(&self) {
		let (canvas, theme) = (self.canvas, self.theme);
		let colors = match theme.plain_icons {
			true => [theme.text; 3],
			false => [MINT, PINK, YELLOW],
		};
		let (middle, top, bottom) = (76.0, 76.0, 104.0);
		for (n, color) in colors.into_iter().enumerate() {
			let outer = 76.0 - 14.5 * n as f32;
			let inner = outer - 10.5;
			let arc = |r: f32, clockwise, x| Segment::Arc {
				radius: (r, r),
				rotation: 0.0,
				large: false,
				clockwise,
				to: (x, top),
			};
			let band = Shape {
				path: vec![
					Segment::Move((middle - outer, bottom)),
					Segment::Line((middle - outer, top)),
					arc(outer, true, middle + outer),
					Segment::Line((middle + outer, bottom)),
					Segment::Line((middle + inner, bottom)),
					Segment::Line((middle + inner, top)),
					arc(inner, false, middle - inner),
					Segment::Line((middle - inner, bottom)),
					Segment::Close,
				],
				offset: (0.0, 0.0),
				fill: Some(color),
				line: None,
			};
			let at = ((WIDTH - 152.0) / 2.0, 68.0);
			canvas.line_icon(&[band], at, 24.0, INK, Some(color));
		}
		let kind = self.page.about.as_ref().map_or(Kind::Other, |d| d.kind);
		let place = ((WIDTH - 40.0) / 2.0, 126.0);
		self.pieces.icon(icon_of(kind), place, 40.0, theme.text);
	}
}

/// The words of a page that can't be pressed, for screen readers.
pub fn words(page: &Page, view: &View) -> Vec<String> {
	let lines = view.lines.iter().flat_map(|(line, _)| match line {
		Line::Heading(text, more) => vec![(*text).to_string(), (*more).into()],
		Line::Says(text) => vec![(*text).into()],
		Line::Off => vec!["Bluetooth is off".into(), page.needed_by()],
		Line::Device(_) => Vec::new(),
	});
	let (strong, [first, second]) = page.words();
	let step = format!("{strong} {first} {second}");
	let all = [page.title(), step.trim().into()].into_iter().chain(lines);
	all.filter(|w| !w.is_empty()).collect()
}
