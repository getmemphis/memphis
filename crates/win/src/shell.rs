//! The `Shell` setting of this account, and the Windows desktop.

use std::{
	env, io,
	path::PathBuf,
	process::Command,
	ptr, thread,
	time::{Duration, Instant},
};

use windows_sys::Win32::{
	Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WAIT_OBJECT_0, WIN32_ERROR},
	System::{
		Registry::{
			HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
			RegSetKeyValueW,
		},
		Shutdown::{
			EWX_LOGOFF, ExitWindowsEx, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER,
		},
		Threading::{
			CreateEventW, EVENT_MODIFY_STATE, OpenEventW, OpenProcess, PROCESS_SYNCHRONIZE,
			SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForSingleObject,
		},
	},
	UI::WindowsAndMessaging::{FindWindowW, GetSystemMetrics, SM_SHUTTINGDOWN},
};

use crate::wide;

const KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
const VALUE: &str = "Shell";

/// Set once the autostart apps were started.
const AUTOSTARTED: &str = "Local\\memphis-autostarted";

const EXPLORER_TRIES: usize = 2;
const EXPLORER_TIME: Duration = Duration::from_secs(15);

/// None if this account uses the shell of the computer, which is explorer.
pub fn read() -> Option<String> {
	let (key, value) = (wide(KEY), wide(VALUE));
	let mut text = vec![0u16; 2048];
	let mut size = size_of_val(&text[..]) as u32;
	// SAFETY: both names are NUL-terminated and `size` is that of `text`.
	let result = unsafe {
		RegGetValueW(
			HKEY_CURRENT_USER,
			key.as_ptr(),
			value.as_ptr(),
			RRF_RT_REG_SZ,
			ptr::null_mut(),
			text.as_mut_ptr().cast(),
			&mut size,
		)
	};
	let end = text.iter().position(|c| *c == 0)?;
	(result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..end]))
}

/// Used from the next sign-in on.
pub fn write(command_line: &str) -> io::Result<()> {
	let (key, value, data) = (wide(KEY), wide(VALUE), wide(command_line));
	// SAFETY: every string is NUL-terminated, and the size is that of `data`.
	check(unsafe {
		RegSetKeyValueW(
			HKEY_CURRENT_USER,
			key.as_ptr(),
			value.as_ptr(),
			REG_SZ,
			data.as_ptr().cast(),
			size_of_val(&data[..]) as u32,
		)
	})
}

/// Fine if there is none.
pub fn remove() -> io::Result<()> {
	let (key, value) = (wide(KEY), wide(VALUE));
	// SAFETY: both names are NUL-terminated.
	match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) } {
		ERROR_FILE_NOT_FOUND => Ok(()),
		result => check(result),
	}
}

fn check(result: WIN32_ERROR) -> io::Result<()> {
	match result {
		ERROR_SUCCESS => Ok(()),
		e => Err(io::Error::from_raw_os_error(e as i32)),
	}
}

/// Lets the window managers of this process agree on who starts the autostart
/// apps. One can crash before it gets to that.
pub fn prepare_autostart() {
	// SAFETY: the name is NUL-terminated. The handle is kept open on purpose.
	unsafe { CreateEventW(ptr::null(), 1, 0, wide(AUTOSTARTED).as_ptr()) };
}

/// Whether nobody started the autostart apps since `prepare_autostart`. Only
/// the first call says so.
pub fn claim_autostart() -> bool {
	let access = EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE;
	// SAFETY: the name is NUL-terminated, and the handle is closed only here.
	unsafe {
		let event = OpenEventW(access, 0, wide(AUTOSTARTED).as_ptr());
		if event.is_null() {
			return true;
		}
		let first = WaitForSingleObject(event, 0) != WAIT_OBJECT_0;
		SetEvent(event);
		CloseHandle(event);
		first
	}
}

/// memphis.exe, from a program in `versions\x.y.z`.
pub fn memphis_exe() -> Option<PathBuf> {
	Some(
		env::current_exe()
			.ok()?
			.ancestors()
			.nth(3)?
			.join("memphis.exe"),
	)
}

pub fn taskbar_is_open() -> bool {
	// SAFETY: the name is NUL-terminated.
	unsafe { !FindWindowW(wide("Shell_TrayWnd").as_ptr(), ptr::null()).is_null() }
}

/// Opens the Windows desktop if it isn't there, and waits for it.
pub fn open_explorer() -> bool {
	if taskbar_is_open() {
		return true;
	}
	let folder = env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
	let folder = PathBuf::from(folder);
	let exe = folder.join("explorer.exe");
	(0..EXPLORER_TRIES).any(|_| {
		if Command::new(&exe).current_dir(&folder).spawn().is_err() {
			return false;
		}
		let started = Instant::now();
		while started.elapsed() < EXPLORER_TIME {
			thread::sleep(Duration::from_millis(200));
			if taskbar_is_open() {
				return true;
			}
		}
		false
	})
}

/// Asks programs to close first, like the Start menu does.
pub fn sign_out() -> io::Result<()> {
	let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
	// SAFETY: takes no pointers.
	match unsafe { ExitWindowsEx(EWX_LOGOFF, reason) } {
		0 => Err(io::Error::last_os_error()),
		_ => Ok(()),
	}
}

/// Someone signs out, restarts or shuts down, and didn't cancel that yet.
pub fn shutting_down() -> bool {
	// SAFETY: takes no pointers.
	unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Waits for a process to end. Fine if it is gone already.
pub fn wait_for(process: u32, timeout: Duration) {
	// SAFETY: accepts any id, and the handle is closed only here.
	unsafe {
		let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, process);
		if !handle.is_null() {
			WaitForSingleObject(handle, timeout.as_millis() as u32);
			CloseHandle(handle);
		}
	}
}
