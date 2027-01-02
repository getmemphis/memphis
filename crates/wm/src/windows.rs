//! Finding, describing and moving other programs' windows.

use std::{
	hash::{DefaultHasher, Hash, Hasher},
	mem::zeroed,
	ptr,
};

use memphis_core::{
	bar::scaled_dpi,
	config::WindowInfo,
	geometry::{Rect, WindowId},
	parking::Monitor,
};
use memphis_win::wide;
use windows_sys::Win32::{
	Foundation::{COLORREF, CloseHandle, HANDLE, HWND, LPARAM, RECT},
	Graphics::{Dwm::*, Gdi::*},
	Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
	System::{Registry::*, Threading::*},
	UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// Parts of the desktop itself, and popups that aren't really windows.
const IGNORED_CLASSES: [&str; 9] = [
	"Progman",
	"WorkerW",
	"Shell_TrayWnd",
	"Shell_SecondaryTrayWnd",
	"Windows.UI.Core.CoreWindow",
	"XamlExplorerHostIslandWindow",
	"ForegroundStaging",
	"#32768",
	"tooltips_class32",
];

/// Class and title of the windows of memphis-wallpaper.exe.
const WALLPAPER: &str = "memphis-wallpaper";

/// A window memphis wants to manage.
pub struct Found {
	pub info: WindowInfo,
	pub rect: Rect,
	pub has_title_bar: bool,
}

pub fn handle(window: WindowId) -> HWND {
	ptr::with_exposed_provenance_mut(window as usize)
}

pub fn id(window: HWND) -> WindowId {
	window.expose_provenance() as WindowId
}

fn rect(r: &RECT) -> Rect {
	Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

pub fn monitors() -> Vec<Monitor> {
	unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> i32 {
		// SAFETY: `list` is the vector below, which outlives the enumeration.
		unsafe {
			let mut info: MONITORINFOEXW = zeroed();
			info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
			if GetMonitorInfoW(monitor, (&raw mut info).cast()) == 0 {
				return 1;
			}
			let (mut dpi, mut same) = (96, 96);
			GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
			(*(list as *mut Vec<Monitor>)).push(Monitor {
				id: monitor_id(&info.szDevice),
				bounds: rect(&info.monitorInfo.rcMonitor),
				work: rect(&info.monitorInfo.rcWork),
				dpi,
				primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
			});
			1
		}
	}
	let mut list: Vec<Monitor> = Vec::new();
	// SAFETY: the callback only uses `list`, during this call.
	unsafe {
		EnumDisplayMonitors(
			ptr::null_mut(),
			ptr::null(),
			Some(each),
			&raw mut list as LPARAM,
		)
	};
	list
}

/// Handles change with the resolution, and names like `DISPLAY2` after plugging
/// a monitor back in. The path of the monitor itself stays.
fn monitor_id(name: &[u16; 32]) -> isize {
	// SAFETY: plain data, for which zeros are valid.
	let mut device: DISPLAY_DEVICEW = unsafe { zeroed() };
	device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
	// SAFETY: `name` ends with a zero, `device` is a local.
	let found = unsafe {
		EnumDisplayDevicesW(name.as_ptr(), 0, &mut device, EDD_GET_DEVICE_INTERFACE_NAME)
	};
	let mut hash = DefaultHasher::new();
	if found != 0 && device.DeviceID[0] != 0 {
		device.DeviceID.hash(&mut hash);
	} else {
		name.hash(&mut hash);
	}
	hash.finish() as isize
}

/// Where maximized windows go on the monitor this is on. Tells nobody, since
/// that would wait for every program.
pub fn set_work_area(work: Rect) {
	let mut area = RECT {
		left: work.x,
		top: work.y,
		right: work.right(),
		bottom: work.bottom(),
	};
	// SAFETY: `area` is a local.
	unsafe { SystemParametersInfoW(SPI_SETWORKAREA, 0, (&raw mut area).cast(), 0) };
}

/// Every top-level window, front to back.
pub fn all() -> Vec<HWND> {
	unsafe extern "system" fn each(window: HWND, list: LPARAM) -> i32 {
		// SAFETY: `list` is the vector below, which outlives the enumeration.
		unsafe { (*(list as *mut Vec<HWND>)).push(window) };
		1
	}
	let mut list: Vec<HWND> = Vec::new();
	// SAFETY: the callback only uses `list`, during this call.
	unsafe { EnumWindows(Some(each), &raw mut list as LPARAM) };
	list
}

fn dwm<T>(window: HWND, attribute: i32) -> Option<T> {
	// SAFETY: every `T` used here is a plain Win32 value of the right size.
	unsafe {
		let mut value: T = zeroed();
		let size = size_of::<T>() as u32;
		let result = DwmGetWindowAttribute(window, attribute as _, (&raw mut value).cast(), size);
		(result == 0).then_some(value)
	}
}

/// Shown to the user, so neither hidden, minimized nor cloaked.
pub fn is_open(window: HWND) -> bool {
	// SAFETY: these accept any handle, even of windows that are gone.
	unsafe {
		IsWindowVisible(window) != 0
			&& IsIconic(window) == 0
			&& dwm::<u32>(window, DWMWA_CLOAKED).unwrap_or(0) == 0
	}
}

/// What the user sees of the window, without its invisible borders.
pub fn frame(window: HWND) -> Option<Rect> {
	dwm::<RECT>(window, DWMWA_EXTENDED_FRAME_BOUNDS).map(|r| rect(&r))
}

fn styles(window: HWND) -> (u32, u32) {
	// SAFETY: accepts any handle.
	unsafe {
		(
			GetWindowLongPtrW(window, GWL_STYLE) as u32,
			GetWindowLongPtrW(window, GWL_EXSTYLE) as u32,
		)
	}
}

fn text(read: impl FnOnce(&mut [u16]) -> i32) -> String {
	let mut buffer = [0; 512];
	let length = read(&mut buffer).max(0) as usize;
	String::from_utf16_lossy(&buffer[..length])
}

/// `None` if Windows won't say, as for some protected programs.
///
/// # Safety
/// `process` has to be a valid process handle.
unsafe fn is_elevated(process: HANDLE) -> Option<bool> {
	unsafe {
		let mut token = ptr::null_mut();
		if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
			return None;
		}
		let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
		let mut size = size_of::<TOKEN_ELEVATION>() as u32;
		let buffer = (&raw mut elevation).cast();
		let known = GetTokenInformation(token, TokenElevation, buffer, size, &mut size) != 0;
		CloseHandle(token);
		known.then_some(elevation.TokenIsElevated != 0)
	}
}

/// The program's file name. `None` for ourselves, and if Windows doesn't let us
/// move its windows, because it runs as admin and we don't.
fn program(window: HWND) -> Option<String> {
	// SAFETY: the handle opened here is valid until it is closed.
	unsafe {
		let mut pid = 0;
		GetWindowThreadProcessId(window, &mut pid);
		if pid == GetCurrentProcessId() {
			return None;
		}
		let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
		if process.is_null() {
			return None;
		}
		let elevated = is_elevated(process);
		let mut path = [0; 1024];
		let mut length = path.len() as u32;
		let named = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) != 0;
		CloseHandle(process);
		if !named || elevated? && is_elevated(GetCurrentProcess()) != Some(true) {
			return None;
		}
		let path = String::from_utf16_lossy(&path[..length as usize]);
		let name = path.rsplit('\\').next().unwrap_or_default();
		Some(name.into())
	}
}

/// `None` if memphis should leave the window alone.
pub fn describe(window: HWND) -> Option<Found> {
	// SAFETY: these accept any handle, even of windows that are gone.
	let (root, owner, dpi) = unsafe {
		(
			GetAncestor(window, GA_ROOT),
			GetWindow(window, GW_OWNER),
			GetDpiForWindow(window),
		)
	};
	if root != window || !is_open(window) {
		return None;
	}
	let (style, extended) = styles(window);
	let has_title_bar = style & WS_CAPTION == WS_CAPTION;
	let resizable = style & WS_THICKFRAME != 0;
	let is_tool = extended & WS_EX_TOOLWINDOW != 0 && extended & WS_EX_APPWINDOW == 0;
	if is_tool || extended & WS_EX_NOACTIVATE != 0 || (!owner.is_null() && !has_title_bar) {
		return None;
	}
	// SAFETY: both write at most the length they are given.
	let class = class_name(window);
	let title = text(|b| unsafe { InternalGetWindowText(window, b.as_mut_ptr(), b.len() as i32) });
	let bare = !has_title_bar && !resizable && title.is_empty();
	if bare || IGNORED_CLASSES.contains(&class.as_str()) {
		return None;
	}
	let rect = frame(window).filter(|r| r.w > 0 && r.h > 0)?;
	Some(Found {
		info: WindowInfo {
			app: program(window)?,
			title,
			width: rect.w,
			dpi,
			resizable,
			dialog: !owner.is_null() || class == "#32770" || extended & WS_EX_DLGMODALFRAME != 0,
		},
		rect,
		has_title_bar,
	})
}

/// Covers a whole monitor and has no title bar.
pub fn is_fullscreen(window: HWND, monitors: &[Monitor]) -> bool {
	styles(window).0 & WS_CAPTION != WS_CAPTION
		&& frame(window).is_some_and(|f| monitors.iter().any(|m| f.contains(&m.bounds)))
}

pub fn is_maximized(window: HWND) -> bool {
	// SAFETY: accepts any handle.
	unsafe { IsZoomed(window) != 0 }
}

pub fn is_minimized(window: HWND) -> bool {
	// SAFETY: accepts any handle.
	unsafe { IsIconic(window) != 0 }
}

pub fn exists(window: HWND) -> bool {
	// SAFETY: accepts any handle.
	unsafe { IsWindow(window) != 0 }
}

pub fn dpi(window: HWND) -> u32 {
	// SAFETY: accepts any handle.
	unsafe { GetDpiForWindow(window) }
}

/// Whether the program gets to its messages right now.
pub fn responds(window: HWND) -> bool {
	const PATIENCE_MS: u32 = 20;
	let flags = SMTO_ABORTIFHUNG | SMTO_BLOCK;
	// SAFETY: WM_NULL does nothing, and accepts any handle.
	unsafe { SendMessageTimeoutW(window, WM_NULL, 0, 0, flags, PATIENCE_MS, ptr::null_mut()) != 0 }
}

pub fn put_behind(window: HWND, other: HWND) {
	let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
	// SAFETY: accepts any handles.
	unsafe { SetWindowPos(window, other, 0, 0, 0, 0, flags) };
}

/// Like `place`, but also for minimized windows, which stay minimized. Waits
/// for those, or it would get lost when memphis exits right after.
pub fn bring_back(window: HWND, target: Rect) {
	if !is_minimized(window) {
		place(window, target);
		return;
	}
	// SAFETY: accepts any handle; `placement` has its size set.
	unsafe {
		let mut placement: WINDOWPLACEMENT = zeroed();
		placement.length = size_of::<WINDOWPLACEMENT>() as u32;
		if GetWindowPlacement(window, &mut placement) == 0 {
			return;
		}
		if !responds(window) {
			placement.flags |= WPF_ASYNCWINDOWPLACEMENT;
		}
		placement.showCmd = SW_SHOWMINNOACTIVE as u32;
		placement.rcNormalPosition = RECT {
			left: target.x,
			top: target.y,
			right: target.right(),
			bottom: target.bottom(),
		};
		SetWindowPlacement(window, &placement);
	}
}

/// Ends the maximized state, without waiting for it.
pub fn unmaximize(window: HWND) {
	// SAFETY: accepts any handle.
	unsafe { ShowWindowAsync(window, SW_SHOWNOACTIVATE) };
}

/// Moves the visible part of a window to `target`. Doesn't wait for it, so a
/// program that hangs holds nothing up.
pub fn place(window: HWND, target: Rect) {
	// SAFETY: these accept any handle, even of windows that are gone.
	unsafe {
		let mut outer: RECT = zeroed();
		let Some(inner) = frame(window) else { return };
		if GetWindowRect(window, &mut outer) == 0 {
			return;
		}
		let outer = rect(&outer);
		SetWindowPos(
			window,
			ptr::null_mut(),
			target.x - (inner.x - outer.x),
			target.y - (inner.y - outer.y),
			target.w + (outer.w - inner.w),
			target.h + (outer.h - inner.h),
			SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
		);
	}
}

pub fn foreground() -> HWND {
	// SAFETY: takes nothing.
	unsafe { GetForegroundWindow() }
}

fn class_name(window: HWND) -> String {
	// SAFETY: writes no more than the length it gets.
	text(|b| unsafe { GetClassNameW(window, b.as_mut_ptr(), b.len() as i32) })
}

/// Also explorer's taskbar, which can keep the keyboard without anyone using it.
pub fn is_desktop(window: HWND) -> bool {
	let taskbar = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
	let class = class_name(window);
	window.is_null()
		|| window == desktop()
		|| class == WALLPAPER
		|| taskbar.contains(&class.as_str())
}

/// Explorer's, or our wallpaper without explorer. Can be null.
fn desktop() -> HWND {
	// SAFETY: takes nothing, and a class name that ends with a zero.
	unsafe {
		let shell = GetShellWindow();
		if !shell.is_null() {
			return shell;
		}
		let class = wide(WALLPAPER);
		FindWindowW(class.as_ptr(), class.as_ptr())
	}
}

/// Gives a window the keyboard, or the desktop if there is none.
pub fn focus(window: Option<HWND>) {
	// SAFETY: these accept any handle; `nothing` is a valid mouse input that
	// moves by zero pixels.
	unsafe {
		let window = window.unwrap_or(desktop());
		if window.is_null() || GetForegroundWindow() == window {
			return;
		}
		if SetForegroundWindow(window) == 0 {
			// Windows only lets the program with the latest input do this.
			let mut nothing: INPUT = zeroed();
			nothing.r#type = INPUT_MOUSE;
			SendInput(1, &nothing, size_of::<INPUT>() as i32);
			SetForegroundWindow(window);
		}
	}
}

pub fn close(window: HWND) {
	// SAFETY: accepts any handle.
	unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
}

pub fn set_border(window: HWND, color: Option<COLORREF>) {
	let color = color.unwrap_or(DWMWA_COLOR_DEFAULT);
	let size = size_of::<COLORREF>() as u32;
	// SAFETY: `color` has the size this attribute expects.
	unsafe {
		DwmSetWindowAttribute(
			window,
			DWMWA_BORDER_COLOR as _,
			(&raw const color).cast(),
			size,
		);
	}
}

pub fn uses_light_theme() -> bool {
	let key = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
	setting(key, "AppsUseLightTheme") != Some(0)
}

/// The scaling of the bar on this monitor.
pub fn bar_dpi(dpi: u32, bounds: &Rect) -> u32 {
	let percent = setting(r"Software\Microsoft\Accessibility", "TextScaleFactor");
	scaled_dpi(dpi, percent.unwrap_or(100), bounds.w)
}

/// A number in the user's part of the registry.
fn setting(key: &str, name: &str) -> Option<u32> {
	let mut value = 0u32;
	let mut size = size_of::<u32>() as u32;
	// SAFETY: both names are NUL-terminated and `value` holds a DWORD.
	let result = unsafe {
		RegGetValueW(
			HKEY_CURRENT_USER,
			wide(key).as_ptr(),
			wide(name).as_ptr(),
			RRF_RT_REG_DWORD,
			ptr::null_mut(),
			(&raw mut value).cast(),
			&mut size,
		)
	};
	(result == 0).then_some(value)
}
