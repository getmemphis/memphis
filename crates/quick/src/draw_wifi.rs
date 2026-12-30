//! What the Wi-Fi page looks like. All sizes are pixels at 100% scaling.

use memphis_core::{
	launcher::field::Field,
	quick::Target,
	svg::{self, Shape},
	theme::{PINK, Theme, YELLOW},
	wifi::{Line, Lock, Network, Page, Part, Step, View, signal},
};
use memphis_ui::{Align, Canvas, Font, Rect};

use crate::{
	draw::{frame, grown, line_shape, rect},
	pieces::{Pieces, icon},
};

struct Drawer<'a> {
	pieces: Pieces<'a>,
	canvas: &'a Canvas<'a>,
	theme: &'a Theme,
	page: &'a Page,
	hover: Option<Part>,
	focus: Option<Part>,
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
		Some(Target::Wifi(part)) => Some(part),
		_ => None,
	};
	let drawer = Drawer {
		pieces: Pieces { canvas, theme },
		canvas,
		theme,
		page,
		hover: part(hover),
		focus: part(focus),
	};
	drawer.draw(view);
}

/// What a password looks like.
pub fn dots(text: &str) -> String {
	"\u{2022}".repeat(text.chars().count())
}

/// The byte in the text of a field at this place, from the left of the field.
pub fn position(canvas: &Canvas, page: &Page, part: Part, width: f32, x: f32) -> usize {
	let (field, secret) = field(page, part);
	let shown = shown(field, secret);
	let x = x - INSET + scrolled(canvas, &shown, field, secret, width - 2.0 * INSET);
	let at = canvas.position_at(&shown, Font::Note, x);
	if !secret {
		return at;
	}
	let count = shown[..at].chars().count();
	let mut stops = field.text().char_indices().map(|(at, _)| at);
	stops.nth(count).unwrap_or(field.text().len())
}

const INSET: f32 = 13.0;

fn field(page: &Page, part: Part) -> (&Field, bool) {
	match part {
		Part::Name => (&page.name, false),
		_ => (&page.password, !page.visible),
	}
}

fn shown(field: &Field, secret: bool) -> String {
	match secret {
		true => dots(field.text()),
		false => field.text().into(),
	}
}

/// Where a byte of the text is in what is shown.
fn shown_at(field: &Field, secret: bool, at: usize) -> usize {
	match secret {
		true => dots(&field.text()[..at]).len(),
		false => at,
	}
}

fn scrolled(canvas: &Canvas, shown: &str, field: &Field, secret: bool, width: f32) -> f32 {
	let before = &shown[..shown_at(field, secret, field.cursor())];
	(canvas.width(before, Font::Note) - width).max(0.0)
}

impl Drawer<'_> {
	fn draw(&self, view: &View) {
		let (canvas, theme, page) = (self.canvas, self.theme, self.page);
		frame(canvas, theme, view.layout.height, None);
		let title = match (page.step, &page.about) {
			(Step::List, _) => "Wi-Fi",
			(Step::Hidden, _) => "Hidden network",
			(_, Some(network)) => &network.name,
			_ => "Wi-Fi",
		};
		let icon = page.about.as_ref().filter(|_| page.step != Step::List);
		let room = if page.step == Step::List {
			270.0
		} else {
			290.0
		};
		self.pieces.title(title, 49.0, room);
		if let Some(network) = icon.filter(|n| n.bars > 0) {
			self.signal((351.0, 17.0), 24.0, network.bars, theme.text, theme.line);
		}
		if let Some(card) = view.card
			&& let Some(network) = page.connected()
		{
			self.card(rect(card), network);
		}
		for (line, area) in &view.lines {
			self.line(*line, rect(*area));
		}
		if let Some(note) = view.note {
			let (strong, rest, icon) = page.note();
			self.pieces.note_box(rect(note), icon, strong, rest);
		}
		if let (Some(area), Some(error)) = (view.error, page.error) {
			canvas.text(error, Font::Small, rect(area), Align::Start, theme.danger);
		}
		self.pieces.thumb(view.thumb);
		let (cancel, go) = page.buttons();
		for place in &view.layout.places {
			let Target::Wifi(part) = place.target else {
				continue;
			};
			let at = rect(place.area);
			let hover = self.hover == Some(part);
			match part {
				Part::Back => self.pieces.back(at, hover),
				Part::Switch => self.pieces.switch(at, page.on),
				Part::Disconnect => self.pieces.card_button(at, "Disconnect", hover),
				Part::Forget => self.pieces.card_button(at, "Forget", hover),
				Part::Name | Part::Password => self.field(at, part),
				Part::Eye => {
					// It is inside of the field.
					let inside = grown(at, -5.0);
					if hover || page.visible {
						canvas.fill_rounded(inside, 5.0, theme.active);
					}
					if hover && theme.plain_icons {
						canvas.outline_rounded(inside, 5.0, 1.0, theme.text);
					}
					self.pieces
						.icon(icon!("show"), (at.x + 11.0, at.y + 11.0), 18.0, theme.text);
				}
				Part::Auto => self.tick(at),
				Part::Cancel => self.pieces.button(at, cancel, false, false, hover),
				Part::Go => {
					let waits = page.joining.is_some();
					self.pieces.button(at, go, true, waits, hover);
				}
				Part::Card | Part::Network(_) | Part::Hidden => (),
			}
			// Fields show it themselves.
			if self.focus == Some(part) && !matches!(part, Part::Name | Part::Password) {
				let (by, corner) = match part {
					Part::Network(_) | Part::Hidden => (-2.0, 9.0),
					Part::Card => (-3.0, 10.0),
					Part::Eye => (-5.0, 5.0),
					_ => (3.0, 12.0),
				};
				let color = match part {
					Part::Card | Part::Disconnect | Part::Forget => theme.on_action,
					_ => theme.focus,
				};
				canvas.outline_rounded(grown(at, by), corner, 2.0, color);
			}
		}
	}

	fn signal(&self, at: (f32, f32), size: f32, bars: u8, on: u32, off: u32) {
		if bars == 0 {
			// Nobody knows how strong it is.
			let icon = svg::line(icon!("network")).unwrap_or_default();
			self.canvas.line_icon(&icon, at, size, on, None);
			return;
		}
		for (n, path) in (1..).zip(signal()) {
			// Contrast themes have no color for the missing ones.
			if n > bars && self.theme.plain_icons {
				continue;
			}
			let color = if n <= bars { on } else { off };
			let part = Shape {
				path,
				offset: (0.0, 0.0),
				fill: Some(color),
				line: None,
			};
			self.canvas.line_icon(&[part], at, size, 0, Some(color));
		}
	}

	fn card(&self, at: Rect, network: &Network) {
		let (canvas, theme) = (self.canvas, self.theme);
		canvas.fill_rounded(at, 12.0, theme.action);
		let on = theme.on_action;
		let (yes, no) = match theme.plain_icons {
			true => (on, theme.action),
			false => (YELLOW, theme.focus),
		};
		let place = (at.x + 16.0, at.y + 16.0);
		if matches!(self.page.status().as_str(), s if s.contains("no internet") || s.contains("sign-in"))
		{
			let fill = (!theme.plain_icons).then_some(PINK);
			let warning = svg::line(icon!("warning")).unwrap_or_default();
			canvas.line_icon(&warning, place, 26.0, yes, fill);
			let arrow = line_shape("M6 3L11 8L6 13");
			canvas.line_icon(&[arrow], (at.x + at.w - 34.0, at.y + 21.0), 21.0, on, None);
		} else {
			self.signal(place, 28.0, network.bars, yes, no);
		}
		let row = |y, h| Rect {
			x: at.x + 56.0,
			y: at.y + y,
			w: at.w - 56.0 - 40.0,
			h,
		};
		canvas.text(
			&network.name,
			Font::NoteStrong,
			row(12.0, 20.0),
			Align::Start,
			on,
		);
		let status = self.page.status();
		canvas.text(&status, Font::Small, row(31.0, 17.0), Align::Start, on);
	}

	fn tick(&self, at: Rect) {
		let (canvas, theme) = (self.canvas, self.theme);
		let square = Rect { w: 20.0, ..at };
		if self.page.auto {
			canvas.fill_rounded(square, 6.0, theme.action);
			let check = line_shape("M3 8.5L6.5 12L13 4.5");
			let place = (at.x + 3.0, at.y + 3.0);
			canvas.line_icon(&[check], place, 21.0, theme.on_action, None);
		} else {
			canvas.outline_rounded(square, 6.0, 1.5, theme.outline);
		}
		let text = Rect {
			x: at.x + 30.0,
			w: at.w - 30.0,
			..at
		};
		let name = "Join by itself next time";
		canvas.text(name, Font::Note, text, Align::Start, theme.text);
	}

	fn field(&self, at: Rect, part: Part) {
		let (canvas, theme, page) = (self.canvas, self.theme, self.page);
		let focused = self.focus == Some(part);
		let eye = if part == Part::Password { at.h } else { 0.0 };
		let whole = Rect {
			w: at.w + eye,
			..at
		};
		canvas.fill_rounded(whole, 8.0, theme.card);
		let (width, color) = match (page.error.is_some(), focused) {
			(true, _) => (2.0, theme.danger),
			(false, true) => (2.0, theme.focus),
			_ => (1.0, theme.outline),
		};
		canvas.outline_rounded(whole, 8.0, width, color);

		let (field, secret) = field(page, part);
		let text = shown(field, secret);
		let area = Rect {
			x: at.x + INSET,
			w: at.w - 2.0 * INSET,
			..at
		};
		if text.is_empty() {
			let hint = match (part, page.step) {
				(Part::Name, _) => "Name",
				(_, Step::Hidden) => "Password, if it has one",
				_ => "Password",
			};
			canvas.text(hint, Font::Note, area, Align::Start, theme.text_muted);
		}
		let start = area.x - scrolled(canvas, &text, field, secret, area.w);
		let x = |byte: usize| {
			let before = &text[..shown_at(field, secret, byte)];
			start + canvas.width(before, Font::Note)
		};
		let whole = Rect {
			x: start,
			w: f32::from(u16::MAX),
			..at
		};
		let clip = Rect {
			x: area.x - 1.0,
			w: area.w + 3.0,
			..at
		};
		canvas.clipped(clip, || {
			canvas.text(&text, Font::Note, whole, Align::Start, theme.text);
			let selection = field.selection();
			if focused && !selection.is_empty() {
				let left = x(selection.start);
				let part = Rect {
					x: left,
					y: at.y + 9.0,
					w: x(selection.end) - left,
					h: at.h - 18.0,
				};
				canvas.fill(part, theme.action);
				canvas.clipped(part, || {
					canvas.text(&text, Font::Note, whole, Align::Start, theme.on_action);
				});
			}
			if focused {
				let cursor = Rect {
					x: x(field.cursor()),
					y: at.y + 11.0,
					w: 1.5,
					h: at.h - 22.0,
				};
				canvas.fill(cursor, theme.text);
			}
		});
	}

	fn line(&self, line: Line, at: Rect) {
		let (canvas, theme, page) = (self.canvas, self.theme, self.page);
		let row = |x: f32, y: f32, h: f32| Rect {
			x: at.x + x,
			y: at.y + y,
			w: at.w - x - 44.0,
			h,
		};
		let hover = match line {
			Line::Network(n) => self.hover == Some(Part::Network(n)),
			Line::Hidden => self.hover == Some(Part::Hidden),
			_ => false,
		};
		if hover {
			self.pieces.hovered(at);
		}
		match line {
			Line::Heading(text) => self.pieces.heading(text, at, Align::Start),
			Line::Says(text) => self.pieces.says(text, at),
			Line::Note(note) => {
				let (strong, rest, _) = note.words();
				let place = Rect {
					x: at.x + 8.0,
					y: at.y + 8.0,
					w: at.w - 16.0,
					h: at.h - 14.0,
				};
				self.pieces.note_box(place, true, strong, rest);
			}
			Line::Network(n) => {
				let Some(network) = page.state.networks.get(n) else {
					return;
				};
				let off = if hover { theme.outline } else { theme.line };
				let place = (at.x + 12.0, at.y + 12.0);
				self.signal(place, 24.0, network.bars, theme.text, off);
				let detail = page.detail(network);
				let name = match detail {
					"" => row(48.0, 0.0, at.h),
					_ => row(48.0, 8.0, 20.0),
				};
				canvas.text(&network.name, Font::Note, name, Align::Start, theme.text);
				let below = row(48.0, 27.0, 17.0);
				canvas.text(detail, Font::Small, below, Align::Start, theme.text_muted);
				if matches!(network.lock, Lock::Password(_) | Lock::Account) {
					let place = (at.x + at.w - 28.0, at.y + 18.0);
					self.pieces
						.icon(icon!("lock"), place, 16.0, theme.text_muted);
				}
			}
			Line::Hidden => {
				self.pieces
					.icon(icon!("add"), (at.x + 12.0, at.y + 15.0), 22.0, theme.text);
				let at = row(48.0, 0.0, at.h);
				canvas.text("Hidden network", Font::Note, at, Align::Start, theme.text);
			}
		}
	}
}

/// The words of a page that can't be pressed, for screen readers.
pub fn words(page: &Page, view: &View) -> Vec<String> {
	let joined = |(strong, rest, _): (&str, [&str; 2], bool)| {
		[strong, rest[0], rest[1]].join(" ").trim_end().to_string()
	};
	let note = view.note.map(|_| joined(page.note()));
	let lines = view.lines.iter().filter_map(|(line, _)| match line {
		Line::Heading(text) | Line::Says(text) => Some((*text).into()),
		Line::Note(note) => Some(joined(note.words())),
		_ => None,
	});
	let error = page.error.map(String::from);
	note.into_iter().chain(lines).chain(error).collect()
}
