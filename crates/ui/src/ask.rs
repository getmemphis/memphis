//! Asks programs whether they can end. Windows does that itself, but as soon
//! as another program is the shell it doesn't wait for the answers.

use windows::{
	Win32::{Foundation::*, UI::WindowsAndMessaging::*},
	core::{BOOL, HSTRING, w},
};

const ENDSESSION_LOGOFF: isize = 0x8000_0000;
/// Only counts for programs that hang. The others may ask to save first.
const TIMEOUT_MS: u32 = 5000;

/// Whether everything can end, or the user doesn't mind.
pub fn may_end(sign_out: bool) -> bool {
	let details = LPARAM(if sign_out { ENDSESSION_LOGOFF } else { 0 });
	let windows = visible_windows();
	let (mut ready, mut waiting) = (Vec::new(), Vec::new());
	for window in windows {
		match ask(window, details) {
			Some(true) => ready.push(window),
			Some(false) => waiting.push(title(window)),
			// It hangs, is gone or runs as admin.
			None => (),
		}
	}
	if waiting.is_empty() || confirm(&waiting) {
		return true;
	}
	for window in ready {
		// SAFETY: accepts any handle. Tells it that nothing ends after all.
		let _ = unsafe { PostMessageW(Some(window), WM_ENDSESSION, WPARAM(0), details) };
	}
	false
}

fn visible_windows() -> Vec<HWND> {
	unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
		// SAFETY: `list` is the one below, which outlives the enumeration.
		unsafe {
			if IsWindowVisible(window).as_bool() {
				(*(list.0 as *mut Vec<HWND>)).push(window);
			}
		}
		true.into()
	}
	let mut windows = Vec::new();
	// SAFETY: `add` gets a pointer to `windows` and nothing else uses it.
	let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut windows as isize)) };
	windows
}

fn ask(window: HWND, details: LPARAM) -> Option<bool> {
	let mut answer = 0;
	// SAFETY: accepts any handle, and `answer` is a local.
	let result = unsafe {
		SendMessageTimeoutW(
			window,
			WM_QUERYENDSESSION,
			WPARAM(0),
			details,
			SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG,
			TIMEOUT_MS,
			Some(&mut answer),
		)
	};
	(result.0 != 0).then_some(answer != 0)
}

fn title(window: HWND) -> String {
	let mut text = [0u16; 200];
	// SAFETY: accepts any handle.
	let len = unsafe { GetWindowTextW(window, &mut text) };
	String::from_utf16_lossy(&text[..len as usize])
}

fn confirm(waiting: &[String]) -> bool {
	let text = HSTRING::from(format!(
		"Something isn't saved yet in:\n{}\n\nClose everything anyway?",
		waiting.join("\n")
	));
	let style = MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST;
	// SAFETY: both strings outlive the call.
	unsafe { MessageBoxW(None, &text, w!("memphis"), style) == IDYES }
}
