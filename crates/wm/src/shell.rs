//! Messages and starting programs. Both can take long, so they get their own
//! threads.

use std::{env, io, ptr, thread};

use memphis_core::command::join_args;
use memphis_win::wide;
use windows_sys::Win32::{
	Foundation::ERROR_CANCELLED,
	System::Com::*,
	UI::{Shell::*, WindowsAndMessaging::*},
};

const TITLE: &str = "memphis";

/// Shows a message, instead of the last one if that is still open.
pub fn tell(text: String) {
	close_message();
	thread::spawn(move || {
		let style = MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST;
		// SAFETY: both strings are NUL-terminated.
		unsafe {
			MessageBoxW(
				ptr::null_mut(),
				wide(&text).as_ptr(),
				wide(TITLE).as_ptr(),
				style,
			)
		};
	});
}

pub fn close_message() {
	// SAFETY: both strings are NUL-terminated.
	unsafe {
		let old = FindWindowW(wide("#32770").as_ptr(), wide(TITLE).as_ptr());
		if !old.is_null() {
			PostMessageW(old, WM_CLOSE, 0, 0);
		}
	}
}

/// Starts a program with its arguments, like Win+R would.
pub fn spawn(command: Vec<String>) {
	let Some((program, args)) = command.split_first() else {
		return;
	};
	let (program, args) = (program.clone(), join_args(args));
	thread::spawn(move || {
		if let Err(e) = start(&program, &args)
			&& e.raw_os_error() != Some(ERROR_CANCELLED as i32)
		{
			tell(format!("Couldn't start {program}.\n{e}"));
		}
	});
}

/// Opens a program or file like a double click would. Can take long.
pub fn start(file: &str, args: &str) -> io::Result<()> {
	let (file, args) = (wide(file), wide(args));
	// Not memphis' own folder, that would keep updates from replacing it.
	let folder = wide(&env::var("USERPROFILE").unwrap_or_default());
	// SAFETY: every string is NUL-terminated and outlives the call.
	unsafe {
		CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
		let mut info = SHELLEXECUTEINFOW {
			cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
			fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
			lpFile: file.as_ptr(),
			lpParameters: args.as_ptr(),
			lpDirectory: folder.as_ptr(),
			nShow: SW_SHOWNORMAL,
			..std::mem::zeroed()
		};
		let result = match ShellExecuteExW(&mut info) {
			0 => Err(io::Error::last_os_error()),
			_ => Ok(()),
		};
		CoUninitialize();
		result
	}
}
