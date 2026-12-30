//! memphis-wallpaper.exe: the picture behind everything, while explorer isn't
//! there to show one. Started by memphis-wm.exe, and ends together with it.
#![cfg(windows)]
#![windows_subsystem = "windows"]

mod picture;

use std::{cell::RefCell, env, process::ExitCode};

use memphis_core::wallpaper::Wallpaper;
use memphis_ui::theme;
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Gdi::*,
		System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*},
		UI::{HiDpi::*, WindowsAndMessaging::*},
	},
	core::{BOOL, PCWSTR, Result, w},
};

/// Tells memphis-wm.exe that the window in `wparam` listens.
const READY: u32 = WM_APP + 2;
const CLASS: PCWSTR = w!("memphis-wallpaper");
const LATER_TIMER: usize = 1;
/// Windows often says several times that the screens changed.
const LATER_MS: u32 = 300;

thread_local! {
	static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

struct App {
	wallpaper: Wallpaper,
	/// One for every monitor, and where that is.
	windows: Vec<(HWND, RECT)>,
}

fn main() -> ExitCode {
	// The process it belongs to, the window of that, and the picture.
	let mut args = env::args().skip(1);
	let process = args.next().and_then(|pid| pid.parse().ok());
	let window = args.next().and_then(|w| w.parse::<isize>().ok());
	let wallpaper = args.next().and_then(|w| Wallpaper::parse(&w));
	let (Some(process), Some(window), Some(wallpaper)) = (process, window, wallpaper) else {
		return ExitCode::FAILURE;
	};
	match run(process, HWND(window as *mut _), wallpaper) {
		Ok(()) => ExitCode::SUCCESS,
		Err(_) => ExitCode::FAILURE,
	}
}

fn run(process: u32, wm: HWND, wallpaper: Wallpaper) -> Result<()> {
	// SAFETY: plain Win32 calls on one thread.
	unsafe {
		SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
		CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
		let parent = OpenProcess(PROCESS_SYNCHRONIZE, false, process)?;
		let class = WNDCLASSW {
			lpfnWndProc: Some(on_message),
			hInstance: GetModuleHandleW(None)?.into(),
			hCursor: LoadCursorW(None, IDC_ARROW)?,
			lpszClassName: CLASS,
			..Default::default()
		};
		RegisterClassW(&class);
		// Never shown. Hears about the screens and when to end.
		let control = create(w!("memphis-wallpaper-control"))?;
		APP.set(Some(App {
			wallpaper,
			windows: Vec::new(),
		}));
		cover();
		PostMessageW(Some(wm), READY, WPARAM(control.0 as usize), LPARAM(0))?;
		wait_for(parent);
		CoUninitialize();
		Ok(())
	}
}

unsafe fn create(name: PCWSTR) -> Result<HWND> {
	// SAFETY: the class is registered.
	unsafe {
		CreateWindowExW(
			// Not for alt+tab. A click does give it the keyboard, or menus
			// wouldn't notice that they should close.
			WS_EX_TOOLWINDOW,
			CLASS,
			name,
			WS_POPUP,
			0,
			0,
			0,
			0,
			None,
			None,
			Some(GetModuleHandleW(None)?.into()),
			None,
		)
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
				DispatchMessageW(&message);
			}
			let input = MWMO_INPUTAVAILABLE;
			let result = MsgWaitForMultipleObjectsEx(Some(&[parent]), INFINITE, QS_ALLINPUT, input);
			if result == WAIT_OBJECT_0 {
				return;
			}
		}
	}
}

fn monitors() -> Vec<RECT> {
	unsafe extern "system" fn add(_: HMONITOR, _: HDC, at: *mut RECT, list: LPARAM) -> BOOL {
		// SAFETY: both live for as long as the call below.
		unsafe { (*(list.0 as *mut Vec<RECT>)).push(*at) };
		true.into()
	}
	let mut found: Vec<RECT> = Vec::new();
	// SAFETY: `found` outlives the call.
	let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut found as isize)) };
	found
}

/// Puts a window on every monitor. Those that still fit stay.
fn cover() {
	let monitors = monitors();
	let mut old = APP.with_borrow_mut(|app| {
		app.as_mut()
			.map(|a| std::mem::take(&mut a.windows))
			.unwrap_or_default()
	});
	let mut windows = Vec::new();
	for at in monitors {
		if let Some(n) = old.iter().position(|(_, o)| *o == at) {
			windows.push(old.swap_remove(n));
			continue;
		}
		// SAFETY: plain Win32 calls on our own window.
		if let Ok(window) = unsafe { create(w!("memphis-wallpaper")) } {
			windows.push((window, at));
			let (w, h) = (at.right - at.left, at.bottom - at.top);
			let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
			// SAFETY: as above.
			let _ = unsafe { SetWindowPos(window, Some(HWND_BOTTOM), at.left, at.top, w, h, how) };
		}
	}
	for (window, _) in old {
		// SAFETY: our own window.
		let _ = unsafe { DestroyWindow(window) };
	}
	APP.with_borrow_mut(|app| {
		if let Some(app) = app {
			app.windows = windows;
		}
	});
}

/// Another one was picked in Windows.
fn draw_again() {
	let windows = APP.with_borrow(|app| {
		let ours = app.as_ref().filter(|a| a.wallpaper == Wallpaper::Windows);
		ours.map(|a| a.windows.clone())
	});
	for (window, _) in windows.unwrap_or_default() {
		// SAFETY: our own window.
		let _ = unsafe { InvalidateRect(Some(window), None, false) };
	}
}

fn paint(window: HWND) {
	let wallpaper = APP.with_borrow(|app| app.as_ref().map(|a| a.wallpaper.clone()));
	// SAFETY: plain Win32 calls. The pixels are as many as said.
	unsafe {
		let mut area = RECT::default();
		let _ = GetClientRect(window, &mut area);
		let mut paint = PAINTSTRUCT::default();
		let canvas = BeginPaint(window, &mut paint);
		let size = (area.right as u32, area.bottom as u32);
		// Windows keeps what is drawn, so the picture isn't needed for long.
		match wallpaper.map(|w| picture::load(&w, size)) {
			Some(Ok(pixels)) => {
				let info = BITMAPINFO {
					bmiHeader: BITMAPINFOHEADER {
						biSize: size_of::<BITMAPINFOHEADER>() as u32,
						biWidth: area.right,
						// From the top.
						biHeight: -area.bottom,
						biPlanes: 1,
						biBitCount: 32,
						..Default::default()
					},
					..Default::default()
				};
				SetDIBitsToDevice(
					canvas,
					0,
					0,
					size.0,
					size.1,
					0,
					0,
					0,
					size.1,
					pixels.as_ptr().cast(),
					&info,
					DIB_RGB_COLORS,
				);
			}
			_ => {
				let [_, r, g, b] = theme().action.to_be_bytes();
				let brush = CreateSolidBrush(COLORREF(u32::from_le_bytes([r, g, b, 0])));
				FillRect(canvas, &area, brush);
				let _ = DeleteObject(brush.into());
			}
		}
		let _ = EndPaint(window, &paint);
	}
}

unsafe extern "system" fn on_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	// SAFETY: our own window, and what Windows sent along.
	unsafe {
		match message {
			WM_PAINT => paint(window),
			WM_ERASEBKGND => return LRESULT(1),
			// Always behind everything else.
			WM_WINDOWPOSCHANGING => {
				let place = &mut *(lparam.0 as *mut WINDOWPOS);
				place.hwndInsertAfter = HWND_BOTTOM;
				place.flags &= !SWP_NOZORDER;
			}
			WM_DISPLAYCHANGE => {
				SetTimer(Some(window), LATER_TIMER, LATER_MS, None);
			}
			WM_TIMER => {
				let _ = KillTimer(Some(window), LATER_TIMER);
				cover();
			}
			WM_SETTINGCHANGE if is_control(window) => {
				if wparam.0 == SPI_SETDESKWALLPAPER.0 as usize {
					draw_again();
				}
			}
			// Only the wm ends us.
			WM_CLOSE if is_control(window) => PostQuitMessage(0),
			WM_CLOSE => (),
			_ => return DefWindowProcW(window, message, wparam, lparam),
		}
		LRESULT(0)
	}
}

fn is_control(window: HWND) -> bool {
	APP.with_borrow(|app| {
		app.as_ref()
			.is_some_and(|a| a.windows.iter().all(|(w, _)| *w != window))
	})
}
