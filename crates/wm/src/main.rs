//! memphis-wm.exe: tiles windows in scrolling columns.
#![windows_subsystem = "windows"]

mod events;
mod manager;
mod windows;

use std::{cell::RefCell, mem, panic, process::ExitCode, ptr};

use memphis_core::config::{Config, DEFAULT};
use memphis_win::{claim_single_instance, wide};
use windows_sys::Win32::{
	Foundation::{HWND, LPARAM, LRESULT, WPARAM},
	System::LibraryLoader::GetModuleHandleW,
	UI::{HiDpi::*, WindowsAndMessaging::*},
};

use manager::Manager;

/// Checks whether windows ended up where they should.
const VERIFY_TIMER: usize = 1;
const VERIFY_AFTER_MS: u32 = 150;

thread_local! {
	static MANAGER: RefCell<Option<Manager>> = const { RefCell::new(None) };
}

fn main() -> ExitCode {
	if cfg!(feature = "test-crash") {
		return ExitCode::from(3);
	}
	if !claim_single_instance("Local\\memphis-wm") {
		return ExitCode::SUCCESS;
	}
	let default_hook = panic::take_hook();
	panic::set_hook(Box::new(move |info| {
		manager::rescue();
		default_hook(info);
	}));
	// SAFETY: plain Win32 window setup and message loop on one thread; every
	// string is NUL-terminated and outlives its call.
	if unsafe { run() } {
		ExitCode::SUCCESS
	} else {
		ExitCode::FAILURE
	}
}

unsafe fn run() -> bool {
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
		MANAGER.set(Some(Manager::new(config)));
		with_manager(window, Manager::adopt_all);

		let mut message = mem::zeroed();
		while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
			TranslateMessage(&message);
			DispatchMessageW(&message);
		}
		manager::rescue();
		true
	}
}

/// Runs `change`, then lays everything out once.
fn with_manager(window: HWND, change: impl FnOnce(&mut Manager)) {
	let moved = MANAGER.with(|cell| {
		// Windows may call back into us in the middle of a change. Whatever
		// that was about is covered by the check after the timer.
		let Ok(mut slot) = cell.try_borrow_mut() else {
			return true;
		};
		let Some(manager) = slot.as_mut() else {
			return false;
		};
		change(manager);
		manager.lay_out()
	});
	if moved {
		// SAFETY: a timer on our own window; setting it again restarts it.
		unsafe { SetTimer(window, VERIFY_TIMER, VERIFY_AFTER_MS, None) };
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
			with_manager(window, |m| m.handle(&events));
		}
		WM_TIMER if wparam == VERIFY_TIMER => {
			// SAFETY: our own window and timer.
			unsafe { KillTimer(window, VERIFY_TIMER) };
			with_manager(window, Manager::verify);
		}
		WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
			with_manager(window, Manager::refresh_system);
		}
		// SAFETY: ends the message loop of this thread.
		WM_DESTROY => unsafe { PostQuitMessage(0) },
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	0
}
