//! memphis-settings.exe: settings, starting with Shell > Popups.
#![cfg(windows)]
#![windows_subsystem = "windows"]

use std::{cell::RefCell, process::ExitCode};

use memphis_ui::{
	Align, Canvas, Font, Panel, Rect, Size, access,
	access::{Content, Control, Kind, Place},
	theme,
};
use memphis_win::claim_single_instance;
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Gdi::*,
		System::Com::*,
		UI::{
			Accessibility::UiaRootObjectId, Controls::WM_MOUSELEAVE, HiDpi::*,
			Input::KeyboardAndMouse::*, WindowsAndMessaging::*,
		},
	},
	core::Result,
};

const WIDTH: f32 = 1240.0;
const HEIGHT: f32 = 920.0;
const LOOKS: [&str; 6] = ["Arches", "Skyline", "Pillar", "Slim", "Number", "Quiet"];
const EVENTS: [&str; 11] = [
	"Volume",
	"Brightness",
	"Microphone",
	"Music keys",
	"Caps Lock",
	"Keyboard language",
	"Workspace",
	"Devices",
	"Battery",
	"Camera",
	"Do not disturb",
];
const COLORS: [u32; 5] = [0xffd02e, 0xff6f9f, 0x5fe0c8, 0xffffff, 0x5a52ff];
const INK: u32 = 0x14103d;
const BLUE: u32 = 0x3b34e0;
const PINK: u32 = 0xff6f9f;
const MINT: u32 = 0x5fe0c8;
const YELLOW: u32 = 0xffd02e;
const NIGHT: u32 = 0x1b1838;
const DUSK: u32 = 0x2a2650;
const WHITE: u32 = 0xffffff;
const NIGHT_MUTED: u32 = 0xb9b5dc;
thread_local! {
	static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
	Shell,
	Close,
	Look(usize),
	Size(usize),
	Color(usize),
	Duration,
	Overlay(usize),
	Event(usize),
	Preview,
}

struct App {
	panel: Panel,
	scale: f32,
	selected_look: usize,
	selected_size: usize,
	selected_color: usize,
	duration: u8,
	overlay: usize,
	events: [bool; 11],
	hover: Option<Target>,
	focus: Option<Target>,
}

fn main() -> ExitCode {
	if !claim_single_instance("Local\\memphis-settings") {
		return ExitCode::SUCCESS;
	}
	match run() {
		Ok(()) => ExitCode::SUCCESS,
		Err(_) => ExitCode::FAILURE,
	}
}

fn run() -> Result<()> {
	// SAFETY: plain Win32 calls on this thread.
	unsafe {
		SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
		CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
		let panel = Panel::new("memphis-settings", "memphis settings", Some(on_message))?;
		let window = panel.window();
		let style = WS_EX_LAYERED | WS_EX_APPWINDOW;
		SetWindowLongPtrW(window, GWL_EXSTYLE, style.0 as isize);
		let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX;
		SetWindowLongPtrW(window, GWL_STYLE, style.0 as isize);
		let _ = SetWindowPos(
			window,
			Some(HWND_NOTOPMOST),
			0,
			0,
			0,
			0,
			SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
		);
		APP.with_borrow_mut(|app| *app = Some(App::new(panel)));
		with_app(App::open).ok_or_else(windows::core::Error::empty)??;
		let _ = SetForegroundWindow(window);
		let mut message = MSG::default();
		while GetMessageW(&mut message, None, 0, 0).as_bool() {
			let _ = TranslateMessage(&message);
			DispatchMessageW(&message);
		}
		access::hidden(window);
		if let Some(app) = APP.with_borrow_mut(Option::take) {
			drop(app);
			let _ = DestroyWindow(window);
		}
		CoUninitialize();
		Ok(())
	}
}

fn with_app<T>(act: impl FnOnce(&mut App) -> T) -> Option<T> {
	APP.with_borrow_mut(|app| app.as_mut().map(act))
}

impl App {
	fn new(panel: Panel) -> Self {
		Self {
			panel,
			scale: 1.0,
			selected_look: 0,
			selected_size: 1,
			selected_color: 0,
			duration: 22,
			overlay: 1,
			events: [
				true, true, true, true, true, true, true, true, true, false, false,
			],
			hover: None,
			focus: Some(Target::Look(0)),
		}
	}

	fn open(&mut self) -> Result<()> {
		let mut mouse = POINT::default();
		let mut info = MONITORINFO {
			cbSize: size_of::<MONITORINFO>() as u32,
			..Default::default()
		};
		let (mut dpi, mut same) = (96, 96);
		// SAFETY: plain Win32 calls with pointers to locals.
		unsafe {
			let _ = GetCursorPos(&mut mouse);
			let monitor = MonitorFromPoint(mouse, MONITOR_DEFAULTTOPRIMARY);
			GetMonitorInfoW(monitor, &mut info).ok()?;
			GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same)?;
		}
		let room = info.rcWork;
		let wide = (room.right - room.left) as f32 / WIDTH;
		let high = (room.bottom - room.top) as f32 / HEIGHT;
		self.scale = (dpi as f32 / 96.0 * memphis_ui::text_scale())
			.min(wide)
			.min(high);
		let x = (room.left + room.right - (WIDTH * self.scale) as i32) / 2;
		let y = (room.top + room.bottom - (HEIGHT * self.scale) as i32) / 2;
		self.draw_at((x, y))
	}

	fn draw_at(&mut self, at: (i32, i32)) -> Result<()> {
		let view = View {
			theme: theme(),
			selected_look: self.selected_look,
			selected_size: self.selected_size,
			selected_color: self.selected_color,
			duration: self.duration,
			overlay: self.overlay,
			events: &self.events,
			hover: self.hover,
			focus: self.focus,
		};
		self.panel.show_at(
			at,
			Size {
				w: WIDTH,
				h: HEIGHT,
			},
			self.scale,
			|canvas| view.draw(canvas),
		)?;
		self.describe(at);
		Ok(())
	}

	fn redraw(&mut self) {
		let mut place = RECT::default();
		// SAFETY: reads the rectangle of our own window.
		unsafe {
			let _ = GetWindowRect(self.panel.window(), &mut place);
		}
		if let Err(error) = self.draw_at((place.left, place.top)) {
			show_error(&error.to_string());
		}
	}

	fn describe(&self, at: (i32, i32)) {
		let scale = f64::from(self.scale);
		let controls = regions().into_iter().map(|(target, rect)| {
			let (id, name, status, kind) = match target {
				Target::Shell => ("shell", "Shell", "selected", Kind::Button),
				Target::Close => ("close", "Close settings", "", Kind::Button),
				Target::Look(n) => (
					"look",
					LOOKS[n],
					if n == self.selected_look {
						"selected"
					} else {
						""
					},
					Kind::Button,
				),
				Target::Size(n) => (
					"size",
					["Small", "Medium", "Large"][n],
					if n == self.selected_size {
						"selected"
					} else {
						""
					},
					Kind::Button,
				),
				Target::Color(n) => (
					"colour",
					["Rainbow", "Accent", "Plain"][n],
					if n == self.selected_color {
						"selected"
					} else {
						""
					},
					Kind::Button,
				),
				Target::Duration => (
					"duration",
					"How long popups stay visible",
					"",
					Kind::Slider(self.duration),
				),
				Target::Overlay(n) => (
					"overlay",
					["Same", "Slim", "Hidden"][n],
					if n == self.overlay { "selected" } else { "" },
					Kind::Button,
				),
				Target::Event(n) => (
					"popup",
					EVENTS[n],
					if self.events[n] { "shown" } else { "hidden" },
					Kind::Switch(self.events[n]),
				),
				Target::Preview => ("preview", "Show me", "", Kind::Button),
			};
			Control {
				id: format!("{id}-{}", target_index(target)),
				name: name.into(),
				status: status.into(),
				kind,
				place: Place {
					left: f64::from(at.0) + f64::from(rect.x) * scale,
					top: f64::from(at.1) + f64::from(rect.y) * scale,
					width: f64::from(rect.w) * scale,
					height: f64::from(rect.h) * scale,
				},
			}
		});
		let controls: Vec<_> = controls.collect();
		access::show(
			self.panel.window(),
			Content {
				name: "Shell pop-up settings".into(),
				focus: self.focus.and_then(|target| {
					regions()
						.iter()
						.position(|(candidate, _)| *candidate == target)
				}),
				controls,
			},
		);
	}

	fn move_mouse(&mut self, x: i32, y: i32) {
		let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
		let hover = regions()
			.into_iter()
			.find(|(_, rect)| contains(*rect, x, y))
			.map(|(target, _)| target);
		if hover != self.hover {
			self.hover = hover;
			self.redraw();
		}
	}

	fn click(&mut self, x: i32, y: i32) -> bool {
		let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
		let Some((target, rect)) = regions()
			.into_iter()
			.find(|(_, rect)| contains(*rect, x, y))
		else {
			return false;
		};
		if target == Target::Close {
			return true;
		}
		self.focus = Some(target);
		match target {
			Target::Shell | Target::Preview | Target::Close => (),
			Target::Look(n) => self.selected_look = n,
			Target::Size(n) => self.selected_size = n,
			Target::Color(n) => self.selected_color = n,
			Target::Duration => {
				self.duration = (((x - rect.x) / rect.w) * 100.0).clamp(0.0, 100.0) as u8
			}
			Target::Overlay(n) => self.overlay = n,
			Target::Event(n) => self.events[n] = !self.events[n],
		}
		self.redraw();
		false
	}

	fn press_focused(&mut self) -> bool {
		let Some(target) = self.focus else {
			return false;
		};
		let Some((_, rect)) = regions().into_iter().find(|(t, _)| *t == target) else {
			return false;
		};
		self.click(
			((rect.x + rect.w / 2.0) * self.scale) as i32,
			((rect.y + rect.h / 2.0) * self.scale) as i32,
		)
	}

	fn step_duration(&mut self, by: i8) {
		self.duration = self.duration.saturating_add_signed(by).min(100);
		self.redraw();
	}

	fn focus_next(&mut self, backwards: bool) {
		let controls = regions();
		let current = self
			.focus
			.and_then(|target| controls.iter().position(|(t, _)| *t == target));
		let next = match (current, backwards) {
			(Some(0), true) | (None, true) => controls.len() - 1,
			(Some(n), true) => n - 1,
			(Some(n), false) => (n + 1) % controls.len(),
			(None, false) => 0,
		};
		self.focus = controls.get(next).map(|(target, _)| *target);
		self.redraw();
	}

	fn set_duration(&mut self, value: isize) {
		self.duration = value.clamp(0, 100) as u8;
		self.redraw();
	}
}

struct View<'a> {
	theme: memphis_core::theme::Theme,
	selected_look: usize,
	selected_size: usize,
	selected_color: usize,
	duration: u8,
	overlay: usize,
	events: &'a [bool; 11],
	hover: Option<Target>,
	focus: Option<Target>,
}

impl View<'_> {
	fn draw(&self, canvas: &Canvas) {
		let t = &self.theme;
		canvas.fill(rect(0.0, 0.0, WIDTH, HEIGHT), t.window);
		self.draw_header(canvas);
		self.draw_preview(canvas);
		self.draw_looks(canvas);
		self.draw_color(canvas);
		self.draw_duration(canvas);
		self.draw_overlay(canvas);
		self.draw_events(canvas);
		self.draw_bottom_nav(canvas);
		for (target, area) in regions() {
			if self.hover == Some(target) {
				canvas.outline_rounded(grown(area, -2.0), 9.0, 1.0, t.action);
			}
			if self.focus == Some(target) {
				canvas.outline_rounded(grown(area, 3.0), 11.0, 2.0, t.focus);
			}
		}
	}

	fn draw_header(&self, canvas: &Canvas) {
		let t = &self.theme;
		canvas.fill_rounded(rect(32.0, 28.0, 24.0, 24.0), 6.0, BLUE);
		canvas.fill(rect(38.0, 38.0, 6.0, 11.0), PINK);
		canvas.fill(rect(46.0, 34.0, 6.0, 15.0), YELLOW);
		canvas.text(
			"Shell",
			Font::Note,
			rect(68.0, 28.0, 58.0, 28.0),
			Align::Start,
			t.text_muted,
		);
		canvas.text(
			"Popups",
			Font::Title,
			rect(142.0, 22.0, 150.0, 40.0),
			Align::Start,
			t.text,
		);
		let close = rect(1178.0, 20.0, 36.0, 36.0);
		if self.hover == Some(Target::Close) {
			canvas.fill_rounded(close, 9.0, t.active);
		}
		canvas.text("x", Font::Strong, close, Align::Center, t.text);
	}

	fn draw_preview(&self, canvas: &Canvas) {
		let t = &self.theme;
		card(canvas, rect(32.0, 84.0, 633.0, 407.0), t);
		canvas.text(
			"Preview",
			Font::NoteStrong,
			rect(53.0, 97.0, 180.0, 22.0),
			Align::Start,
			t.text,
		);
		canvas.fill_rounded(rect(237.0, 163.0, 224.0, 216.0), 28.0, YELLOW);
		canvas.fill_rounded(rect(241.5, 167.5, 215.0, 207.0), 20.0, NIGHT);
		canvas.fill_rounded(rect(269.0, 191.0, 168.0, 160.0), 16.0, DUSK);
		canvas.fill_rounded(rect(282.0, 208.0, 142.0, 34.0), 10.0, t.action);
		canvas.text(
			"64",
			Font::Large,
			rect(292.0, 250.0, 116.0, 55.0),
			Align::Center,
			t.on_action,
		);
		canvas.text(
			"Headphones",
			Font::Small,
			rect(292.0, 302.0, 116.0, 22.0),
			Align::Center,
			NIGHT_MUTED,
		);
		canvas.text(
			"Bottom middle",
			Font::NoteStrong,
			rect(53.0, 438.0, 210.0, 22.0),
			Align::Start,
			t.text,
		);
		canvas.text(
			"Click a dashed spot to move it",
			Font::Note,
			rect(53.0, 458.0, 280.0, 22.0),
			Align::Start,
			t.text_muted,
		);
		button(canvas, rect(561.0, 443.0, 88.0, 31.0), "Show me", true, t);
	}

	fn draw_looks(&self, canvas: &Canvas) {
		let t = &self.theme;
		card(canvas, rect(682.5, 84.5, 525.0, 407.0), t);
		canvas.text(
			"Look",
			Font::NoteStrong,
			rect(703.0, 103.0, 120.0, 24.0),
			Align::Start,
			t.text,
		);
		for (i, label) in LOOKS.iter().enumerate() {
			let column = i % 3;
			let row = i / 3;
			let x = 704.0 + column as f32 * 165.33;
			let y = 134.0 + row as f32 * 142.0;
			let selected = self.selected_look == i;
			let border = if selected { t.action } else { t.line };
			canvas.fill_rounded(rect(x, y, 151.33, 128.0), 13.0, t.card);
			canvas.outline_rounded(rect(x, y, 151.33, 128.0), 13.0, 2.0, border);
			let color = [MINT, PINK, YELLOW, t.action, t.window, t.card][i];
			canvas.fill_rounded(rect(x + 6.0, y + 6.0, 139.33, 88.0), 10.0, color);
			self.draw_look_preview(canvas, i, x, y, t);
			canvas.text(
				label,
				if selected {
					Font::NoteStrong
				} else {
					Font::Note
				},
				rect(x + 8.0, y + 96.0, 135.0, 25.0),
				Align::Center,
				t.text,
			);
		}
		canvas.text(
			"Size",
			Font::NoteStrong,
			rect(703.0, 428.0, 75.0, 24.0),
			Align::Start,
			t.text,
		);
		for (i, label) in ["Small", "Medium", "Large"].iter().enumerate() {
			let x = [775.0, 915.0, 1057.0][i];
			let width = [132.0, 132.0, 130.0][i];
			button(
				canvas,
				rect(x, 417.0, width, 44.0),
				label,
				self.selected_size == i,
				t,
			);
		}
	}

	fn draw_look_preview(
		&self,
		canvas: &Canvas,
		i: usize,
		x: f32,
		y: f32,
		t: &memphis_core::theme::Theme,
	) {
		let tint = match i {
			0 | 1 | 5 => INK,
			2 => NIGHT,
			3 => t.action,
			4 => t.text,
			_ => INK,
		};
		match i {
			0 => {
				canvas.fill_rounded(rect(x + 18.0, y + 17.0, 116.0, 70.0), 10.0, NIGHT);
				canvas.fill_rounded(rect(x + 31.0, y + 26.0, 80.0, 52.0), 10.0, tint);
				canvas.fill(rect(x + 54.0, y + 32.0, 3.0, 35.0), PINK);
				canvas.fill(rect(x + 64.0, y + 32.0, 3.0, 35.0), YELLOW);
			}
			1 => {
				canvas.fill_rounded(rect(x + 18.0, y + 17.0, 116.0, 70.0), 10.0, PINK);
				canvas.fill_rounded(rect(x + 31.0, y + 28.0, 86.0, 48.0), 9.0, tint);
				canvas.fill_rounded(rect(x + 38.0, y + 37.0, 68.0, 7.0), 4.0, YELLOW);
			}
			2 => {
				canvas.fill_rounded(rect(x + 59.0, y + 16.0, 22.0, 68.0), 11.0, tint);
				canvas.fill_rounded(rect(x + 63.0, y + 42.0, 14.0, 38.0), 7.0, PINK);
			}
			3 => {
				canvas.fill_rounded(rect(x + 18.0, y + 17.0, 116.0, 70.0), 10.0, t.action);
				canvas.fill_rounded(rect(x + 29.0, y + 39.0, 92.0, 22.0), 11.0, t.card);
				canvas.fill_rounded(rect(x + 41.0, y + 47.0, 56.0, 6.0), 3.0, YELLOW);
			}
			4 => {
				canvas.text(
					"64",
					Font::Large,
					rect(x + 27.0, y + 21.0, 90.0, 58.0),
					Align::Center,
					tint,
				);
			}
			_ => {
				canvas.fill_rounded(rect(x + 18.0, y + 17.0, 116.0, 70.0), 10.0, PINK);
				canvas.fill_rounded(rect(x + 48.0, y + 32.0, 56.0, 26.0), 8.0, INK);
				canvas.text(
					"64",
					Font::Small,
					rect(x + 51.0, y + 34.0, 50.0, 20.0),
					Align::Center,
					WHITE,
				);
			}
		}
	}

	fn draw_color(&self, canvas: &Canvas) {
		let t = &self.theme;
		card(canvas, rect(32.5, 508.5, 379.0, 147.0), t);
		canvas.text(
			"Colours",
			Font::NoteStrong,
			rect(53.0, 526.0, 150.0, 24.0),
			Align::Start,
			t.text,
		);
		for i in 0..3 {
			let x = [49.0, 176.0, 303.0][i];
			let selected = i == self.selected_color;
			canvas.fill_rounded(
				rect(x, 557.0, 92.0, 52.0),
				14.0,
				if selected { t.action } else { t.line },
			);
			canvas.fill_rounded(rect(x + 4.0, 561.0, 84.0, 44.0), 10.0, t.card);
			match i {
				0 => {
					for (n, color) in COLORS.iter().enumerate() {
						canvas.fill(rect(x + 4.0 + n as f32 * 16.8, 561.0, 16.8, 44.0), *color);
					}
				}
				1 => {
					canvas.fill(rect(x + 4.0, 561.0, 42.0, 44.0), t.accent);
					canvas.fill(rect(x + 46.0, 561.0, 42.0, 44.0), PINK);
				}
				_ => {
					canvas.fill(rect(x + 4.0, 561.0, 42.0, 44.0), t.card);
					canvas.fill(rect(x + 46.0, 561.0, 42.0, 44.0), t.text_muted);
				}
			}
			canvas.text(
				["Rainbow", "Accent", "Plain"][i],
				if selected {
					Font::NoteStrong
				} else {
					Font::Note
				},
				rect(x, 613.0, 92.0, 25.0),
				Align::Center,
				t.text,
			);
		}
	}

	fn draw_duration(&self, canvas: &Canvas) {
		let t = &self.theme;
		card(canvas, rect(430.5, 508.5, 379.0, 147.0), t);
		canvas.text(
			"Stays for",
			Font::NoteStrong,
			rect(451.0, 526.0, 150.0, 22.0),
			Align::Start,
			t.text,
		);
		canvas.text(
			"Then it fades out",
			Font::Note,
			rect(451.0, 546.0, 180.0, 20.0),
			Align::Start,
			t.text_muted,
		);
		canvas.text(
			&format!("{:.1} s", 0.5 + f32::from(self.duration) * 0.045),
			Font::Title,
			rect(714.0, 527.0, 80.0, 28.0),
			Align::End,
			t.text,
		);
		canvas.fill_rounded(rect(451.0, 594.0, 338.0, 6.0), 3.0, t.line);
		let filled = 338.0 * f32::from(self.duration) / 100.0;
		canvas.fill_rounded(rect(451.0, 594.0, filled, 6.0), 3.0, t.action);
		canvas.fill_rounded(rect(443.5 + filled, 589.5, 15.0, 15.0), 7.5, t.card);
		canvas.outline_rounded(rect(443.5 + filled, 589.5, 15.0, 15.0), 7.5, 3.0, t.action);
	}

	fn draw_overlay(&self, canvas: &Canvas) {
		let t = &self.theme;
		card(canvas, rect(828.5, 508.5, 379.0, 147.0), t);
		canvas.text(
			"In full-screen games and films",
			Font::NoteStrong,
			rect(849.0, 526.0, 338.0, 22.0),
			Align::Start,
			t.text,
		);
		canvas.text(
			"So it never covers the good bit",
			Font::Note,
			rect(849.0, 546.0, 338.0, 20.0),
			Align::Start,
			t.text_muted,
		);
		canvas.fill_rounded(rect(849.0, 581.0, 338.0, 44.0), 12.0, t.window);
		for (i, label) in ["Same", "Slim", "Hidden"].iter().enumerate() {
			let x = [849.0, 964.33, 1071.67][i];
			let width = [115.33, 107.34, 115.33][i];
			let selected = self.overlay == i;
			if selected {
				canvas.fill_rounded(rect(x, 585.0, width, 36.0), 8.0, t.action);
			}
			canvas.text(
				label,
				Font::NoteStrong,
				rect(x, 585.0, width, 36.0),
				Align::Center,
				if selected { t.on_action } else { t.text },
			);
		}
	}

	fn draw_events(&self, canvas: &Canvas) {
		let t = &self.theme;
		card(canvas, rect(32.5, 672.5, 1175.0, 121.0), t);
		canvas.text(
			"Show one for",
			Font::NoteStrong,
			rect(53.0, 706.0, 142.0, 22.0),
			Align::Start,
			t.text,
		);
		let count = self.events.iter().filter(|on| **on).count();
		canvas.text(
			&format!("{count} of 11 on"),
			Font::Note,
			rect(53.0, 726.0, 142.0, 22.0),
			Align::Start,
			t.text_muted,
		);
		for (i, label) in EVENTS.iter().enumerate() {
			let area = event_rect(i);
			let on = self.events[i];
			canvas.fill_rounded(area, 9.5, if on { t.action } else { t.card });
			canvas.outline_rounded(area, 9.5, 1.0, if on { t.action } else { t.outline });
			canvas.text(
				label,
				Font::NoteStrong,
				rect(area.x + 6.0, area.y, area.w - 12.0, area.h),
				Align::Center,
				if on { t.on_action } else { t.text },
			);
		}
	}

	fn draw_bottom_nav(&self, canvas: &Canvas) {
		canvas.fill_rounded(rect(363.34, 832.0, 513.3, 72.0), 24.0, INK);
		canvas.fill_rounded(rect(499.34, 840.0, 113.3, 56.0), 16.0, DUSK);
		for (x, color) in [
			(385.0, BLUE),
			(438.0, PINK),
			(546.0, YELLOW),
			(600.0, MINT),
			(654.0, BLUE),
			(708.0, MINT),
			(762.0, PINK),
		] {
			canvas.fill_rounded(rect(x, 848.0, 40.0, 40.0), 9.0, color);
		}
		canvas.fill_rounded(rect(517.34, 890.0, 20.0, 4.0), 2.0, YELLOW);
		canvas.text(
			"Shell",
			Font::NoteStrong,
			rect(796.0, 856.0, 65.0, 24.0),
			Align::Center,
			WHITE,
		);
	}
}

fn regions() -> Vec<(Target, Rect)> {
	let mut areas = vec![
		(Target::Shell, rect(363.34, 832.0, 513.3, 72.0)),
		(Target::Close, rect(1178.0, 20.0, 36.0, 36.0)),
		(Target::Preview, rect(561.0, 443.0, 88.0, 31.0)),
	];
	areas.extend((0..LOOKS.len()).map(|n| {
		let x = 704.0 + (n % 3) as f32 * 165.33;
		let y = 134.0 + (n / 3) as f32 * 142.0;
		(Target::Look(n), rect(x, y, 151.33, 128.0))
	}));
	areas.extend((0..3).map(|n| {
		(
			Target::Size(n),
			rect([775.0, 915.0, 1057.0][n], 417.0, 132.0, 44.0),
		)
	}));
	areas.extend((0..3).map(|n| {
		(
			Target::Color(n),
			rect([49.0, 176.0, 303.0][n], 557.0, 92.0, 52.0),
		)
	}));
	areas.push((Target::Duration, rect(451.0, 579.0, 338.0, 36.0)));
	areas.extend((0..3).map(|n| {
		let x = [849.0, 964.33, 1071.67][n];
		(
			Target::Overlay(n),
			rect(x, 581.0, [115.33, 107.34, 115.33][n], 44.0),
		)
	}));
	for i in 0..EVENTS.len() {
		areas.push((Target::Event(i), event_rect(i)));
	}
	areas
}

fn event_rect(i: usize) -> Rect {
	let first_row = i < 7;
	let n = if first_row { i } else { i - 7 };
	let (x, width) = if first_row {
		(
			[207.5, 318.53, 451.63, 592.81, 728.94, 859.81, 1051.03][n],
			[102.03, 124.09, 132.19, 127.13, 121.88, 182.22, 127.89][n],
		)
	} else {
		(
			[207.5, 321.64, 430.52, 543.23][n],
			[105.14, 99.88, 103.72, 146.84][n],
		)
	};
	rect(x, if first_row { 689.5 } else { 737.5 }, width, 39.0)
}

fn target_index(target: Target) -> usize {
	match target {
		Target::Shell => 0,
		Target::Close => 1,
		Target::Preview => 2,
		Target::Look(n) => 3 + n,
		Target::Size(n) => 9 + n,
		Target::Color(n) => 12 + n,
		Target::Duration => 15,
		Target::Overlay(n) => 16 + n,
		Target::Event(n) => 19 + n,
	}
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
	Rect { x, y, w, h }
}

fn grown(area: Rect, amount: f32) -> Rect {
	Rect {
		x: area.x - amount,
		y: area.y - amount,
		w: area.w + amount * 2.0,
		h: area.h + amount * 2.0,
	}
}

fn contains(area: Rect, x: f32, y: f32) -> bool {
	x >= area.x && x <= area.x + area.w && y >= area.y && y <= area.y + area.h
}

fn card(canvas: &Canvas, area: Rect, theme: &memphis_core::theme::Theme) {
	canvas.fill_rounded(area, 16.0, theme.card);
	canvas.outline_rounded(
		area,
		16.0,
		1.0,
		if theme.plain_icons {
			theme.text
		} else {
			theme.line
		},
	);
}

fn button(
	canvas: &Canvas,
	area: Rect,
	label: &str,
	selected: bool,
	theme: &memphis_core::theme::Theme,
) {
	if selected {
		canvas.fill_rounded(area, 8.0, theme.action);
	} else {
		canvas.fill_rounded(area, 8.0, theme.window);
		canvas.outline_rounded(area, 8.0, 1.0, theme.outline);
	}
	canvas.text(
		label,
		Font::NoteStrong,
		area,
		Align::Center,
		if selected {
			theme.on_action
		} else {
			theme.text
		},
	);
}

fn show_error(message: &str) {
	let message = windows::core::HSTRING::from(format!("That didn't work.\n{message}"));
	let title = windows::core::w!("memphis");
	// SAFETY: both strings outlive the call.
	unsafe {
		let _ = MessageBoxW(
			None,
			&message,
			title,
			MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
		);
	}
}

unsafe extern "system" fn on_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	let (x, y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
	match message {
		WM_NCHITTEST => {
			let mut at = POINT { x, y };
			// SAFETY: writes to a local point.
			let _ = unsafe { ScreenToClient(window, &mut at) };
			let hit = with_app(|app| {
				let (x, y) = (at.x as f32 / app.scale, at.y as f32 / app.scale);
				if contains(rect(1178.0, 20.0, 36.0, 36.0), x, y) || y >= 64.0 {
					HTCLIENT
				} else {
					HTCAPTION
				}
			})
			.unwrap_or(HTCLIENT);
			return LRESULT(hit as isize);
		}
		WM_MOUSEMOVE => {
			let mut track = TRACKMOUSEEVENT {
				cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
				dwFlags: TME_LEAVE,
				hwndTrack: window,
				dwHoverTime: 0,
			};
			// SAFETY: `track` is a local.
			let _ = unsafe { TrackMouseEvent(&mut track) };
			with_app(|app| app.move_mouse(x, y));
		}
		WM_MOUSELEAVE => {
			with_app(|app| {
				if app.hover.take().is_some() {
					app.redraw();
				}
			});
		}
		WM_LBUTTONUP => {
			if with_app(|app| app.click(x, y)).unwrap_or(false) {
				// SAFETY: ends the message loop on this thread.
				unsafe { PostQuitMessage(0) };
			}
		}
		WM_KEYDOWN => {
			match VIRTUAL_KEY(wparam.0 as u16) {
				VK_ESCAPE => unsafe {
					PostQuitMessage(0);
				},
				VK_TAB => {
					// SAFETY: always works.
					let backwards = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
					with_app(|app| app.focus_next(backwards));
				}
				VK_RETURN | VK_SPACE => {
					if with_app(App::press_focused).unwrap_or(false) {
						// SAFETY: ends the message loop on this thread.
						unsafe { PostQuitMessage(0) };
					}
				}
				VK_LEFT | VK_RIGHT => {
					let by = if VIRTUAL_KEY(wparam.0 as u16) == VK_LEFT {
						-2
					} else {
						2
					};
					with_app(|app| {
						if app.focus == Some(Target::Duration) {
							app.step_duration(by);
						} else {
							app.focus_next(false);
						}
					});
				}
				_ => (),
			};
		}
		access::PRESSED => {
			let index = wparam.0;
			let close = with_app(|app| {
				if let Some((target, _)) = regions().get(index) {
					app.focus = Some(*target);
					app.press_focused()
				} else {
					false
				}
			})
			.unwrap_or(false);
			if close {
				// SAFETY: ends the message loop on this thread.
				unsafe { PostQuitMessage(0) };
			}
		}
		access::MOVED => {
			let index = wparam.0;
			if regions()
				.get(index)
				.is_some_and(|(target, _)| *target == Target::Duration)
			{
				with_app(|app| app.set_duration(lparam.0));
			}
		}
		WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
			return access::provide(window, wparam, lparam);
		}
		WM_CLOSE => unsafe {
			PostQuitMessage(0);
		},
		WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
			with_app(App::redraw);
		}
		// SAFETY: lets Windows process messages we don't use.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	LRESULT(0)
}
