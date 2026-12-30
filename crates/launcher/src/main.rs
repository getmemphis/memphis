//! memphis-launcher.exe: finds and opens things. Waits hidden until
//! memphis-wm.exe asks for it, and ends together with it.
#![cfg(windows)]
#![windows_subsystem = "windows"]

mod access;
mod app;
mod ask;
mod icons;
mod open;
mod panel;
mod sources;

use std::{cell::RefCell, env, process::ExitCode};

use memphis_ui::Panel;
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Gdi::HMONITOR,
		System::{Com::*, Threading::*},
		UI::{Accessibility::UiaRootObjectId, HiDpi::*, WindowsAndMessaging::*},
	},
	core::Result,
};

use app::App;

/// Opens the panel on the monitor in `wparam`, or closes it.
const OPEN: u32 = WM_APP + 1;
/// Tells memphis-wm.exe that the window in `wparam` listens for `OPEN`.
const READY: u32 = WM_APP + 2;

/// Some icons were loaded.
const ICONS: u32 = WM_APP + 4;

thread_local! {
	static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn main() -> ExitCode {
	// The process it belongs to, and the window of that.
	let mut args = env::args().skip(1);
	let Some(parent) = args.next().and_then(|pid| pid.parse().ok()) else {
		return ExitCode::FAILURE;
	};
	let window = args.next().and_then(|w| w.parse::<isize>().ok());
	match run(parent, window.map(|w| HWND(w as *mut _))) {
		Ok(()) => ExitCode::SUCCESS,
		Err(_) => ExitCode::FAILURE,
	}
}

fn run(parent: u32, wm: Option<HWND>) -> Result<()> {
	// SAFETY: plain Win32 calls on one thread.
	unsafe {
		SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
		CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
		let parent = OpenProcess(PROCESS_SYNCHRONIZE, false, parent)?;
		let panel = Panel::new("memphis-launcher", "Launcher", Some(on_message))?;
		let window = panel.window();
		APP.set(Some(App::new(panel, wm)));
		if let Some(wm) = wm {
			PostMessageW(Some(wm), READY, WPARAM(window.0 as usize), LPARAM(0))?;
		}
		wait_for(parent);
		// Before main ends: afterwards Windows takes away the libraries that
		// are needed for this.
		with_app(|app| app.close(false));
		APP.take();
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

/// Does nothing while the app is busy: what Windows says then comes from
/// something the app is doing itself.
fn with_app(act: impl FnOnce(&mut App)) {
	APP.with(|cell| {
		if let Ok(mut app) = cell.try_borrow_mut()
			&& let Some(app) = app.as_mut()
		{
			act(app);
		}
	});
}

unsafe extern "system" fn on_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	let place = || (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
	match message {
		OPEN => with_app(|app| app.toggle(HMONITOR(wparam.0 as *mut _))),
		sources::CHANGED => with_app(|app| app.sources_changed()),
		ICONS => with_app(|app| app.icons_arrived()),
		WM_KEYDOWN => with_app(|app| app.key(wparam.0 as u16)),
		WM_CHAR => with_app(|app| app.char(wparam.0 as u16)),
		WM_LBUTTONDOWN => with_app(|app| app.click(place())),
		WM_MOUSEMOVE => with_app(|app| app.drag(place(), wparam.0 & 1 != 0)),
		WM_MOUSEWHEEL => with_app(|app| app.wheel((wparam.0 >> 16) as i16)),
		WM_ACTIVATE if wparam.0 & 0xffff == 0 => with_app(|app| app.close(false)),
		WM_DISPLAYCHANGE => with_app(|app| app.close(false)),
		WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
			return access::provide(window, wparam, lparam);
		}
		// SAFETY: ends the message loop of this thread.
		WM_DESTROY => unsafe { PostQuitMessage(0) },
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	LRESULT(0)
}
