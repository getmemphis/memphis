//! Text on the clipboard.

use std::{thread, time::Duration};

use windows::{
	Win32::{
		Foundation::*,
		System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT},
	},
	core::Result,
};

/// Another program may be using the clipboard for a moment.
fn open_clipboard(window: HWND) -> bool {
	(0..10).any(|_| {
		// SAFETY: our own window.
		let opened = unsafe { OpenClipboard(Some(window)) }.is_ok();
		if !opened {
			thread::sleep(Duration::from_millis(5));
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
