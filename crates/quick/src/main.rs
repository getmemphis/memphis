//! memphis-quick.exe: quick settings. Started by memphis-bar.exe, and ends when
//! the panel closes.
#![cfg(windows)]
#![windows_subsystem = "windows"]

mod app;
#[cfg_attr(feature = "pretend", allow(dead_code))]
mod bt;
mod draw;
mod draw_bluetooth;
mod draw_wifi;
mod pieces;
#[cfg(feature = "pretend")]
mod pretend;
mod radios;
mod system;
#[cfg_attr(feature = "pretend", allow(dead_code))]
mod wlan;

use std::{cell::RefCell, env, process::ExitCode};

use memphis_ui::{Panel, access, power};
use windows::{
	Win32::{
		Foundation::*,
		System::{Com::*, Threading::*},
		UI::{
			Accessibility::UiaRootObjectId, Controls::WM_MOUSELEAVE, HiDpi::*,
			Input::KeyboardAndMouse::*, Input::*, WindowsAndMessaging::*,
		},
	},
	core::{Error, HSTRING, Result, w},
};

use app::{App, Start, Then};

/// The volume or the outputs changed.
const SOUND: u32 = WM_APP + 1;
/// A `Box<Vec<radios::State>>` is in `lparam`.
const RADIOS: u32 = WM_APP + 2;

/// A `Box<wlan::News>` is in `lparam`.
const WIFI: u32 = WM_APP + 3;
/// A `Box<bt::News>` is in `lparam`.
const BLUETOOTH: u32 = WM_APP + 4;

const OUTPUTS_TIMER: usize = 1;

thread_local! {
	static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn main() -> ExitCode {
	let numbers: Vec<isize> = env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
	let [process, bar, right, bottom, top, dpi, awake] = numbers[..] else {
		return ExitCode::FAILURE;
	};
	let start = Start {
		bar: HWND(bar as *mut _),
		right: right as i32,
		bottom: bottom as i32,
		top: top as i32,
		dpi: dpi as u32,
		awake: awake != 0,
	};
	match run(process as u32, start) {
		Ok(()) => ExitCode::SUCCESS,
		Err(_) => ExitCode::FAILURE,
	}
}

fn run(bar: u32, start: Start) -> Result<()> {
	// SAFETY: plain Win32 calls on one thread.
	unsafe {
		SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
		CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
		let bar = OpenProcess(PROCESS_SYNCHRONIZE, false, bar)?;
		let panel = Panel::new("memphis-quick", "Quick settings", Some(on_message))?;
		let window = panel.window();
		APP.set(Some(App::new(panel, start)));
		with_app(|app| app.open());
		let _ = SetForegroundWindow(window);
		// Without a desktop, a click next to all windows reaches nobody.
		let mouse = RAWINPUTDEVICE {
			usUsagePage: 1,
			usUsage: 2,
			dwFlags: RIDEV_INPUTSINK,
			hwndTarget: window,
		};
		let _ = RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32);
		wait_for(bar);
		// Still there if the bar is gone, or another window got the keyboard.
		if let Some(app) = APP.take() {
			app.close(false);
		}
		CoUninitialize();
		Ok(())
	}
}

/// Handles messages until `bar` or our window is gone.
unsafe fn wait_for(bar: HANDLE) {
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
			let handles = [bar];
			let result = MsgWaitForMultipleObjectsEx(
				Some(&handles),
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

fn finish(then: Option<Then>) {
	let Some(then) = then else {
		return;
	};
	if let Some(app) = APP.take() {
		app.close(matches!(then, Then::Close));
	}
	if let Then::Power(how) = then
		&& let Err(e) = power::run(how)
	{
		tell(&e);
	}
	// SAFETY: ends the message loop of this thread.
	unsafe { PostQuitMessage(0) };
}

fn tell(error: &Error) {
	let text = HSTRING::from(format!("That didn't work.\n{}", error.message()));
	let style = MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST;
	// SAFETY: both texts outlive the call.
	unsafe { MessageBoxW(None, &text, w!("memphis"), style) };
}

/// Whether a mouse button went down somewhere outside of memphis' own windows.
unsafe fn clicked_elsewhere(lparam: LPARAM) -> bool {
	// SAFETY: `lparam` is from the message, and the buffer is as big as said.
	unsafe {
		let mut input = RAWINPUT::default();
		let mut size = size_of::<RAWINPUT>() as u32;
		let read = GetRawInputData(
			HRAWINPUT(lparam.0 as *mut _),
			RID_INPUT,
			Some((&raw mut input).cast()),
			&mut size,
			size_of::<RAWINPUTHEADER>() as u32,
		);
		if read == u32::MAX || input.header.dwType != RIM_TYPEMOUSE.0 {
			return false;
		}
		let down = RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN;
		let buttons = u32::from(input.data.mouse.Anonymous.Anonymous.usButtonFlags);
		if buttons & down == 0 {
			return false;
		}
		let mut at = POINT::default();
		let _ = GetCursorPos(&mut at);
		let mut class = [0u16; 32];
		let len = GetClassNameW(WindowFromPoint(at), &mut class);
		// The bar closes us itself.
		!String::from_utf16_lossy(&class[..len as usize]).starts_with("memphis-")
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
		WM_MOUSEMOVE => {
			let mut track = TRACKMOUSEEVENT {
				cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
				dwFlags: TME_LEAVE,
				hwndTrack: window,
				dwHoverTime: 0,
			};
			// SAFETY: `track` is a local.
			let _ = unsafe { TrackMouseEvent(&mut track) };
			with_app(|app| app.mouse_moved(x, y));
		}
		WM_MOUSELEAVE => {
			with_app(|app| app.mouse_left());
		}
		WM_LBUTTONDOWN => {
			if with_app(|app| app.mouse_down(x, y)) == Some(true) {
				// SAFETY: our own window.
				unsafe { SetCapture(window) };
			}
		}
		WM_LBUTTONUP => {
			// SAFETY: always works.
			let _ = unsafe { ReleaseCapture() };
			finish(with_app(|app| app.mouse_up(x, y)).flatten());
		}
		WM_MOUSEWHEEL => {
			with_app(|app| app.wheel((wparam.0 >> 16) as i16));
		}
		WM_KEYDOWN => {
			// SAFETY: always works.
			let back = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
			let key = VIRTUAL_KEY(wparam.0 as u16);
			finish(with_app(|app| app.key(key, back)).flatten());
		}
		WM_CHAR => {
			with_app(|app| app.char(wparam.0 as u16));
		}
		WM_RBUTTONUP => {
			with_app(|app| app.right_click(x, y));
		}
		access::TYPED => {
			// SAFETY: made for this message.
			let text = unsafe { Box::from_raw(lparam.0 as *mut String) };
			with_app(|app| app.typed(wparam.0, &text));
		}
		WIFI => {
			// SAFETY: made for this message, which only comes from our thread.
			let news = unsafe { Box::from_raw(lparam.0 as *mut wlan::News) };
			with_app(|app| app.wifi_news(*news));
		}
		BLUETOOTH => {
			// SAFETY: made for this message, which only comes from our thread.
			let news = unsafe { Box::from_raw(lparam.0 as *mut bt::News) };
			with_app(|app| app.bluetooth_news(*news));
		}
		access::PRESSED => finish(with_app(|app| app.pressed(wparam.0)).flatten()),
		access::MOVED => {
			with_app(|app| app.moved(wparam.0, lparam.0));
		}
		WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
			return access::provide(window, wparam, lparam);
		}
		// SAFETY: straight from the message.
		WM_INPUT => unsafe {
			if clicked_elsewhere(lparam) && with_app(|app| app.may_close()) != Some(false) {
				PostQuitMessage(0);
			}
			// Frees it.
			return DefWindowProcW(window, message, wparam, lparam);
		},
		// SAFETY: ends the message loop of this thread.
		WM_ACTIVATE if wparam.0 & 0xffff == WA_INACTIVE as usize => unsafe {
			if with_app(|app| app.may_close()) != Some(false) {
				PostQuitMessage(0);
			}
		},
		// From the bar, or Alt+F4.
		WM_CLOSE => finish(Some(Then::Close)),
		SOUND => {
			with_app(|app| app.sound_changed());
		}
		RADIOS => {
			// SAFETY: made for this message, which only comes from our thread.
			let radios = unsafe { Box::from_raw(lparam.0 as *mut Vec<radios::State>) };
			with_app(|app| app.radios_changed(*radios));
		}
		WM_TIMER => {
			with_app(|app| app.outputs_changed());
		}
		WM_POWERBROADCAST | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
			with_app(|app| app.system_changed());
		}
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	LRESULT(0)
}
