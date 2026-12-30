//! What setup looks like. All sizes are pixels at 100% scaling.

use memphis_core::{
	quick::Area,
	setup::{City, LEFT, Lights, NoPoint, Options, Page, RIGHT, SIZE, Target, buttons, places},
	svg::{self, Shape},
	theme::{INK, PINK, Theme, YELLOW},
};
use memphis_ui::{Align, Canvas, Font, Rect, Size};

pub const WINDOW: Size = Size {
	w: SIZE.0,
	h: SIZE.1,
};
/// Of the license and the details.
pub const LICENSE_LINES: usize = 11;
const DETAIL_LINES: usize = 8;
const PICTURE: Rect = Rect {
	x: 0.0,
	y: 36.0,
	w: 264.0,
	h: 444.0,
};
const MINT: u32 = 0x5fe0c8;
const BLUE: u32 = 0x3b34e0;
const NIGHT: u32 = 0x1b1838;
const DUSK: u32 = 0x2a2650;

pub struct View<'a> {
	pub theme: Theme,
	pub page: Page,
	/// Of the uninstaller.
	pub removing: bool,
	pub options: &'a Options,
	pub version: &'a str,
	pub folder: &'a str,
	/// Why the folder can't be used, or why something failed.
	pub problem: &'a str,
	pub license: &'a [String],
	/// The first line of the license on screen.
	pub scroll: usize,
	/// 0 to 1.
	pub progress: f32,
	pub doing: &'a str,
	pub details: Option<&'a [String]>,
	/// The checkbox on the last page.
	pub now: bool,
	pub keep_settings: bool,
	pub hover: Option<Target>,
	/// Has the keyboard.
	pub focus: Option<Target>,
}

/// Title and text of a page.
pub fn texts(
	page: Page,
	options: &Options,
	keep_settings: bool,
) -> (&'static str, &'static [&'static str]) {
	match page {
		Page::Welcome => (
			"Let’s set up memphis",
			&[
				"A tiny shell for Windows 11. Next, you choose where it goes",
				"and how much it takes over.",
				"",
				"Nothing on your PC changes until you press Install.",
			],
		),
		Page::License => (
			"It’s free software",
			&[
				"Use it, share it, change it. If you pass on a changed version,",
				"or run one for others over a network, share its source too.",
			],
		),
		Page::Options => ("Make yourself at home", &[]),
		Page::StillOpen => (
			"memphis is still open",
			&[
				"Setup can’t replace files while they’re in use. Close",
				"memphis, then try again.",
			],
		),
		Page::NoPoint(NoPoint::TurnedOff) => (
			"No restore point yet",
			&[
				"Restore points are turned off on this PC. Turning them on",
				"takes some disk space, and Windows asks for permission.",
				"",
				"Nothing has changed so far.",
			],
		),
		Page::NoPoint(NoPoint::Refused) => (
			"No restore point yet",
			&[
				"Windows needs your permission to make one. Without it, you",
				"can still uninstall memphis at any time.",
				"",
				"Nothing has changed so far.",
			],
		),
		Page::NoPoint(NoPoint::Failed) => (
			"No restore point yet",
			&[
				"Windows couldn’t make one. Without it, you can still",
				"uninstall memphis at any time.",
				"",
				"Nothing has changed so far.",
			],
		),
		Page::Working => ("Building", &[]),
		Page::Failed => ("That didn’t work", &[]),
		Page::Done if options.as_shell => (
			"memphis is in",
			&[
				"Sign out and back in to switch to it. To go back, uninstall",
				"memphis and Windows returns to its own desktop.",
			],
		),
		Page::Done => (
			"memphis is in",
			&[
				"It runs next to Windows for now. You can make it your shell",
				"later: open the launcher and type :use.",
			],
		),
		Page::Confirm => (
			"Remove memphis?",
			&[
				"If it’s your shell, the Windows desktop is put back first. Then",
				"the memphis folder is deleted.",
			],
		),
		Page::Removing => ("Taking it down", &[]),
		Page::Gone if keep_settings => (
			"memphis is gone",
			&[
				"Windows has its desktop back. Thanks for trying it.",
				"",
				"Your settings are still here, in case you return.",
			],
		),
		Page::Gone => (
			"memphis is gone",
			&["Windows has its desktop back. Thanks for trying it."],
		),
	}
}

/// Name and small text next to a checkbox or choice.
pub fn label(target: Target, options: &Options) -> (&'static str, &'static str) {
	match target {
		Target::Minimize => ("Minimize", ""),
		Target::Close => ("Close", ""),
		Target::NextToWindows => (
			"Run it next to Windows",
			"Your current taskbar stays. Best for trying it out.",
		),
		Target::AsShell => (
			"Use it as my shell",
			"Starts instead of the Windows desktop when you sign in.",
		),
		Target::Folder => ("Browse", ""),
		Target::StartMenu => ("Add to the start menu", ""),
		Target::SignIn => ("Start when I sign in", ""),
		Target::RestorePoint => ("Make a restore point first", ""),
		Target::Details => ("Details", ""),
		Target::Now if options.as_shell => ("Sign me out now", "Save your work first"),
		Target::Now => ("Open memphis now", ""),
		Target::KeepSettings => ("Keep my settings", "Handy if you’re coming back"),
		Target::Cancel | Target::Other | Target::Main => ("", ""),
	}
}

pub fn is_checked(target: Target, options: &Options, now: bool, keep: bool) -> Option<bool> {
	Some(match target {
		Target::NextToWindows => !options.as_shell,
		Target::AsShell => options.as_shell,
		Target::StartMenu => options.start_menu,
		Target::SignIn => options.sign_in,
		Target::RestorePoint => options.restore_point,
		Target::Now => now,
		Target::KeepSettings => keep,
		_ => return None,
	})
}

impl View<'_> {
	pub fn places(&self, canvas: &Canvas) -> Vec<(Target, Area)> {
		places(self.page, self.options, |text| {
			canvas.width(text, Font::NoteStrong)
		})
	}

	pub fn draw(&self, canvas: &Canvas) {
		let theme = &self.theme;
		let all = Rect {
			x: 0.0,
			y: 0.0,
			w: WINDOW.w,
			h: WINDOW.h,
		};
		canvas.fill(all, theme.window);
		self.draw_title_bar(canvas);
		canvas.clipped(PICTURE, || {
			draw_city(canvas, theme, &self.page.city(self.progress));
		});

		let (title, text) = texts(self.page, self.options, self.keep_settings);
		let line = |y, h| Rect {
			x: LEFT,
			y,
			w: RIGHT - LEFT,
			h,
		};
		canvas.text(
			title,
			Font::Heading,
			line(62.0, 40.0),
			Align::Start,
			theme.text,
		);
		for (row, text) in text.iter().enumerate() {
			let at = line(116.0 + row as f32 * 20.0, 20.0);
			canvas.text(text, Font::Note, at, Align::Start, theme.text_muted);
		}
		match self.page {
			Page::Welcome => {
				self.draw_card(canvas, line(346.0, 62.0));
				self.draw_icon(
					canvas,
					include_str!("../../../assets/icons/line/updates.svg"),
					(309.0, 365.0),
				);
				let at = |y, h| Rect {
					x: 345.0,
					..line(y, h)
				};
				let version = format!("Version {}", self.version);
				canvas.text(
					&version,
					Font::Note,
					at(359.0, 20.0),
					Align::Start,
					theme.text,
				);
				canvas.text(
					"Updates itself after this",
					Font::Small,
					at(378.0, 17.0),
					Align::Start,
					theme.text_muted,
				);
			}
			Page::License => self.draw_license(canvas),
			Page::Options => self.draw_folder(canvas),
			Page::StillOpen => {
				self.draw_card(canvas, line(172.0, 48.0));
				self.draw_icon(
					canvas,
					include_str!("../../../assets/icons/line/apps.svg"),
					(309.0, 184.0),
				);
				let name = Rect {
					x: 345.0,
					..line(172.0, 48.0)
				};
				canvas.text("memphis.exe", Font::Code, name, Align::Start, theme.text);
			}
			Page::Working | Page::Removing => self.draw_progress(canvas),
			Page::Failed => {
				let lines = memphis_core::setup::wrap(self.problem, 58);
				for (row, text) in lines.iter().take(12).enumerate() {
					let at = line(116.0 + row as f32 * 20.0, 20.0);
					canvas.text(text, Font::Note, at, Align::Start, theme.text_muted);
				}
			}
			_ => (),
		}
		for (target, area) in self.places(canvas) {
			self.draw_control(canvas, target, rect(area));
		}
		canvas.outline_rounded(all, 0.0, 1.0, theme.line);
	}

	fn draw_title_bar(&self, canvas: &Canvas) {
		let theme = &self.theme;
		let line = Rect {
			x: 0.0,
			y: 35.0,
			w: WINDOW.w,
			h: 1.0,
		};
		canvas.fill(line, theme.line);
		let logo = Rect {
			x: 12.0,
			y: 9.5,
			w: 16.0,
			h: 16.0,
		};
		canvas.fill_rounded(logo, 3.5, BLUE);
		for (path, color) in [
			(
				"M7 13V6.5A3.5 3.5 0 0 1 14 6.5V13H12V6.5A1.5 1.5 0 0 0 9 6.5V13Z",
				YELLOW,
			),
			("M12 9H14V13H12Z", 0xffffff),
			(
				"M2 13V6.5A3.5 3.5 0 0 1 9 6.5V13H7V6.5A1.5 1.5 0 0 0 4 6.5V13Z",
				PINK,
			),
		] {
			paint(canvas, path, (logo.x, logo.y), color);
		}
		let name = if self.removing {
			"Uninstall memphis"
		} else {
			"memphis setup"
		};
		let text = Rect {
			x: 38.0,
			y: 7.0,
			w: 300.0,
			h: 20.0,
		};
		canvas.text(name, Font::Small, text, Align::Start, theme.text);
	}

	fn draw_control(&self, canvas: &Canvas, target: Target, at: Rect) {
		let theme = &self.theme;
		let hover = self.hover == Some(target);
		let (name, note) = label(target, self.options);
		let checked = is_checked(target, self.options, self.now, self.keep_settings);
		let (left, other, main) = buttons(self.page);
		match target {
			Target::Minimize | Target::Close => {
				let red = target == Target::Close && hover;
				if hover {
					canvas.fill(at, if red { theme.danger } else { theme.active });
				}
				let path = match target {
					Target::Close => "M1.5 1.5L10.5 10.5M10.5 1.5L1.5 10.5",
					_ => "M1 6H11",
				};
				let color = if red { theme.on_danger } else { theme.text };
				let place = (at.x + 17.5, 12.0);
				canvas.line_icon(&[stroke(path)], place, 15.0, color, None);
			}
			Target::NextToWindows | Target::AsShell => {
				let on = checked == Some(true);
				let edge = if on { theme.action } else { theme.outline };
				canvas.fill_rounded(at, 12.0, if hover { theme.active } else { theme.card });
				canvas.outline_rounded(at, 12.0, if on { 2.0 } else { 1.0 }, edge);
				let circle = |r: f32| Rect {
					x: at.x + 26.0 - r,
					y: at.y + 22.0 - r,
					w: 2.0 * r,
					h: 2.0 * r,
				};
				canvas.outline_rounded(circle(9.5), 9.5, 1.5, edge);
				if on {
					canvas.fill_rounded(circle(5.5), 5.5, theme.action);
				}
				let line = |y, h| Rect {
					x: at.x + 48.0,
					y: at.y + y,
					w: at.w - 60.0,
					h,
				};
				canvas.text(
					name,
					Font::NoteStrong,
					line(12.0, 20.0),
					Align::Start,
					theme.text,
				);
				canvas.text(
					note,
					Font::Small,
					line(31.0, 17.0),
					Align::Start,
					theme.text_muted,
				);
			}
			Target::Folder => self.draw_button(canvas, at, name, hover),
			Target::Details => {
				let text = match self.details {
					Some(_) => "Hide details",
					None => "Show details",
				};
				canvas.text(text, Font::NoteStrong, at, Align::Start, theme.mark);
				if hover {
					let line = Rect {
						y: at.y + at.h - 3.0,
						w: canvas.width(text, Font::NoteStrong),
						h: 1.0,
						..at
					};
					canvas.fill(line, theme.mark);
				}
			}
			Target::Cancel => {
				let color = if hover { theme.text } else { theme.text_muted };
				canvas.text(
					left.unwrap_or(""),
					Font::NoteStrong,
					at,
					Align::Center,
					color,
				);
			}
			Target::Other => self.draw_button(canvas, at, other.unwrap_or(""), hover),
			Target::Main => {
				let (back, text) = match self.page {
					Page::Confirm => (theme.danger, theme.on_danger),
					_ => (theme.action, theme.on_action),
				};
				canvas.fill_rounded(at, 8.0, back);
				if hover {
					canvas.outline_rounded(grown(at, -3.0), 6.0, 1.0, text);
				}
				canvas.text(
					main.unwrap_or(""),
					Font::NoteStrong,
					at,
					Align::Center,
					text,
				);
			}
			_ => {
				let square = Rect {
					w: 20.0,
					h: 20.0,
					..at
				};
				if checked == Some(true) {
					canvas.fill_rounded(square, 3.5, theme.action);
					let check = stroke("M4.5 10.5l3.5 3.5l6.5-7.5");
					canvas.line_icon(&[check], (at.x, at.y), 24.0, theme.on_action, None);
				} else {
					canvas.fill_rounded(square, 3.5, theme.card);
					canvas.outline_rounded(square, 3.5, 1.0, theme.outline);
				}
				if hover {
					canvas.outline_rounded(grown(square, 2.0), 5.0, 1.0, theme.action);
				}
				let line = |y, h| Rect {
					x: at.x + 32.0,
					y: at.y + y,
					w: at.w - 32.0,
					h,
				};
				canvas.text(name, Font::Note, line(0.0, 20.0), Align::Start, theme.text);
				canvas.text(
					note,
					Font::Small,
					line(19.0, 17.0),
					Align::Start,
					theme.text_muted,
				);
			}
		}
		if self.focus == Some(target) {
			canvas.outline_rounded(grown(at, 3.0), 10.0, 2.0, theme.focus);
		}
	}

	fn draw_button(&self, canvas: &Canvas, at: Rect, text: &str, hover: bool) {
		let theme = &self.theme;
		canvas.fill_rounded(at, 8.0, if hover { theme.active } else { theme.window });
		canvas.outline_rounded(at, 8.0, if hover { 2.0 } else { 1.0 }, theme.outline);
		canvas.text(text, Font::NoteStrong, at, Align::Center, theme.text);
	}

	fn draw_card(&self, canvas: &Canvas, at: Rect) {
		canvas.fill_rounded(at, 12.0, self.theme.card);
		canvas.outline_rounded(at, 12.0, 1.0, self.theme.line);
	}

	fn draw_icon(&self, canvas: &Canvas, icon: &str, at: (f32, f32)) {
		let theme = &self.theme;
		let fill = (!theme.plain_icons).then_some(theme.accent);
		let icon = svg::line(icon).unwrap_or_default();
		canvas.line_icon(&icon, at, 24.0, theme.text, fill);
	}

	fn draw_license(&self, canvas: &Canvas) {
		let theme = &self.theme;
		let frame = Rect {
			x: LEFT,
			y: 172.0,
			w: RIGHT - LEFT,
			h: 204.0,
		};
		canvas.fill_rounded(frame, 8.0, theme.card);
		canvas.outline_rounded(frame, 8.0, 1.0, theme.outline);
		let lines = self.license.iter().skip(self.scroll).take(LICENSE_LINES);
		for (row, text) in lines.enumerate() {
			let at = Rect {
				x: LEFT + 16.0,
				y: frame.y + 12.0 + row as f32 * 16.5,
				w: frame.w - 40.0,
				h: 16.0,
			};
			canvas.text(text, Font::Code, at, Align::Start, theme.text);
		}
		let track = frame.h - 16.0;
		let all = self.license.len().max(1) as f32;
		let tall = (track * LICENSE_LINES as f32 / all).clamp(20.0, track);
		let most = self.license.len().saturating_sub(LICENSE_LINES).max(1) as f32;
		let bar = Rect {
			x: RIGHT - 12.0,
			y: frame.y + 8.0 + (track - tall) * self.scroll as f32 / most,
			w: 4.0,
			h: tall,
		};
		canvas.fill_rounded(bar, 2.0, theme.outline);
		let below = Rect {
			y: 380.0,
			h: 20.0,
			..frame
		};
		let text = "You don’t need to accept this to use memphis.";
		canvas.text(text, Font::Small, below, Align::Start, theme.text_muted);
	}

	fn draw_folder(&self, canvas: &Canvas) {
		let theme = &self.theme;
		let name = Rect {
			x: LEFT,
			y: 260.0,
			w: RIGHT - LEFT,
			h: 20.0,
		};
		canvas.text(
			"Install to",
			Font::NoteStrong,
			name,
			Align::Start,
			theme.text,
		);
		if !self.problem.is_empty() {
			let left = name.x + canvas.width("Install to", Font::NoteStrong) + 12.0;
			let rest = Rect {
				x: left,
				w: RIGHT - left,
				..name
			};
			canvas.text(self.problem, Font::Small, rest, Align::Start, theme.danger);
		}
		let field = Rect {
			x: LEFT,
			y: 286.0,
			w: 304.0,
			h: 36.0,
		};
		let edge = match self.problem {
			"" => theme.outline,
			_ => theme.danger,
		};
		canvas.fill_rounded(field, 8.0, theme.card);
		canvas.outline_rounded(field, 8.0, 1.0, edge);
		let room = field.w - 24.0;
		let mut folder = self.folder.to_string();
		let mut rest = self.folder;
		while canvas.width(&folder, Font::Code) > room && !rest.is_empty() {
			rest = &rest[rest.chars().next().map_or(0, char::len_utf8)..];
			folder = format!("…{rest}");
		}
		let text = Rect {
			x: field.x + 12.0,
			w: room,
			..field
		};
		canvas.text(&folder, Font::Code, text, Align::Start, theme.text);
	}

	fn draw_progress(&self, canvas: &Canvas) {
		let theme = &self.theme;
		let line = |y, h| Rect {
			x: LEFT,
			y,
			w: RIGHT - LEFT,
			h,
		};
		let progress = self.progress.clamp(0.0, 1.0);
		let percent = format!("{}%", (progress * 100.0).round());
		canvas.text(
			self.doing,
			Font::Note,
			line(116.0, 20.0),
			Align::Start,
			theme.text,
		);
		canvas.text(
			&percent,
			Font::NoteStrong,
			line(116.0, 20.0),
			Align::End,
			theme.text,
		);
		let track = line(152.0, 20.0);
		canvas.outline_rounded(track, 10.0, 2.0, theme.text);
		if progress > 0.0 {
			let inner = grown(track, -5.0);
			let filled = Rect {
				w: (inner.w * progress).max(10.0),
				..inner
			};
			canvas.fill_rounded(filled, 5.0, theme.action);
		}
		if self.page == Page::Removing {
			for (row, text) in [
				"The Windows desktop goes back first, so you can’t get",
				"stuck without one.",
			]
			.iter()
			.enumerate()
			{
				let at = line(184.0 + row as f32 * 20.0, 20.0);
				canvas.text(text, Font::Note, at, Align::Start, theme.text_muted);
			}
		}
		let foot = match self.page {
			Page::Removing => "Please leave this open",
			_ => "Moves on by itself",
		};
		canvas.text(
			foot,
			Font::Small,
			line(432.0, 20.0),
			Align::End,
			theme.text_muted,
		);
		if self.page == Page::Working
			&& let Some(details) = self.details
		{
			let frame = line(236.0, 172.0);
			canvas.fill_rounded(frame, 8.0, theme.card);
			canvas.outline_rounded(frame, 8.0, 1.0, theme.line);
			let first = details.len().saturating_sub(DETAIL_LINES);
			for (row, text) in details[first..].iter().enumerate() {
				let at = Rect {
					x: LEFT + 17.0,
					y: frame.y + 8.0 + row as f32 * 19.5,
					w: frame.w - 34.0,
					h: 20.0,
				};
				canvas.text(text, Font::Code, at, Align::Start, theme.text_muted);
			}
		}
	}
}

fn draw_city(canvas: &Canvas, theme: &Theme, city: &City) {
	if theme.plain_icons {
		canvas.fill(PICTURE, theme.card);
		return;
	}
	let night = theme.window == memphis_core::theme::DARK.window;
	struct Colors {
		sky: u32,
		shade: u32,
		sun: u32,
		wave: u32,
		round: u32,
		stripes: u32,
		block: u32,
		windows: u32,
		arch: u32,
		door: u32,
	}
	let colors = match (city.lights, night) {
		(Lights::Off, _) => Colors {
			sky: INK,
			shade: NIGHT,
			sun: DUSK,
			wave: BLUE,
			round: INK,
			stripes: INK,
			block: DUSK,
			windows: NIGHT,
			arch: DUSK,
			door: NIGHT,
		},
		(Lights::On, true) => Colors {
			sky: INK,
			shade: BLUE,
			sun: 0xff9dbe,
			wave: BLUE,
			round: YELLOW,
			stripes: INK,
			block: DUSK,
			windows: YELLOW,
			arch: PINK,
			door: 0x5a52ff,
		},
		(Lights::On, false) => Colors {
			sky: MINT,
			shade: INK,
			sun: YELLOW,
			wave: 0xffffff,
			round: YELLOW,
			stripes: 0xffffff,
			block: PINK,
			windows: INK,
			arch: YELLOW,
			door: BLUE,
		},
	};
	canvas.fill(PICTURE, colors.sky);
	let circle = |x: f32, y: f32, r: f32, color| {
		let at = Rect {
			x: x - r,
			y: PICTURE.y + y - r,
			w: 2.0 * r,
			h: 2.0 * r,
		};
		canvas.fill_rounded(at, r, color);
	};
	let bar = |x: f32, y: f32, w: f32, h: f32, color| {
		let at = Rect {
			x,
			y: PICTURE.y + y,
			w,
			h,
		};
		canvas.fill(at, color);
	};
	circle(200.0, 84.0 + city.sun, 38.0, colors.shade);
	circle(194.0, 78.0 + city.sun, 38.0, colors.sun);
	// Lines are 2 wide at the size of an icon.
	let wave = stroke("M8 17.714l4-4l4 4l4-4l4 4");
	canvas.line_icon(&[wave], (0.0, PICTURE.y), 24.0 * 3.5, colors.wave, None);

	let at = |down: f32| (0.0, PICTURE.y + down);
	paint(
		canvas,
		"M92 490V184L142 134L192 184V490Z",
		at(city.tower),
		BLUE,
	);
	circle(142.0, 190.0 + city.tower, 16.0, colors.round);
	for row in 0..7 {
		let y = 228.0 + row as f32 * 34.0 + city.tower;
		bar(108.0, y, 68.0, 16.0, colors.stripes);
	}
	bar(0.0, 250.0 + city.block, 92.0, 240.0, colors.block);
	for x in [14.0, 50.0] {
		for y in [310.0, 366.0, 422.0] {
			let path = format!("M{x} {y}v-25a13 13 0 0 1 26 0v25Z");
			paint(canvas, &path, at(city.block), colors.windows);
		}
	}
	let arch = "M178 490V318a47 47 0 0 1 94 0V490H242V318a17 17 0 0 0 -34 0V490Z";
	paint(canvas, arch, at(city.arch), colors.arch);
	bar(208.0, 380.0 + city.arch, 34.0, 110.0, colors.door);

	bar(0.0, 420.0, 264.0, 24.0, INK);
	for n in 0..6 {
		bar(8.0 + 44.0 * n as f32, 430.0, 24.0, 4.0, YELLOW);
	}
}

/// A filled path in the coordinates of the page.
fn paint(canvas: &Canvas, path: &str, at: (f32, f32), color: u32) {
	let shape = Shape {
		path: svg::path(path).expect("a valid path"),
		offset: (0.0, 0.0),
		fill: Some(color),
		line: None,
	};
	canvas.line_icon(&[shape], at, 24.0, 0, Some(color));
}

fn stroke(path: &str) -> Shape {
	Shape {
		path: svg::path(path).expect("a valid path"),
		offset: (0.0, 0.0),
		fill: None,
		line: Some(0),
	}
}

fn rect(area: Area) -> Rect {
	Rect {
		x: area.x,
		y: area.y,
		w: area.w,
		h: area.h,
	}
}

fn grown(at: Rect, by: f32) -> Rect {
	Rect {
		x: at.x - by,
		y: at.y - by,
		w: at.w + 2.0 * by,
		h: at.h + 2.0 * by,
	}
}
