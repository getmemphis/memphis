//! memphis-wm.exe: for now, a window showing which version runs.
#![windows_subsystem = "windows"]

use std::{mem, process::ExitCode, ptr};

use memphis_core::VERSION;
use memphis_win::wide;
use windows_sys::Win32::{
	Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
	Graphics::Gdi::*,
	System::LibraryLoader::GetModuleHandleW,
	UI::{HiDpi::*, WindowsAndMessaging::*},
};

/// Every size is a multiple of this, before DPI scaling.
const GRID: i32 = 8;
const WIDTH: i32 = 40 * GRID;
const HEIGHT: i32 = 20 * GRID;
const TEXT_SIZE: i32 = 3 * GRID;
const BACKGROUND: COLORREF = rgb(0x16, 0x16, 0x1a);
const TEXT: COLORREF = rgb(0xe8, 0xe8, 0xec);

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
	r | g << 8 | b << 16
}

const fn scale(size: i32, dpi: u32) -> i32 {
	size * dpi as i32 / 96
}

fn main() -> ExitCode {
	if cfg!(feature = "test-crash") {
		return ExitCode::from(3);
	}
	// SAFETY: plain Win32 window setup on one thread; every string is
	// NUL-terminated and outlives its call.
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
		// Icon 1 is linked in by the build script.
		let icon = |width, height| {
			let (width, height) = (GetSystemMetrics(width), GetSystemMetrics(height));
			let id = ptr::without_provenance(1);
			LoadImageW(instance, id, IMAGE_ICON, width, height, LR_DEFAULTCOLOR)
		};
		let class = WNDCLASSEXW {
			cbSize: size_of::<WNDCLASSEXW>() as u32,
			lpfnWndProc: Some(on_message),
			hInstance: instance,
			hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
			hIcon: icon(SM_CXICON, SM_CYICON),
			hIconSm: icon(SM_CXSMICON, SM_CYSMICON),
			hbrBackground: CreateSolidBrush(BACKGROUND),
			lpszClassName: name.as_ptr(),
			..mem::zeroed()
		};
		if RegisterClassExW(&class) == 0 {
			return false;
		}

		let dpi = GetDpiForSystem();
		let (width, height) = (scale(WIDTH, dpi), scale(HEIGHT, dpi));
		let window = CreateWindowExW(
			0,
			name.as_ptr(),
			name.as_ptr(),
			WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
			(GetSystemMetrics(SM_CXSCREEN) - width) / 2,
			(GetSystemMetrics(SM_CYSCREEN) - height) / 2,
			width,
			height,
			ptr::null_mut(),
			ptr::null_mut(),
			instance,
			ptr::null(),
		);
		if window.is_null() {
			return false;
		}
		ShowWindow(window, SW_SHOWNORMAL);

		let mut message = mem::zeroed();
		while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
			TranslateMessage(&message);
			DispatchMessageW(&message);
		}
		true
	}
}

unsafe extern "system" fn on_message(
	window: HWND,
	message: u32,
	wparam: WPARAM,
	lparam: LPARAM,
) -> LRESULT {
	unsafe {
		match message {
			WM_PAINT => paint(window),
			WM_DPICHANGED => {
				// Windows suggests the new position and size.
				let r = &*(lparam as *const RECT);
				let (width, height) = (r.right - r.left, r.bottom - r.top);
				let flags = SWP_NOZORDER | SWP_NOACTIVATE;
				SetWindowPos(window, ptr::null_mut(), r.left, r.top, width, height, flags);
				InvalidateRect(window, ptr::null(), 1);
			}
			WM_DESTROY => PostQuitMessage(0),
			_ => return DefWindowProcW(window, message, wparam, lparam),
		}
	}
	0
}

unsafe fn paint(window: HWND) {
	unsafe {
		let mut ps = mem::zeroed();
		let dc = BeginPaint(window, &mut ps);
		let font = CreateFontW(
			-scale(TEXT_SIZE, GetDpiForWindow(window)),
			0,
			0,
			0,
			FW_NORMAL as i32,
			0,
			0,
			0,
			DEFAULT_CHARSET as _,
			OUT_DEFAULT_PRECIS as _,
			CLIP_DEFAULT_PRECIS as _,
			CLEARTYPE_QUALITY as _,
			0,
			wide("Segoe UI").as_ptr(),
		);
		let old_font = SelectObject(dc, font);
		SetBkMode(dc, TRANSPARENT as _);
		SetTextColor(dc, TEXT);

		let mut area = mem::zeroed();
		GetClientRect(window, &mut area);
		let text = wide(&format!("memphis {VERSION}"));
		let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
		DrawTextW(dc, text.as_ptr(), -1, &mut area, flags);

		SelectObject(dc, old_font);
		DeleteObject(font);
		EndPaint(window, &ps);
	}
}
