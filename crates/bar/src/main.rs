//! memphis-bar.exe: workspaces, open windows, status and clock at the bottom
//! of every monitor. Started by memphis-wm.exe, and ends together with it.
#![cfg(windows)]
#![windows_subsystem = "windows"]

mod app;
mod appbar;
mod clock;
mod draw;
mod grid;
mod icons;
mod popup;
mod quick;
mod status;
mod tray;

use std::{cell::RefCell, env, process::ExitCode};

use memphis_core::{
	bar::{Command, State},
	quick::{AWAKE, OPENED},
	tray::Click,
};
use memphis_ui::{
	Panel, access,
	power_events::{self, BATTERY, BRIGHTNESS, PowerEvents},
};
use windows::{
	Win32::{
		Foundation::*,
		System::{Com::*, DataExchange::COPYDATASTRUCT, Threading::*},
		UI::{
			Accessibility::UiaRootObjectId, Controls::WM_MOUSELEAVE, HiDpi::*,
			Input::KeyboardAndMouse::*, WindowsAndMessaging::*,
		},
	},
	core::Result,
};

use app::App;

/// Tells memphis-wm.exe that the window in `wparam` listens.
const READY: u32 = WM_APP + 2;
/// Some icons were loaded.
const ICONS: u32 = WM_APP + 3;
/// Sound or network changed.
const STATUS: u32 = WM_APP + 4;
/// From explorer, about the space the bar takes.
const APPBAR: u32 = WM_APP + 5;
/// From the wm: the bar on the monitor in `lparam` gets the keyboard.
const FOCUS: u32 = WM_APP + 6;
/// From the wm: opens or closes quick settings there.
const QUICK: u32 = WM_APP + 7;

const CLOCK_TIMER: usize = 1;
const REST_TIMER: usize = 2;
const POPUP_TIMER: usize = 3;
const GRID_TIMER: usize = 4;

/// Marks our own texts in WM_COPYDATA, in both directions.
const TEXT: usize = 0x6d62;
/// The wm only takes a moment, unless something is wrong with it.
const PATIENCE_MS: u32 = 500;

thread_local! {
	static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// memphis-wm.exe.
#[derive(Clone, Copy)]
pub struct Wm {
	process: u32,
	window: HWND,
}

fn main() -> ExitCode {
	// The process it belongs to, and the window of that.
	let mut args = env::args().skip(1);
	let process = args.next().and_then(|pid| pid.parse().ok());
	let window = args.next().and_then(|w| w.parse::<isize>().ok());
	let (Some(process), Some(window)) = (process, window) else {
		return ExitCode::FAILURE;
	};
	let wm = Wm {
		process,
		window: HWND(window as *mut _),
	};
	match run(wm, args.any(|a| a == "--shell")) {
		Ok(()) => ExitCode::SUCCESS,
		Err(_) => ExitCode::FAILURE,
	}
}

fn run(wm: Wm, as_shell: bool) -> Result<()> {
	// SAFETY: plain Win32 calls on one thread.
	unsafe {
		SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
		CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
		let parent = OpenProcess(PROCESS_SYNCHRONIZE, false, wm.process)?;
		// Never shown. Everything that isn't about one monitor goes here.
		let control = Panel::new("memphis-bar-control", "memphis", Some(on_message))?;
		let window = control.window();
		APP.set(Some(App::new(wm, window, as_shell)));
		with_app(|app| app.tick());
		// Only now: the first event says how bright it is, and mustn't get lost.
		let power = PowerEvents::new(window, &[BATTERY[0], BATTERY[1], BRIGHTNESS]);
		PostMessageW(Some(wm.window), READY, WPARAM(window.0 as usize), LPARAM(0))?;
		wait_for(parent);
		drop(power);
		// Before main ends: afterwards Windows takes away the libraries that
		// are needed for this.
		if let Some(app) = APP.take() {
			app.close();
		}
		let _ = DestroyWindow(window);
		CoUninitialize();
		Ok(())
	}
}

/// Handles messages until `parent` or our window is gone.
unsafe fn wait_for(parent: HANDLE) {
	// SAFETY: plain Win32 calls on one thread.
	unsafe {
		let mut message = MSG::default();
		loop {
			while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
				if message.message == WM_QUIT {
					return;
				}
				let _ = TranslateMessage(&message);
				DispatchMessageW(&message);
			}
			let result = MsgWaitForMultipleObjectsEx(
				Some(&[parent]),
				INFINITE,
				QS_ALLINPUT,
				MWMO_INPUTAVAILABLE,
			);
			if result == WAIT_OBJECT_0 {
				return;
			}
		}
	}
}

/// None while the app is busy: what Windows says then comes from something the
/// app is doing itself.
fn with_app<T>(act: impl FnOnce(&mut App) -> T) -> Option<T> {
	APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(act))
}

/// Has to be called without the app in use: the wm answers with a new state
/// before this returns.
fn tell_wm(command: Command) {
	let Some((wm, from)) = with_app(|app| (app.wm(), app.window())) else {
		return;
	};
	let text = command.encode();
	let data = COPYDATASTRUCT {
		dwData: TEXT,
		cbData: text.len() as u32,
		lpData: text.as_ptr().cast_mut().cast(),
	};
	// SAFETY: `data` and the text outlive the call.
	unsafe {
		// Only whoever got the click may hand out the keyboard.
		let _ = AllowSetForegroundWindow(wm.process);
		SendMessageTimeoutW(
			wm.window,
			WM_COPYDATA,
			WPARAM(from.0 as usize),
			LPARAM(&raw const data as isize),
			SMTO_ABORTIFHUNG,
			PATIENCE_MS,
			None,
		);
	}
}

/// The state in a WM_COPYDATA, if it is one of ours.
unsafe fn state(lparam: LPARAM) -> Option<State> {
	// SAFETY: Windows copied both into our process.
	unsafe {
		let data = (lparam.0 as *const COPYDATASTRUCT).as_ref()?;
		if data.dwData != TEXT {
			return None;
		}
		if data.lpData.is_null() {
			return Some(State::default());
		}
		let bytes = std::slice::from_raw_parts(data.lpData.cast(), data.cbData as usize);
		State::decode(std::str::from_utf8(bytes).ok()?)
	}
}

/// For the window that is never shown.
unsafe extern "system" fn on_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	match message {
		WM_COPYDATA => {
			// SAFETY: straight from the message.
			let Some(state) = (unsafe { state(lparam) }) else {
				return LRESULT(0);
			};
			let taken = with_app(|app| app.update(wparam.0, state));
			return LRESULT(taken.unwrap_or(false).into());
		}
		FOCUS => {
			if let Some(bar) = with_app(|app| app.focus(lparam.0)).flatten() {
				// SAFETY: our own window. The wm allowed it.
				let _ = unsafe { SetForegroundWindow(bar) };
			}
		}
		QUICK => {
			with_app(|app| app.toggle_quick(lparam.0));
		}
		OPENED => {
			with_app(|app| app.quick_opened(HWND(wparam.0 as *mut _)));
		}
		AWAKE => {
			with_app(|app| app.stay_awake(wparam.0 != 0));
		}
		ICONS => {
			with_app(|app| app.icons_arrived());
		}
		STATUS | WM_POWERBROADCAST => {
			with_app(|app| app.status_changed());
			if message == WM_POWERBROADCAST {
				// SAFETY: straight from the message.
				if let Some(percent) = unsafe { power_events::brightness(wparam, lparam) } {
					with_app(|app| app.brightness_changed(percent));
				}
			}
		}
		WM_TIMER if wparam.0 == CLOCK_TIMER => {
			with_app(|app| app.tick());
		}
		WM_TIMER if wparam.0 == REST_TIMER => {
			with_app(|app| app.rest());
		}
		WM_TIMER if wparam.0 == POPUP_TIMER => {
			with_app(|app| app.hide_popup());
		}
		WM_TIMER if wparam.0 == GRID_TIMER => {
			with_app(|app| app.watch_grid());
		}
		WM_HOTKEY => {
			with_app(|app| app.sound_key(VIRTUAL_KEY(wparam.0 as u16)));
		}
		WM_TIMECHANGE => {
			with_app(|app| app.tick());
		}
		WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
			with_app(|app| app.settings_changed());
		}
		// SAFETY: ends the message loop of this thread.
		WM_DESTROY => unsafe { PostQuitMessage(0) },
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	LRESULT(0)
}

/// For the bars.
///
/// # Safety
/// Only Windows may call this.
pub unsafe extern "system" fn on_bar_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	let x = lparam.0 as i16 as i32;
	match message {
		// Clicks never take the keyboard from a window.
		WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
		WM_MOUSEMOVE => {
			with_app(|app| app.mouse_moved(window, x));
		}
		WM_MOUSELEAVE => {
			with_app(|app| app.mouse_left(window));
		}
		WM_LBUTTONDOWN => {
			with_app(|app| app.mouse_down(window, x));
		}
		WM_CAPTURECHANGED => {
			with_app(|app| app.let_go());
		}
		WM_LBUTTONUP => {
			if let Some(command) = with_app(|app| app.clicked(window, x)).flatten() {
				tell_wm(command);
			}
		}
		WM_MBUTTONUP => {
			if let Some(command) = with_app(|app| app.middle_clicked(window, x)).flatten() {
				tell_wm(command);
			}
		}
		WM_RBUTTONUP => {
			with_app(|app| app.right_clicked(window, x));
		}
		WM_KEYDOWN => {
			// SAFETY: always works.
			let back = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
			let key = VIRTUAL_KEY(wparam.0 as u16);
			if let Some(command) = with_app(|app| app.key(window, key, back)).flatten() {
				tell_wm(command);
			}
		}
		// The right mouse button is handled above, so it is from a key.
		WM_CONTEXTMENU => {
			with_app(|app| app.menu_key(window));
		}
		// Alt+F4 while it has the keyboard.
		WM_CLOSE => (),
		WM_KILLFOCUS => {
			with_app(|app| app.unfocus(window));
		}
		access::PRESSED => {
			if let Some(command) = with_app(|app| app.pressed(window, wparam.0)).flatten() {
				tell_wm(command);
			}
		}
		WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
			return access::provide(window, wparam, lparam);
		}
		WM_MOUSEWHEEL => {
			with_app(|app| app.wheel(window, (wparam.0 >> 16) as i16));
		}
		APPBAR => {
			with_app(|app| app.space_changed());
		}
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	LRESULT(0)
}

/// For the grid of tray icons.
///
/// # Safety
/// Only Windows may call this.
pub unsafe extern "system" fn on_grid_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	let (x, y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
	let click = match message {
		WM_LBUTTONUP => Click::Left,
		WM_RBUTTONUP => Click::Right,
		WM_MBUTTONUP => Click::Middle,
		// Clicks never take the keyboard from a window.
		WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
		WM_MOUSEMOVE => {
			with_app(|app| app.grid_moved(window, x, y));
			return LRESULT(0);
		}
		WM_MOUSELEAVE => {
			with_app(|app| app.grid_left());
			return LRESULT(0);
		}
		WM_KEYDOWN => {
			// SAFETY: always works.
			let back = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
			with_app(|app| app.grid_key(VIRTUAL_KEY(wparam.0 as u16), back));
			return LRESULT(0);
		}
		WM_CONTEXTMENU => {
			with_app(|app| app.grid_menu());
			return LRESULT(0);
		}
		access::PRESSED => {
			with_app(|app| app.grid_pressed(wparam.0));
			return LRESULT(0);
		}
		WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
			return access::provide(window, wparam, lparam);
		}
		WM_LBUTTONDOWN => {
			with_app(|app| app.grid_down(window, x, y));
			return LRESULT(0);
		}
		WM_CAPTURECHANGED => {
			with_app(|app| app.let_go());
			return LRESULT(0);
		}
		WM_CLOSE => return LRESULT(0),
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	};
	with_app(|app| app.grid_clicked(x, y, click));
	LRESULT(0)
}

/// For the window that gets tray icons.
///
/// # Safety
/// Only Windows may call this.
pub unsafe extern "system" fn on_tray_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	match message {
		WM_COPYDATA => {
			// SAFETY: straight from the message.
			let data = unsafe { tray::data(lparam) };
			let done = data.and_then(|data| with_app(|app| app.icon_changed(data)));
			LRESULT(done.unwrap_or(false).into())
		}
		// Anyone can send it.
		WM_CLOSE => LRESULT(0),
		// SAFETY: passes on what Windows gave us.
		_ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
}
