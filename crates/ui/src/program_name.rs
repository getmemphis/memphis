use std::path::Path;

use windows::{
	Win32::Storage::FileSystem::*,
	core::{HSTRING, w},
};

/// What a program calls itself, if it does.
pub fn program_name(path: &Path) -> Option<String> {
	let path = HSTRING::from(path);
	let read = || {
		// SAFETY: the pointers `VerQueryValueW` gives are into `info`, with
		// the length it says.
		unsafe {
			let size = GetFileVersionInfoSizeW(&path, None);
			let mut info = vec![0u8; size as usize];
			GetFileVersionInfoW(&path, None, size, info.as_mut_ptr().cast()).ok()?;
			let (mut start, mut length) = (std::ptr::null_mut(), 0);
			let query = w!(r"\VarFileInfo\Translation");
			let found = VerQueryValueW(info.as_ptr().cast(), query, &mut start, &mut length);
			if !found.as_bool() || start.is_null() || length < 4 {
				return None;
			}
			let [language, page] = start.cast::<[u16; 2]>().read_unaligned();
			let query = format!(r"\StringFileInfo\{language:04x}{page:04x}\FileDescription");
			let query = HSTRING::from(query);
			let found = VerQueryValueW(info.as_ptr().cast(), &query, &mut start, &mut length);
			if !found.as_bool() || start.is_null() {
				return None;
			}
			let text = std::slice::from_raw_parts(start.cast::<u16>(), length as usize);
			let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
			Some(String::from_utf16_lossy(&text[..end]).trim().to_string())
		}
	};
	read().filter(|name| !name.is_empty())
}
