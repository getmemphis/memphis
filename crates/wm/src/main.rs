//! memphis-wm.exe: tiles windows in scrolling columns.
#![windows_subsystem = "windows"]

mod autostart;
mod bar;
mod config_file;
mod events;
mod helper;
mod hotkeys;
mod launcher;
mod manager;
mod shell;
mod wallpaper;
mod watch;
mod windows;

use std::{
	cell::{Cell, RefCell},
	env, mem, panic,
	process::ExitCode,
	ptr,
	time::Duration,
};

use memphis_core::{
	config::{Config, DEFAULT},
	desktop::Request,
	shell::Args,
};
use memphis_ui::sound::{Effect, play, play_sync};
use memphis_win::{claim_single_instance, shell::claim_autostart, wide};
use windows_sys::Win32::{
	Foundation::{HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM},
	System::{LibraryLoader::GetModuleHandleW, Threading::INFINITE},
	UI::{HiDpi::*, WindowsAndMessaging::*},
};

use bar::Bar;
use config_file::ConfigFile;
use hotkeys::Hotkeys;
use launcher::Launcher;
use manager::Manager;
use wallpaper::Wallpaper;
use watch::Watch;

/// Checks whether windows ended up where they should.
const VERIFY_TIMER: usize = 1;
const VERIFY_AFTER_MS: u32 = 150;

/// Reads the config once nothing has written to it for a moment.
const RELOAD_TIMER: usize = 2;
const RELOAD_AFTER_MS: u32 = 200;
/// Editors can keep the file locked or missing for a while.
const RELOAD_TRIES: u32 = 10;

/// Tells that the window in `wparam` of one of our helpers listens now.
const WM_READY: u32 = WM_APP + 2;

/// Starts memphis.exe again.
const WATCH_TIMER: usize = 3;

struct App {
	manager: Manager,
	hotkeys: Option<Hotkeys>,
	launcher: Launcher,
	bar: Bar,
	wallpaper: Wallpaper,
	file: ConfigFile,
	watch: Option<Watch>,
	failed_reads: u32,
	/// The timer for `VERIFY_TIMER` is running.
	checking: bool,
}

thread_local! {
	static APP: RefCell<Option<App>> = const { RefCell::new(None) };
	/// Monitors, scaling or theme changed, and nothing took that in yet.
	static SYSTEM_CHANGED: Cell<bool> = const { Cell::new(false) };
}

fn main() -> ExitCode {
	if cfg!(feature = "test-crash") {
		return ExitCode::from(3);
	}
	if !claim_single_instance("Local\\memphis-wm") {
		return ExitCode::SUCCESS;
	}
	let args = Args::parse(env::args().skip(1));
	let default_hook = panic::take_hook();
	panic::set_hook(Box::new(move |info| {
		manager::rescue();
		default_hook(info);
	}));
	// SAFETY: plain Win32 window setup and message loop on one thread; every
	// string is NUL-terminated and outlives its call.
	if unsafe { run(&args) } {
		ExitCode::SUCCESS
	} else {
		ExitCode::FAILURE
	}
}

unsafe fn run(args: &Args) -> bool {
	unsafe {
		SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
		let instance = GetModuleHandleW(ptr::null());
		let name = wide("memphis");
		let class = WNDCLASSW {
			lpfnWndProc: Some(on_message),
			hInstance: instance,
			lpszClassName: name.as_ptr(),
			..mem::zeroed()
		};
		if RegisterClassW(&class) == 0 {
			return false;
		}
		// Never shown. It has to be a normal window to hear about display changes.
		let window = CreateWindowExW(
			WS_EX_TOOLWINDOW,
			name.as_ptr(),
			name.as_ptr(),
			WS_POPUP,
			0,
			0,
			0,
			0,
			ptr::null_mut(),
			ptr::null_mut(),
			instance,
			ptr::null(),
		);
		if window.is_null() {
			return false;
		}

		let config = Config::parse(DEFAULT).expect("the default config is valid");
		events::listen(window);
		APP.set(Some(App {
			manager: Manager::new(config),
			hotkeys: None,
			launcher: Launcher::new(window),
			bar: Bar::new(window, args.shell),
			wallpaper: Wallpaper::new(window, args.shell),
			file: ConfigFile::open(),
			watch: Watch::new(args),
			failed_reads: 0,
			checking: false,
		}));
		with_app(window, |app| {
			app.load_config(window);
			app.manager.adopt_all();
		});
		if args.sign_in && claim_autostart() {
			autostart::start_all();
			play(Effect::SignIn);
		}

		message_loop(window);
		// First, so windows come back to the full space.
		APP.with_borrow_mut(|app| {
			if let Some(app) = app {
				app.bar.configure(false);
			}
		});
		manager::rescue();
		// Gives the shortcuts back.
		let watch = APP.take().and_then(|app| app.watch);
		if let Some(watch) = watch {
			watch.finish();
		}
		true
	}
}

unsafe fn message_loop(window: HWND) {
	unsafe {
		let mut message = mem::zeroed();
		loop {
			while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
				if message.message == WM_QUIT {
					return;
				}
				TranslateMessage(&message);
				DispatchMessageW(&message);
			}
			let (changed, launcher, bar, wallpaper, watched) = APP.with_borrow(|app| {
				let app = app.as_ref();
				(
					app.and_then(|a| a.file.changed_event()),
					app.and_then(|a| a.launcher.process()),
					app.and_then(|a| a.bar.process()),
					app.and_then(|a| a.wallpaper.process()),
					app.and_then(|a| a.watch.as_ref()?.process()),
				)
			});
			let handles: Vec<_> = [changed, launcher, bar, wallpaper, watched]
				.into_iter()
				.flatten()
				.collect();
			let result = MsgWaitForMultipleObjectsEx(
				handles.len() as u32,
				handles.as_ptr(),
				INFINITE,
				QS_ALLINPUT,
				MWMO_INPUTAVAILABLE,
			);
			let signaled = handles.get((result - WAIT_OBJECT_0) as usize).copied();
			if signaled.is_some() && signaled == launcher {
				APP.with_borrow_mut(|app| {
					if let Some(app) = app {
						app.launcher.ended();
					}
				});
			} else if signaled.is_some() && signaled == bar {
				with_app(window, |app| {
					app.bar.ended();
					app.manager.refresh_system();
				});
			} else if signaled.is_some() && signaled == wallpaper {
				APP.with_borrow_mut(|app| {
					if let Some(app) = app {
						app.wallpaper.ended();
					}
				});
			} else if signaled.is_some() && signaled == watched {
				let after = APP.with_borrow_mut(|app| Some(app.as_mut()?.watch.as_mut()?.ended()));
				start_watch_timer(window, after.unwrap_or_default());
			} else if signaled.is_some() {
				APP.with_borrow_mut(|app| {
					if let Some(app) = app {
						app.file.listen_again();
						app.failed_reads = 0;
					}
				});
				SetTimer(window, RELOAD_TIMER, RELOAD_AFTER_MS, None);
			}
		}
	}
}

impl App {
	/// Applies the config file if it changed and has no mistakes.
	fn load_config(&mut self, window: HWND) {
		let last_try = self.failed_reads + 1 >= RELOAD_TRIES;
		let text = match self.file.read(last_try) {
			Ok(Some(text)) => text,
			Ok(None) => return,
			Err(_) => {
				self.failed_reads += 1;
				if self.failed_reads < RELOAD_TRIES {
					// SAFETY: a timer on our own window.
					unsafe { SetTimer(window, RELOAD_TIMER, RELOAD_AFTER_MS, None) };
				} else if self.hotkeys.is_none() {
					self.use_shortcuts(window);
				}
				return;
			}
		};
		match Config::parse(&text) {
			Ok(config) => {
				shell::close_message();
				self.manager.configure(config);
				self.use_shortcuts(window);
			}
			Err(e) => {
				shell::tell(format!(
					"There is a mistake in line {} of config.kdl:\n{}\n\nThe last good settings stay active.",
					e.line, e.message
				));
				if self.hotkeys.is_none() {
					self.use_shortcuts(window);
				}
			}
		}
	}

	fn take_in_system(&mut self) -> bool {
		let changed = SYSTEM_CHANGED.take();
		if changed {
			self.bar.reserve();
			self.manager.refresh_system();
		}
		changed
	}

	fn use_shortcuts(&mut self, window: HWND) {
		// The old ones have to go first, or they'd be in the way.
		self.hotkeys = None;
		let (hotkeys, taken) = Hotkeys::register(window, self.manager.binds());
		self.hotkeys = Some(hotkeys);
		let bar = self.manager.shows_bar(self.bar.as_shell());
		self.launcher.configure(self.manager.binds(), bar);
		self.bar.configure(bar);
		self.wallpaper.configure(self.manager.wallpaper());
		self.manager.refresh_system();
		if !taken.is_empty() {
			shell::tell(format!(
				"Windows or another program already uses these shortcuts:\n{}\n\nYou can pick others in config.kdl.",
				taken.join("\n")
			));
		}
	}

	fn press(&mut self, window: HWND, id: usize) {
		let Some(action) = self.hotkeys.as_ref().and_then(|h| h.action(id)) else {
			return;
		};
		let request = self.manager.run(action);
		self.finish(window, request);
	}

	/// Something was clicked in the bar.
	fn command(&mut self, window: HWND, from: HWND, text: &str) {
		if let Some(command) = self.bar.command(from, text) {
			let request = self.manager.command(command);
			self.finish(window, request);
		}
	}

	fn finish(&mut self, window: HWND, request: Option<Request>) {
		match request {
			Some(Request::Close(target)) => windows::close(windows::handle(target)),
			Some(Request::Spawn(command)) => shell::spawn(command),
			Some(Request::OpenLauncher(monitor)) => self.launcher.open(monitor),
			Some(Request::FocusBar(monitor)) => self.bar.focus(monitor),
			Some(Request::OpenQuickSettings(monitor)) => self.bar.open_quick_settings(monitor),
			// Destroying it right here would call back into us.
			Some(Request::Quit) => windows::close(window),
			Some(Request::Focus(_)) | None => (),
		}
	}
}

fn start_watch_timer(window: HWND, after: Duration) {
	// SAFETY: a timer on our own window.
	unsafe { SetTimer(window, WATCH_TIMER, after.as_millis() as u32, None) };
}

/// Runs `change`, then lays everything out once.
fn with_app(window: HWND, change: impl FnOnce(&mut App)) {
	let (moved, news) = APP.with(|cell| {
		// Windows may call back into us in the middle of a change. Whatever
		// that was about is covered by the check after the timer.
		let Ok(mut slot) = cell.try_borrow_mut() else {
			return (true, None);
		};
		let Some(app) = slot.as_mut() else {
			return (false, None);
		};
		change(app);
		app.take_in_system();
		let mut pending = app.manager.lay_out();
		// It can also change in the middle of laying out.
		if app.take_in_system() {
			pending |= app.manager.lay_out();
		}
		let in_game = app.manager.in_game();
		if let Some(hotkeys) = &mut app.hotkeys {
			hotkeys.set_in_game(in_game);
		}
		// Restarting a running timer would put the check off again and again.
		let start = pending && !app.checking;
		app.checking |= pending;
		let state = app.manager.state();
		(start, app.bar.update(window, state))
	});
	if moved {
		// SAFETY: a timer on our own window.
		unsafe { SetTimer(window, VERIFY_TIMER, VERIFY_AFTER_MS, None) };
	}
	// Not while the app is in use: a click in the bar can come in meanwhile.
	if let Some(news) = news
		&& !news.send()
	{
		APP.with(|cell| {
			if let Ok(mut app) = cell.try_borrow_mut()
				&& let Some(app) = app.as_mut()
			{
				app.bar.forget_sent();
			}
		});
	}
}

unsafe extern "system" fn on_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	match message {
		events::WM_EVENTS => {
			let events = events::take();
			with_app(window, |app| app.manager.handle(&events));
		}
		WM_TIMER if wparam == VERIFY_TIMER => {
			// SAFETY: our own window and timer.
			unsafe { KillTimer(window, VERIFY_TIMER) };
			with_app(window, |app| {
				app.checking = false;
				app.manager.verify();
			});
		}
		WM_TIMER if wparam == RELOAD_TIMER => {
			// SAFETY: our own window and timer.
			unsafe { KillTimer(window, RELOAD_TIMER) };
			with_app(window, |app| app.load_config(window));
		}
		WM_TIMER if wparam == WATCH_TIMER => {
			// SAFETY: our own window and timer.
			unsafe { KillTimer(window, WATCH_TIMER) };
			let restart = APP.with_borrow_mut(|app| Some(app.as_mut()?.watch.as_mut()?.restart()));
			match restart {
				Some(Ok(())) => windows::close(window),
				Some(Err(after)) => start_watch_timer(window, after),
				None => (),
			}
		}
		WM_READY => with_app(window, |app| {
			app.launcher.ready(wparam as HWND);
			app.bar.ready(wparam as HWND);
			app.wallpaper.ready(wparam as HWND);
		}),
		WM_COPYDATA => {
			// SAFETY: straight from the message.
			if let Some(text) = unsafe { bar::text(lparam) } {
				with_app(window, |app| app.command(window, wparam as HWND, text));
				return 1;
			}
		}
		WM_HOTKEY => with_app(window, |app| app.press(window, wparam)),
		WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
			SYSTEM_CHANGED.set(true);
			with_app(window, |_| ());
		}
		// Windows is shutting down. Someone could still cancel that, without
		// anything left to bring parked windows back.
		WM_ENDSESSION if wparam != 0 => {
			manager::rescue();
			play_sync(Effect::SignOut);
			// SAFETY: ends the message loop of this thread.
			unsafe { PostQuitMessage(0) };
		}
		// SAFETY: ends the message loop of this thread.
		WM_DESTROY => unsafe { PostQuitMessage(0) },
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	0
}
