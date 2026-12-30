//! Small Windows helpers shared by the memphis programs.
#![cfg(windows)]

pub mod registry;
pub mod shell;

use std::ptr;

use windows_sys::Win32::{
	Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
	System::Threading::CreateMutexW,
};

/// UTF-16 with a trailing NUL, as Windows wants its strings.
pub fn wide(s: &str) -> Vec<u16> {
	s.encode_utf16().chain([0]).collect()
}

/// Returns false if another process already claimed `name` in this session.
/// The claim lasts until this process exits.
pub fn claim_single_instance(name: &str) -> bool {
	let name = wide(name);
	// SAFETY: `name` is NUL-terminated and outlives the call. The handle is
	// kept open on purpose.
	unsafe {
		let handle = CreateMutexW(ptr::null(), 0, name.as_ptr());
		!handle.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
	}
}
