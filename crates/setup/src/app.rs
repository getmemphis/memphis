use std::{
	path::PathBuf,
	process::Command,
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
	},
	thread,
};

use memphis_core::{
	quick::Area,
	setup::{
		Inside, LEFT, NoPoint, Options, Page, Target, buttons, folder_problem, inside, names, wrap,
	},
	shell::memphis_in,
};
use memphis_ui::{
	Panel,
	access::{self, Content, Control, Kind, Place},
	theme,
};
use memphis_win::shell;
use windows::Win32::{
	Foundation::*,
	Graphics::Gdi::*,
	UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

use crate::{
	ENDED, REPORT, TIMER,
	draw::{LICENSE_LINES, View, WINDOW, is_checked, label, texts},
	system,
	work::{self, Install, Problem},
};

/// How much of the progress is shown per picture at most.
const PACE: f32 = 0.025;

/// What to do once the app isn't borrowed anymore.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Then {
	Stay,
	End,
	ChooseFolder,
	Minimize,
}

pub struct App {
	panel: Panel,
	scale: f32,
	page: Page,
	removing: bool,
	options: Options,
	folder: PathBuf,
	problem: String,
	license: Vec<String>,
	scroll: usize,
	/// On screen, and how far it really is.
	shown: f32,
	progress: f32,
	doing: String,
	details: Vec<String>,
	show_details: bool,
	now: bool,
	keep_settings: bool,
	hover: Option<Target>,
	pressed: Option<Target>,
	focus: Option<Target>,
	/// Someone uses the keyboard, so show where it is.
	show_focus: bool,
	stop: Arc<AtomicBool>,
	/// All is done, and only the picture has to catch up.
	ended: bool,
}

impl App {
	/// `remove` is the folder to uninstall.
	pub fn new(panel: Panel, remove: Option<PathBuf>) -> Self {
		let before = system::installed_in();
		let mut options = Options::default();
		if let Some(folder) = &before {
			let exe = folder.join("memphis.exe");
			if exe.exists() {
				options.as_shell = system::is_shell(folder);
				options.start_menu = system::shortcut().is_some_and(|s| s.exists());
			}
		}
		let removing = remove.is_some();
		let page = if removing {
			Page::Confirm
		} else {
			Page::Welcome
		};
		Self {
			panel,
			scale: 1.0,
			page,
			removing,
			options,
			folder: remove.or(before).unwrap_or_else(system::default_folder),
			problem: String::new(),
			license: wrap(include_str!("../../../LICENSE"), 50),
			scroll: 0,
			shown: 0.0,
			progress: 0.0,
			doing: String::new(),
			details: Vec::new(),
			show_details: false,
			now: true,
			keep_settings: true,
			hover: None,
			pressed: None,
			focus: Some(first_focus(page)),
			show_focus: false,
			stop: Arc::default(),
			ended: false,
		}
	}

	pub fn window(&self) -> HWND {
		self.panel.window()
	}

	/// In the middle of the screen with the mouse on it.
	pub fn open(&mut self) {
		let window = self.window();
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
			let _ = GetMonitorInfoW(monitor, &mut info);
			let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
			// A normal window, unlike the other panels.
			let style = WS_EX_LAYERED | WS_EX_APPWINDOW;
			SetWindowLongPtrW(window, GWL_EXSTYLE, style.0 as isize);
			let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX;
			SetWindowLongPtrW(window, GWL_STYLE, style.0 as isize);
		}
		let room = info.rcWork;
		self.scale = fitting(dpi, room);
		let x = (room.left + room.right - (WINDOW.w * self.scale) as i32) / 2;
		let y = (room.top + room.bottom - (WINDOW.h * self.scale) as i32) / 2;
		self.draw_at((x, y));
		// SAFETY: our own window.
		unsafe {
			let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED;
			let _ = SetWindowPos(window, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
			let _ = SetForegroundWindow(window);
		}
		self.announce();
	}

	/// It is on a monitor with another scaling now.
	pub fn dpi_changed(&mut self, dpi: u32, place: RECT) {
		self.scale = fitting(dpi, place_of(self.window()).1);
		self.draw_at((place.left, place.top));
	}

	pub fn draw(&mut self) {
		// SAFETY: our own window.
		if unsafe { IsIconic(self.window()) }.as_bool() {
			return;
		}
		let (place, _) = place_of(self.window());
		self.draw_at((place.left, place.top));
	}

	fn draw_at(&mut self, at: (i32, i32)) {
		let folder = self.folder.to_string_lossy().into_owned();
		let view = View {
			theme: theme(),
			page: self.page,
			removing: self.removing,
			options: &self.options,
			version: work::VERSION,
			folder: &folder,
			problem: &self.problem,
			license: &self.license,
			scroll: self.scroll,
			progress: self.shown,
			doing: &self.doing,
			details: self.show_details.then_some(&self.details[..]),
			now: self.now,
			keep_settings: self.keep_settings,
			hover: self.hover,
			focus: self.focus.filter(|_| self.show_focus),
		};
		let _ = (self.panel).show_at(at, WINDOW, self.scale, |canvas| view.draw(canvas));
		self.describe(at);
	}

	fn places(&self) -> Vec<(Target, Area)> {
		let measure = |canvas: &memphis_ui::Canvas| {
			memphis_core::setup::places(self.page, &self.options, |text| {
				canvas.width(text, memphis_ui::Font::NoteStrong)
			})
		};
		self.panel.measure(measure).unwrap_or_default()
	}

	/// What is only there to be read.
	fn readable(&self) -> Vec<String> {
		let (title, lines) = texts(self.page, &self.options, self.keep_settings);
		let mut all = vec![title.to_string()];
		let text = lines.join(" ").replace("  ", " ");
		let more = match self.page {
			Page::Welcome => format!("Version {}. Updates itself after this.", work::VERSION),
			Page::License => self.license.join("\n"),
			Page::Options => format!("Install to {}", self.folder.display()),
			Page::Working | Page::Removing => self.doing.clone(),
			_ => String::new(),
		};
		all.extend([text, more, self.problem.clone()]);
		all.retain(|text| !text.is_empty());
		all
	}

	/// For screen readers.
	fn describe(&self, at: (i32, i32)) {
		let place = |area: Area| Place {
			left: f64::from(at.0) + f64::from(area.x * self.scale),
			top: f64::from(at.1) + f64::from(area.y * self.scale),
			width: f64::from(area.w * self.scale),
			height: f64::from(area.h * self.scale),
		};
		let texts = self.readable().into_iter().enumerate();
		let mut controls: Vec<Control> = texts
			.map(|(n, name)| Control {
				id: format!("text{n}"),
				name,
				status: String::new(),
				kind: Kind::Text,
				place: place(Area {
					x: LEFT,
					y: 62.0 + 40.0 * n as f32,
					w: 400.0,
					h: 40.0,
				}),
			})
			.collect();
		let before = controls.len();
		let places = self.places();
		let focus = places.iter().position(|(t, _)| Some(*t) == self.focus);
		let (left, other, main) = buttons(self.page);
		controls.extend(places.into_iter().map(|(target, area)| {
			let (name, status) = match target {
				Target::Cancel => (left.unwrap_or(""), ""),
				Target::Other => (other.unwrap_or(""), ""),
				Target::Main => (main.unwrap_or(""), ""),
				Target::Details if self.show_details => ("Hide details", ""),
				Target::Details => ("Show details", ""),
				_ => label(target, &self.options),
			};
			let checked = is_checked(target, &self.options, self.now, self.keep_settings);
			Control {
				id: format!("{target:?}"),
				name: name.into(),
				status: status.into(),
				kind: checked.map_or(Kind::Button, Kind::Switch),
				place: place(area),
			}
		}));
		let content = Content {
			name: self.title().into(),
			controls,
			focus: focus.map(|n| n + before),
		};
		access::show(self.window(), content);
	}

	fn title(&self) -> &'static str {
		if self.removing {
			"Uninstall memphis"
		} else {
			"memphis setup"
		}
	}

	fn announce(&self) {
		// The license is long, and can be read on its own.
		let texts = self.readable();
		let short = texts.iter().filter(|t| t.len() < 1000);
		let text = short.cloned().collect::<Vec<_>>().join(". ");
		access::announce(self.window(), &text);
	}

	fn go_to(&mut self, page: Page) {
		self.page = page;
		self.hover = None;
		self.pressed = None;
		self.focus = Some(first_focus(page));
		self.draw();
		self.announce();
	}

	fn at(&self, x: i32, y: i32) -> Option<Target> {
		let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
		let inside = |a: &Area| x >= a.x && x < a.x + a.w && y >= a.y && y < a.y + a.h;
		let places = self.places();
		places.into_iter().find(|(_, a)| inside(a)).map(|(t, _)| t)
	}

	/// Whether the window is moved from here. In pixels in the window.
	pub fn is_title_bar(&self, x: i32, y: i32) -> bool {
		(y as f32) < 36.0 * self.scale && self.at(x, y).is_none()
	}

	pub fn mouse_moved(&mut self, x: i32, y: i32) {
		let hover = self.at(x, y);
		if hover != self.hover {
			self.hover = hover;
			self.draw();
		}
	}

	pub fn mouse_left(&mut self) {
		if self.hover.take().is_some() {
			self.draw();
		}
	}

	pub fn mouse_down(&mut self, x: i32, y: i32) {
		self.pressed = self.at(x, y);
		self.show_focus = false;
	}

	pub fn mouse_up(&mut self, x: i32, y: i32) -> Then {
		let target = self.at(x, y);
		match self.pressed.take() {
			Some(pressed) if Some(pressed) == target => {
				self.focus = Some(pressed);
				self.press(pressed)
			}
			_ => Then::Stay,
		}
	}

	pub fn wheel(&mut self, by: i16) {
		self.scroll_by(-isize::from(by) / 40);
	}

	fn scroll_by(&mut self, lines: isize) {
		if self.page == Page::License {
			let most = self.license.len().saturating_sub(LICENSE_LINES);
			self.scroll = self.scroll.saturating_add_signed(lines).min(most);
			self.draw();
		}
	}

	pub fn key(&mut self, key: VIRTUAL_KEY, back: bool) -> Then {
		let page = LICENSE_LINES as isize - 1;
		match key {
			VK_TAB => self.move_focus(if back { -1 } else { 1 }),
			VK_UP | VK_DOWN if self.page == Page::License => {
				self.scroll_by(if key == VK_UP { -1 } else { 1 });
			}
			VK_PRIOR => self.scroll_by(-page),
			VK_NEXT => self.scroll_by(page),
			VK_HOME => self.scroll_by(isize::MIN / 2),
			VK_END => self.scroll_by(isize::MAX / 2),
			VK_UP | VK_DOWN
				if matches!(self.focus, Some(Target::NextToWindows | Target::AsShell)) =>
			{
				let target = match key {
					VK_UP => Target::NextToWindows,
					_ => Target::AsShell,
				};
				self.focus = Some(target);
				self.show_focus = true;
				return self.press(target);
			}
			VK_UP | VK_LEFT => self.move_focus(-1),
			VK_DOWN | VK_RIGHT => self.move_focus(1),
			VK_RETURN | VK_SPACE => {
				if let Some(target) = self.focus {
					return self.press(target);
				}
			}
			VK_ESCAPE => return self.leave(),
			_ => (),
		}
		Then::Stay
	}

	fn move_focus(&mut self, by: isize) {
		let targets: Vec<_> = self.places().into_iter().map(|(t, _)| t).collect();
		let count = targets.len() as isize;
		let now = targets.iter().position(|t| Some(*t) == self.focus);
		let next = match now {
			// The first press only shows where it is.
			Some(now) if !self.show_focus => now as isize,
			Some(now) => (now as isize + by).rem_euclid(count),
			None => 0,
		};
		self.focus = targets.get(next as usize).copied();
		self.show_focus = true;
		self.draw();
	}

	/// By a screen reader.
	pub fn pressed(&mut self, control: usize) -> Then {
		let texts = self.readable().len();
		let target = control.checked_sub(texts);
		match target.and_then(|n| self.places().get(n).copied()) {
			Some((target, _)) => {
				self.focus = Some(target);
				self.press(target)
			}
			None => Then::Stay,
		}
	}

	/// The window should close.
	pub fn leave(&mut self) -> Then {
		match self.page {
			Page::Working if self.ended => Then::Stay,
			Page::Working => {
				self.stop.store(true, Ordering::Relaxed);
				self.doing = "Putting everything back".into();
				self.draw();
				self.announce();
				Then::Stay
			}
			Page::Removing => Then::Stay,
			_ => Then::End,
		}
	}

	fn press(&mut self, target: Target) -> Then {
		let options = &mut self.options;
		match target {
			Target::NextToWindows => options.as_shell = false,
			Target::AsShell => options.as_shell = true,
			Target::StartMenu => options.start_menu ^= true,
			Target::SignIn => options.sign_in ^= true,
			Target::RestorePoint => options.restore_point ^= true,
			Target::Now => self.now ^= true,
			Target::KeepSettings => self.keep_settings ^= true,
			Target::Details => self.show_details ^= true,
			Target::Folder => return Then::ChooseFolder,
			Target::Minimize => return Then::Minimize,
			Target::Close | Target::Cancel => return self.leave(),
			Target::Other => return self.other(),
			Target::Main => return self.main(),
		}
		if matches!(target, Target::NextToWindows | Target::AsShell) {
			self.problem.clear();
		}
		self.draw();
		Then::Stay
	}

	fn main(&mut self) -> Then {
		match self.page {
			Page::Welcome => self.go_to(Page::License),
			Page::License => self.go_to(Page::Options),
			Page::Options => self.check(),
			Page::StillOpen => self.install(true, false),
			Page::NoPoint(why) => self.install(false, why == NoPoint::TurnedOff),
			Page::Failed if self.removing => self.uninstall(),
			Page::Failed => self.check(),
			Page::Confirm => self.uninstall(),
			Page::Done => {
				if self.now {
					self.start();
				}
				return Then::End;
			}
			Page::Gone => return Then::End,
			Page::Working | Page::Removing => (),
		}
		Then::Stay
	}

	fn other(&mut self) -> Then {
		match self.page {
			Page::License => self.go_to(Page::Welcome),
			Page::Options => self.go_to(Page::License),
			Page::StillOpen => self.check(),
			Page::NoPoint(_) => {
				self.options.restore_point = false;
				self.install(false, false);
			}
			_ => return Then::End,
		}
		Then::Stay
	}

	pub fn folder_chosen(&mut self, folder: PathBuf) {
		// Like other setups: a folder of its own inside of what was chosen.
		self.folder = match names(&folder).map(|n| inside(n.iter().map(String::as_str))) {
			Ok(Inside::SomethingElse) => folder.join("memphis"),
			_ => folder,
		};
		self.problem = self.find_problem().unwrap_or_default();
		self.draw();
		self.announce();
	}

	fn find_problem(&self) -> Option<String> {
		let what = match names(&self.folder) {
			Ok(names) => inside(names.iter().map(String::as_str)),
			Err(e) => return Some(e.to_string()),
		};
		if let Some(problem) = folder_problem(&self.folder.to_string_lossy(), what) {
			return Some(problem.into());
		}
		if let Some(old) = system::installed_in()
			&& !system::same(&old, &self.folder)
			&& old.join("memphis.exe").exists()
		{
			return Some("memphis is in another folder already. Uninstall it first.".into());
		}
		let shell = shell::read().filter(|s| !s.trim().is_empty());
		let taken = shell.is_some_and(|s| {
			memphis_in(&s).is_none() && !s.trim().to_lowercase().ends_with("explorer.exe")
		});
		(self.options.as_shell && taken).then(|| "Another program is your shell already.".into())
	}

	fn check(&mut self) {
		self.problem = self.find_problem().unwrap_or_default();
		if !self.problem.is_empty() {
			self.go_to(Page::Options);
		} else if system::in_use(&self.folder) {
			self.go_to(Page::StillOpen);
		} else {
			self.install(false, false);
		}
	}

	fn install(&mut self, close: bool, turn_on: bool) {
		let plan = Install {
			folder: self.folder.clone(),
			options: self.options.clone(),
			close,
			turn_on,
			owner: self.window().0 as isize,
		};
		self.work(Page::Working, move |report| work::install(&plan, report));
	}

	fn uninstall(&mut self) {
		let (folder, keep) = (self.folder.clone(), self.keep_settings);
		self.work(Page::Removing, move |report| {
			work::uninstall(&folder, keep, report)
		});
	}

	fn work(
		&mut self,
		page: Page,
		act: impl FnOnce(memphis_core::setup::Report) -> Result<(), Problem> + Send + 'static,
	) {
		(self.shown, self.progress, self.ended) = (0.0, 0.0, false);
		self.problem.clear();
		self.doing.clear();
		self.details.clear();
		self.stop = Arc::default();
		let (stop, window) = (self.stop.clone(), self.window().0 as isize);
		thread::spawn(move || {
			let result = act(&mut |text, progress| {
				post(
					window,
					REPORT,
					progress.to_bits() as usize,
					text.to_string(),
				);
				!stop.load(Ordering::Relaxed)
			});
			post(window, ENDED, 0, result);
		});
		// SAFETY: our own window.
		unsafe { SetTimer(Some(self.window()), TIMER, 16, None) };
		self.go_to(page);
	}

	pub fn report(&mut self, text: String, progress: f32) {
		self.progress = progress;
		// Files and commands are details.
		if text.starts_with(char::is_uppercase) {
			if self.doing != text && !self.stop.load(Ordering::Relaxed) {
				self.doing = text;
				self.announce();
			}
		} else {
			if !self.stop.load(Ordering::Relaxed) {
				self.doing = "Copying files".into();
			}
			self.details.push(text);
		}
		self.draw();
	}

	pub fn ended(&mut self, result: Result<(), Problem>) -> Then {
		let page = match result {
			Ok(()) => {
				self.progress = 1.0;
				self.ended = true;
				return Then::Stay;
			}
			Err(Problem::Stopped) => return Then::End,
			Err(Problem::StillOpen) => Page::StillOpen,
			Err(Problem::NoPoint(why)) => Page::NoPoint(why),
			Err(Problem::Failed(why)) => {
				let after = if self.removing {
					""
				} else {
					" Everything is back to how it was."
				};
				let dot = if why.ends_with('.') { "" } else { "." };
				self.problem = format!("{why}{dot}{after}");
				Page::Failed
			}
		};
		self.stop_timer();
		self.go_to(page);
		Then::Stay
	}

	pub fn tick(&mut self) {
		if self.shown < self.progress {
			let most = if system::animations() { PACE } else { 1.0 };
			self.shown = self.progress.min(self.shown + most);
			self.draw();
		} else if self.ended {
			self.stop_timer();
			self.go_to(if self.removing {
				Page::Gone
			} else {
				Page::Done
			});
		}
	}

	fn stop_timer(&self) {
		// SAFETY: our own window.
		let _ = unsafe { KillTimer(Some(self.window()), TIMER) };
	}

	/// Opens memphis, or signs out to switch to it.
	fn start(&self) {
		if self.options.as_shell {
			let _ = shell::sign_out();
		} else {
			let exe = self.folder.join("memphis.exe");
			let _ = Command::new(exe).current_dir(&self.folder).spawn();
		}
	}
}

/// The safe one where something would be deleted.
fn first_focus(page: Page) -> Target {
	match page {
		Page::Confirm => Target::Other,
		Page::Working => Target::Cancel,
		Page::Removing => Target::Minimize,
		_ => Target::Main,
	}
}

/// Smaller if the screen is.
fn fitting(dpi: u32, room: RECT) -> f32 {
	let wide = (room.right - room.left) as f32 / WINDOW.w;
	let high = (room.bottom - room.top) as f32 / WINDOW.h;
	(dpi as f32 / 96.0 * memphis_ui::text_scale())
		.min(wide)
		.min(high)
}

/// Where a window is, and the room on its monitor.
fn place_of(window: HWND) -> (RECT, RECT) {
	let mut place = RECT::default();
	let mut info = MONITORINFO {
		cbSize: size_of::<MONITORINFO>() as u32,
		..Default::default()
	};
	// SAFETY: plain Win32 calls with pointers to locals.
	unsafe {
		let _ = GetWindowRect(window, &mut place);
		let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
		let _ = GetMonitorInfoW(monitor, &mut info);
	}
	(place, info.rcWork)
}

/// Gives `what` to the thread of the window.
fn post<T>(window: isize, message: u32, number: usize, what: T) {
	let what = Box::into_raw(Box::new(what));
	// SAFETY: whoever handles the message owns the box, or we do if it fails.
	unsafe {
		let window = HWND(window as *mut _);
		if PostMessageW(Some(window), message, WPARAM(number), LPARAM(what as isize)).is_err() {
			drop(Box::from_raw(what));
		}
	}
}
