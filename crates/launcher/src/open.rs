//! Starting things, messages and the clipboard.

use std::{env, thread};

use windows::{
	Win32::{
		Foundation::*,
		System::{Com::*, DataExchange::*, Memory::*, Ole::CF_UNICODETEXT},
		UI::{Shell::*, WindowsAndMessaging::*},
	},
	core::{HSTRING, PCWSTR, Result},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
	Normal,
	/// As administrator, after Windows asked.
	Admin,
	/// Shows where it is.
	Folder,
}

/// Something that happens after the panel closed.
pub enum Action {
	/// Starts or opens it like a double click would.
	Start {
		/// For messages.
		name: String,
		file: String,
		args: String,
		admin: bool,
	},
	/// Shows it in its folder.
	Show(String),
	/// With what it is called, for messages.
	Call(&'static str, fn() -> Result<()>),
	/// Does something and tells how it went.
	Tell(fn() -> String),
	/// Closes the window of memphis-wm.exe.
	Close(HWND),
}

impl Action {
	pub fn start(self) {
		match self {
			// SAFETY: accepts any handle.
			Self::Close(window) => unsafe {
				let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
			},
			Self::Tell(act) => in_background(move || Some(act())),
			Self::Call(name, call) => in_background(move || {
				let e = call().err()?;
				Some(format!(
					"{name} didn't work.
{}",
					e.message()
				))
			}),
			Self::Start {
				name,
				file,
				args,
				admin,
			} => in_background(move || {
				let e = start(&file, &args, admin).err()?;
				(e.code() != ERROR_CANCELLED.to_hresult())
					.then(|| format!("Couldn't start {name}.\n{}", e.message()))
			}),
			Self::Show(file) => in_background(move || {
				let e = show(&file).err()?;
				Some(format!("Couldn't show {file}.\n{}", e.message()))
			}),
		}
	}
}

/// Runs on its own thread, since programs can take their time. What comes
/// back is shown as a message.
fn in_background(act: impl FnOnce() -> Option<String> + Send + 'static) {
	thread::spawn(move || {
		// SAFETY: undone below, on the same thread.
		let problem = unsafe {
			let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
			let problem = act();
			CoUninitialize();
			problem
		};
		if let Some(problem) = problem {
			tell(problem);
		}
	});
}

fn start(file: &str, args: &str, admin: bool) -> Result<()> {
	let (file, args) = (HSTRING::from(file), HSTRING::from(args));
	let verb = HSTRING::from("runas");
	// Not memphis' own folder, that would keep updates from replacing it.
	let folder = HSTRING::from(env::var("USERPROFILE").unwrap_or_default());
	let mut info = SHELLEXECUTEINFOW {
		cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
		fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
		lpVerb: if admin {
			PCWSTR(verb.as_ptr())
		} else {
			PCWSTR::null()
		},
		lpFile: PCWSTR(file.as_ptr()),
		lpParameters: PCWSTR(args.as_ptr()),
		lpDirectory: PCWSTR(folder.as_ptr()),
		nShow: SW_SHOWNORMAL.0,
		..Default::default()
	};
	// SAFETY: every string outlives the call.
	unsafe { ShellExecuteExW(&mut info) }
}

fn show(file: &str) -> Result<()> {
	// SAFETY: the list is freed after its last use.
	unsafe {
		let mut item = std::ptr::null_mut();
		SHParseDisplayName(&HSTRING::from(file), None, &mut item, 0, None)?;
		let result = SHOpenFolderAndSelectItems(item, None, 0);
		CoTaskMemFree(Some(item.cast()));
		result
	}
}

/// Lets the program we start come to the front.
pub fn allow_foreground() {
	// SAFETY: always works or fails harmlessly.
	let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Shows a message without waiting for it.
pub fn tell(text: String) {
	thread::spawn(move || {
		let text = HSTRING::from(text);
		let style = MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST;
		// SAFETY: both strings outlive the call.
		unsafe { MessageBoxW(None, &text, windows::core::w!("memphis"), style) };
	});
}

/// Another program may be using the clipboard for a moment.
fn open_clipboard(window: HWND) -> bool {
	(0..10).any(|_| {
		// SAFETY: our own window.
		let opened = unsafe { OpenClipboard(Some(window)) }.is_ok();
		if !opened {
			thread::sleep(std::time::Duration::from_millis(5));
		}
		opened
	})
}

pub fn copy(window: HWND, text: &str) -> bool {
	let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
	if !open_clipboard(window) {
		return false;
	}
	// SAFETY: the memory is as big as the text. Windows owns it once it is on
	// the clipboard.
	unsafe {
		let put = || -> Result<()> {
			EmptyClipboard()?;
			let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
			let target = GlobalLock(memory).cast::<u16>();
			target.copy_from_nonoverlapping(text.as_ptr(), text.len());
			let _ = GlobalUnlock(memory);
			SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0)))?;
			Ok(())
		};
		let result = put();
		let _ = CloseClipboard();
		result.is_ok()
	}
}

pub fn paste(window: HWND) -> Option<String> {
	if !open_clipboard(window) {
		return None;
	}
	// SAFETY: only read while the clipboard is open, and not past its size.
	unsafe {
		let text = GetClipboardData(CF_UNICODETEXT.0.into())
			.ok()
			.and_then(|data| {
				let memory = HGLOBAL(data.0);
				let start = GlobalLock(memory).cast::<u16>();
				if start.is_null() {
					return None;
				}
				let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
				let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
				let text = String::from_utf16_lossy(&units[..end]);
				let _ = GlobalUnlock(memory);
				Some(text)
			});
		let _ = CloseClipboard();
		text
	}
}
