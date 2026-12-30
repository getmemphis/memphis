//! memphis-setup.exe: installs memphis. A copy of it is uninstall.exe.
#![cfg(windows)]
#![windows_subsystem = "windows"]

mod app;
mod draw;
mod point;
mod system;
mod work;

use std::{
	cell::RefCell,
	env, fs, io,
	path::{Path, PathBuf},
	process::{self, Command, ExitCode},
};

use memphis_ui::{Panel, access};
use memphis_win::claim_single_instance;
use windows::{
	Win32::{
		Foundation::*,
		Graphics::Gdi::ScreenToClient,
		System::Com::*,
		UI::{
			Accessibility::UiaRootObjectId, Controls::WM_MOUSELEAVE, HiDpi::*,
			Input::KeyboardAndMouse::*, WindowsAndMessaging::*,
		},
	},
	core::Result,
};

use app::{App, Then};
use work::Problem;

/// A `Box<String>` is in `lparam` and the bits of the progress in `wparam`.
const REPORT: u32 = WM_APP + 1;
/// A `Box<Result<(), Problem>>` is in `lparam`.
const ENDED: u32 = WM_APP + 2;
const TIMER: usize = 1;

const UNINSTALL: &str = "--uninstall";
const COPY: &str = "memphis-uninstall-";

thread_local! {
	static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn main() -> ExitCode {
	let args: Vec<_> = env::args_os().skip(1).collect();
	let first = args.first().map(|a| a.to_string_lossy().into_owned());
	let folder = match first.as_deref() {
		Some(point::MAKE) => return ExitCode::from(point::run(false) as u8),
		Some(point::TURN_ON) => return ExitCode::from(point::run(true) as u8),
		Some(UNINSTALL) => args.get(1).map(PathBuf::from),
		_ => {
			let exe = env::current_exe().unwrap_or_default();
			if exe
				.file_stem()
				.is_some_and(|n| n.eq_ignore_ascii_case("uninstall"))
			{
				return match uninstall_from_copy(&exe) {
					Ok(()) => ExitCode::SUCCESS,
					Err(_) => ExitCode::FAILURE,
				};
			}
			None
		}
	};
	if !claim_single_instance("Local\\memphis-setup") {
		return ExitCode::SUCCESS;
	}
	match run(folder) {
		Ok(()) => ExitCode::SUCCESS,
		Err(_) => ExitCode::FAILURE,
	}
}

/// A running program can't delete itself, so a copy deletes the folder.
/// The next one cleans up after it.
fn uninstall_from_copy(exe: &Path) -> io::Result<()> {
	let temp = env::temp_dir();
	for entry in fs::read_dir(&temp)?.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		if name.starts_with(COPY) && name.ends_with(".exe") {
			let _ = fs::remove_file(entry.path());
		}
	}
	let copy = temp.join(format!("{COPY}{}.exe", process::id()));
	fs::copy(exe, &copy)?;
	let folder = exe.parent().unwrap_or(exe);
	// A folder that a program works in can't be deleted either.
	let mut command = Command::new(copy);
	command.arg(UNINSTALL).arg(folder).current_dir(temp);
	command.spawn().map(|_| ())
}

fn run(remove: Option<PathBuf>) -> Result<()> {
	// SAFETY: plain Win32 calls on one thread.
	unsafe {
		SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
		CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
		let title = if remove.is_some() {
			"Uninstall memphis"
		} else {
			"memphis setup"
		};
		let panel = Panel::new("memphis-setup", title, Some(on_message))?;
		APP.set(Some(App::new(panel, remove)));
		with_app(|app| app.open());
		let mut message = MSG::default();
		while GetMessageW(&mut message, None, 0, 0).as_bool() {
			let _ = TranslateMessage(&message);
			DispatchMessageW(&message);
		}
		// Before main ends: afterwards Windows takes away the libraries that
		// are needed for this.
		if let Some(app) = APP.take() {
			let window = app.window();
			drop(app);
			let _ = DestroyWindow(window);
		}
		CoUninitialize();
		Ok(())
	}
}

/// None while the app is busy: what Windows says then comes from something the
/// app is doing itself.
fn with_app<T>(act: impl FnOnce(&mut App) -> T) -> Option<T> {
	APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(act))
}

fn follow(window: HWND, then: Option<Then>) {
	match then {
		None | Some(Then::Stay) => (),
		// SAFETY: ends the message loop of this thread.
		Some(Then::End) => unsafe { PostQuitMessage(0) },
		// SAFETY: our own window.
		Some(Then::Minimize) => unsafe {
			let _ = ShowWindow(window, SW_MINIMIZE);
		},
		Some(Then::ChooseFolder) => {
			if let Some(folder) = system::choose_folder(window) {
				with_app(|app| app.folder_chosen(folder));
			}
		}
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
		WM_NCHITTEST => {
			let mut at = POINT { x, y };
			// SAFETY: writes to a local.
			let _ = unsafe { ScreenToClient(window, &mut at) };
			let title = with_app(|app| app.is_title_bar(at.x, at.y)) == Some(true);
			return LRESULT(if title { HTCAPTION } else { HTCLIENT } as isize);
		}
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
			with_app(|app| app.mouse_down(x, y));
		}
		WM_LBUTTONUP => follow(window, with_app(|app| app.mouse_up(x, y))),
		WM_MOUSEWHEEL => {
			with_app(|app| app.wheel((wparam.0 >> 16) as i16));
		}
		WM_KEYDOWN => {
			// SAFETY: always works.
			let back = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
			let key = VIRTUAL_KEY(wparam.0 as u16);
			follow(window, with_app(|app| app.key(key, back)));
		}
		access::PRESSED => follow(window, with_app(|app| app.pressed(wparam.0))),
		WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
			return access::provide(window, wparam, lparam);
		}
		WM_CLOSE => follow(window, with_app(|app| app.leave())),
		REPORT => {
			// SAFETY: made for this message, which only comes from our thread.
			let text = unsafe { Box::from_raw(lparam.0 as *mut String) };
			with_app(|app| app.report(*text, f32::from_bits(wparam.0 as u32)));
		}
		// It mustn't get lost, so it waits until the app has time.
		ENDED if with_app(|_| ()).is_none() => {
			// SAFETY: our own window, and the box stays as it is.
			let _ = unsafe { PostMessageW(Some(window), message, wparam, lparam) };
		}
		ENDED => {
			// SAFETY: made for this message, which only comes from our thread.
			let result =
				unsafe { Box::from_raw(lparam.0 as *mut std::result::Result<(), Problem>) };
			follow(window, with_app(|app| app.ended(*result)));
		}
		WM_TIMER => {
			with_app(|app| app.tick());
		}
		WM_DPICHANGED => {
			// SAFETY: Windows passes a rectangle.
			let place = unsafe { *(lparam.0 as *const RECT) };
			with_app(|app| app.dpi_changed(wparam.0 as u32 & 0xffff, place));
		}
		WM_SIZE | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
			with_app(|app| app.draw());
			// SAFETY: passes on what Windows gave us.
			return unsafe { DefWindowProcW(window, message, wparam, lparam) };
		}
		// SAFETY: passes on what Windows gave us.
		_ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
	}
	LRESULT(0)
}
