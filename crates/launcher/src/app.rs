use std::{
	env, fs,
	path::PathBuf,
	time::{SystemTime, UNIX_EPOCH},
};

use memphis_core::{
	config::{Config, LauncherConfig},
	launcher::{
		Mode,
		field::{Field, Jump},
		finder::Finder,
		history::History,
		list::List,
		sum::{self, Sum},
	},
};
use memphis_ui::{
	Panel, Rect, Screen, clipboard,
	sound::{Effect, play},
	theme,
};
use windows::Win32::{
	Foundation::{HWND, RECT},
	Graphics::Gdi::HMONITOR,
	UI::{
		Input::KeyboardAndMouse::*,
		WindowsAndMessaging::{
			GetForegroundWindow, GetWindowRect, SetForegroundWindow, WHEEL_DELTA,
		},
	},
};

use crate::{
	access,
	icons::Icons,
	open::{self, How},
	panel::{Layout, MAX_ROWS, Target, View},
	sources::{self, Source},
};

pub struct App {
	panel: Panel,
	/// While the panel is open.
	open: Option<Open>,
	field: Field,
	mode: Mode,
	list: List,
	/// Counts the texts, to tell results apart.
	query: u64,
	sum: Sum,
	sources: Vec<Box<dyn Source>>,
	icons: Icons,
	config: LauncherConfig,
	history: History,
	/// The first half of a character that needs two.
	half: Option<u16>,
	/// The selection was moved since the last typing.
	moved: bool,
	/// Parts of a turn of the mouse wheel.
	turned: i32,
}

struct Open {
	screen: Screen,
	layout: Layout,
	/// Had the keyboard before.
	before: HWND,
}

impl App {
	pub fn new(panel: Panel, wm: Option<HWND>) -> Self {
		let mut app = Self {
			sources: sources::all(panel.window(), wm),
			panel,
			open: None,
			field: Field::default(),
			mode: Mode::Search,
			list: List::new(MAX_ROWS),
			query: 0,
			sum: Sum::Unfinished,
			config: LauncherConfig {
				history: true,
				folders: Vec::new(),
			},
			history: History::default(),
			icons: Icons::default(),
			half: None,
			moved: false,
			turned: 0,
		};
		app.read_files();
		for source in &mut app.sources {
			source.refresh(&app.config);
		}
		app
	}

	fn read_files(&mut self) {
		let config = fs::read_to_string(folder().join("config.kdl")).unwrap_or_default();
		// memphis-wm.exe already complains about mistakes.
		if let Ok(config) = Config::parse(&config) {
			self.config = config.launcher;
		}
		self.history = if self.config.history {
			History::parse(&fs::read_to_string(folder().join("history")).unwrap_or_default())
		} else {
			History::default()
		};
	}

	pub fn toggle(&mut self, monitor: HMONITOR) {
		if self.open.is_some() {
			return self.close(true);
		}
		let Ok(screen) = Screen::of(monitor) else {
			return;
		};
		self.read_files();
		for source in &mut self.sources {
			source.refresh(&self.config);
			source.opened(&self.config, &self.history);
		}
		let layout = Layout::on(&screen);
		self.list = List::new(layout.rows);
		self.open = Some(Open {
			screen,
			layout,
			// SAFETY: always works.
			before: unsafe { GetForegroundWindow() },
		});
		self.search();
		play(Effect::Open);
		// SAFETY: our own window.
		let _ = unsafe { SetForegroundWindow(self.panel.window()) };
	}

	/// `back` gives the keyboard to the window that had it.
	pub fn close(&mut self, back: bool) {
		let Some(open) = self.open.take() else {
			return;
		};
		play(Effect::Close);
		if back {
			// Only works as long as we have the keyboard ourselves.
			// SAFETY: fails harmlessly if the window is gone.
			let _ = unsafe { SetForegroundWindow(open.before) };
		}
		self.panel.hide();
		self.field.clear();
		self.query += 1;
		self.list.start(self.query);
		self.sum = Sum::Unfinished;
		self.half = None;
		for source in &mut self.sources {
			source.close();
		}
		self.icons.close();
		access::hidden();
	}

	/// Looks for what is in the text field.
	fn search(&mut self) {
		self.query += 1;
		self.moved = false;
		self.list.start(self.query);
		let (mode, text) = Mode::of(self.field.text());
		self.mode = mode;
		self.sum = match mode {
			Mode::Sum => sum::solve(text),
			_ => Sum::Unfinished,
		};
		self.sources_changed();
	}

	/// Adds what the sources know now.
	pub fn sources_changed(&mut self) {
		if self.open.is_none() {
			return;
		}
		let (mode, text) = Mode::of(self.field.text());
		let finder = Finder::new(text, &self.history, now());
		let sources = self.sources.iter_mut().filter(|s| s.mode() == mode);
		let entries = sources.flat_map(|s| s.find(&finder));
		self.list.add(self.query, entries.collect());
		self.draw();
	}

	pub fn icons_arrived(&mut self) {
		self.icons.arrived();
		self.draw();
	}

	fn draw(&mut self) {
		let Some(open) = &self.open else { return };
		let pixels = (32.0 * open.screen.scale()).round() as i32;
		let window = self.panel.window();
		self.icons.want(window, self.list.visible(), pixels);
		let busy = self
			.sources
			.iter()
			.any(|s| s.mode() == self.mode && s.busy());
		let hint = self.sources.iter().find_map(|s| s.hint());
		let view = View {
			theme: theme(),
			field: &self.field,
			mode: self.mode,
			list: &self.list,
			sum: &self.sum,
			empty: if busy { "Searching" } else { "Nothing found" },
			hint: hint.as_deref(),
			icons: self.icons.loaded(),
		};
		let size = open.layout.size(&view);
		let drawn = self.panel.show(&open.screen, size, |canvas| {
			open.layout.draw(canvas, &view);
		});
		if let Err(e) = drawn {
			open::tell(format!("Couldn't show the launcher.\n{}", e.message()));
			return self.close(true);
		}
		let empty = self.list.count() == 0 && self.sum == Sum::Unfinished;
		let help = view.hint.or(empty.then_some(view.empty));
		let help = help.unwrap_or_default().to_string();
		self.describe(help);
	}

	/// Tells screen readers what is on screen.
	fn describe(&self, help: String) {
		let Some(open) = &self.open else { return };
		let mut corner = RECT::default();
		// SAFETY: our own window.
		let _ = unsafe { GetWindowRect(self.panel.window(), &mut corner) };
		let scale = f64::from(open.screen.scale());
		let place = |r: Rect| access::Place {
			left: f64::from(corner.left) + f64::from(r.x) * scale,
			top: f64::from(corner.top) + f64::from(r.y) * scale,
			width: f64::from(r.w) * scale,
			height: f64::from(r.h) * scale,
		};
		let mut items: Vec<_> = self
			.list
			.visible()
			.iter()
			.enumerate()
			.collect::<Vec<_>>()
			.into_iter()
			.map(|(row, entry)| access::Item {
				id: entry.id.clone(),
				name: entry.name.clone(),
				detail: entry.detail.clone(),
				place: place(open.layout.row(row)),
			})
			.collect();
		let result = match &self.sum {
			Sum::Unfinished => None,
			Sum::Result(result) => Some(result.clone()),
			Sum::Problem(problem) => Some(problem.to_string()),
		};
		items.extend(result.map(|name| access::Item {
			id: "sum".into(),
			name,
			detail: String::new(),
			place: place(open.layout.row(0)),
		}));
		access::show(access::Content {
			window: self.panel.window(),
			text: self.field.text().into(),
			text_place: place(open.layout.text()),
			help,
			items,
			selected: self.list.selected_row(),
			reading_list: self.moved,
		});
	}

	fn choose(&mut self, how: How) {
		if let Sum::Result(result) = &self.sum {
			if clipboard::copy(self.panel.window(), result) {
				self.close(true);
			}
			return;
		}
		let Some(id) = self.list.selected().map(|e| e.id.clone()) else {
			return;
		};
		let action = self.sources.iter().find_map(|s| s.open(&id, how));
		let Some(action) = action else { return };
		if sources::remembered(&id) && self.config.history && how != How::Folder {
			self.history.opened(&id, now());
			save(&self.history);
		}
		open::allow_foreground();
		self.close(false);
		action.start();
	}

	fn edit(&mut self, change: impl FnOnce(&mut Field)) {
		let before = self.field.text().to_string();
		change(&mut self.field);
		if self.field.text() == before {
			self.draw();
		} else {
			self.search();
		}
	}

	fn select(&mut self, change: impl FnOnce(&mut List)) {
		change(&mut self.list);
		self.moved = true;
		self.draw();
	}

	pub fn key(&mut self, key: u16) {
		if self.open.is_none() {
			return;
		}
		// SAFETY: always works.
		let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
		let shift = held(VK_SHIFT);
		// AltGr counts as both and types letters.
		let ctrl = held(VK_CONTROL) && !held(VK_MENU);
		let jump = |plain, word| if ctrl { word } else { plain };
		match VIRTUAL_KEY(key) {
			VK_ESCAPE if self.field.text().is_empty() => self.close(true),
			VK_ESCAPE => self.edit(Field::clear),
			VK_RETURN => self.choose(match (ctrl, shift) {
				(true, true) => How::Admin,
				(true, false) => How::Folder,
				_ => How::Normal,
			}),
			VK_UP => self.select(|l| l.step(-1)),
			VK_DOWN => self.select(|l| l.step(1)),
			VK_TAB => self.select(|l| l.step(if shift { -1 } else { 1 })),
			VK_PRIOR => self.select(|l| l.page(-1)),
			VK_NEXT => self.select(|l| l.page(1)),
			VK_LEFT => self.edit(|f| f.jump(jump(Jump::Left, Jump::WordLeft), shift)),
			VK_RIGHT => self.edit(|f| f.jump(jump(Jump::Right, Jump::WordRight), shift)),
			VK_HOME => self.edit(|f| f.jump(Jump::Home, shift)),
			VK_END => self.edit(|f| f.jump(Jump::End, shift)),
			VK_BACK => self.edit(|f| f.remove(jump(Jump::Left, Jump::WordLeft))),
			VK_DELETE if shift => self.cut(),
			VK_DELETE => self.edit(|f| f.remove(jump(Jump::Right, Jump::WordRight))),
			VK_INSERT if shift => self.paste(),
			VK_INSERT if ctrl => self.copy(),
			VK_A if ctrl => self.edit(Field::select_all),
			VK_C if ctrl => self.copy(),
			VK_X if ctrl => self.cut(),
			VK_V if ctrl => self.paste(),
			_ => (),
		}
	}

	fn copy(&self) {
		if !self.field.selected().is_empty() {
			clipboard::copy(self.panel.window(), self.field.selected());
		}
	}

	fn cut(&mut self) {
		if !self.field.selected().is_empty() {
			self.copy();
			self.edit(|f| f.insert(""));
		}
	}

	fn paste(&mut self) {
		if let Some(text) = clipboard::paste(self.panel.window()) {
			self.edit(|f| f.insert(&text));
		}
	}

	/// One UTF-16 unit of typed text.
	pub fn char(&mut self, unit: u16) {
		if self.open.is_none() {
			return;
		}
		let units: Vec<u16> = self.half.take().into_iter().chain([unit]).collect();
		match String::from_utf16(&units) {
			// Enter, Esc and so on come as characters too.
			Ok(text) if text.chars().any(char::is_control) => (),
			Ok(text) => self.edit(|f| f.insert(&text)),
			Err(_) if (0xd800..0xdc00).contains(&unit) => self.half = Some(unit),
			Err(_) => (),
		}
	}

	fn target(&self, (x, y): (i32, i32)) -> Option<Target> {
		let open = self.open.as_ref()?;
		let scale = open.screen.scale();
		let view = View {
			theme: Default::default(),
			field: &self.field,
			mode: self.mode,
			list: &self.list,
			sum: &self.sum,
			empty: "",
			hint: None,
			icons: self.icons.loaded(),
		};
		self.panel.measure(|canvas| {
			let (x, y) = (x as f32 / scale, y as f32 / scale);
			open.layout.target(canvas, &view, x, y)
		})?
	}

	pub fn click(&mut self, at: (i32, i32)) {
		match self.target(at) {
			Some(Target::Text(at)) => {
				let shift = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
				self.edit(|f| f.jump(Jump::To(at), shift));
			}
			Some(Target::Row(row)) if self.list.select_row(row) => self.choose(How::Normal),
			Some(Target::Mode(mode)) => {
				let sign = match mode {
					Mode::Run => ">",
					Mode::Sum => "=",
					Mode::Power => ":",
					Mode::Search => "",
				};
				let same = self.mode == mode;
				self.edit(|f| {
					f.clear();
					// A second click turns it off again.
					f.insert(if same { "" } else { sign });
				});
			}
			_ => (),
		}
	}

	/// Selects text with the left button held.
	pub fn drag(&mut self, at: (i32, i32), held: bool) {
		if held && let Some(Target::Text(to)) = self.target(at) {
			self.edit(|f| f.jump(Jump::To(to), true));
		}
	}

	pub fn wheel(&mut self, by: i16) {
		self.turned += i32::from(by);
		let rows = self.turned / WHEEL_DELTA as i32;
		self.turned %= WHEEL_DELTA as i32;
		if rows != 0 && self.open.is_some() {
			self.select(|l| l.scroll(-rows as isize));
		}
	}
}

/// `%APPDATA%\memphis`.
fn folder() -> PathBuf {
	PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("memphis")
}

fn save(history: &History) {
	// Never half a file, whatever happens.
	let new = folder().join("history.new");
	let _ = fs::write(&new, history.to_text())
		.and_then(|()| fs::rename(&new, folder().join("history")));
}

/// Seconds since 1970.
fn now() -> u64 {
	let time = SystemTime::now().duration_since(UNIX_EPOCH);
	time.map_or(0, |t| t.as_secs())
}
