use std::{path::Path, ptr};

use windows::{
	Win32::Storage::FileSystem::*,
	core::{HSTRING, PCWSTR, w},
};

/// What a program calls itself, if it does.
pub fn program_name(path: &Path) -> Option<String> {
	let path = HSTRING::from(path);
	// SAFETY: always works.
	let size = unsafe { GetFileVersionInfoSizeW(&path, None) };
	let mut info = vec![0u8; size as usize];
	// SAFETY: `info` has the size it is told.
	unsafe { GetFileVersionInfoW(&path, None, size, info.as_mut_ptr().cast()) }.ok()?;

	let (languages, _) = value(&info, w!(r"\VarFileInfo\Translation"))?;
	let [language, page] = *languages.as_chunks().0.first_chunk()?;
	let (language, page) = (u16::from_le_bytes(language), u16::from_le_bytes(page));
	let query = HSTRING::from(format!(
		r"\StringFileInfo\{language:04x}{page:04x}\FileDescription"
	));
	let (text, length) = value(&info, PCWSTR(query.as_ptr()))?;
	let units: Vec<u16> = (text.as_chunks().0.iter().take(length))
		.map(|unit| u16::from_le_bytes(*unit))
		.take_while(|unit| *unit != 0)
		.collect();
	let name = String::from_utf16_lossy(&units).trim().to_string();
	(!name.is_empty()).then_some(name)
}

/// Everything in `info` from a value on, and how long that says it is. The
/// length comes from the program's file, so it can be wrong.
fn value(info: &[u8], query: PCWSTR) -> Option<(&[u8], usize)> {
	let (mut start, mut length) = (ptr::null_mut(), 0);
	// SAFETY: `info` is from `GetFileVersionInfoW`, the rest are locals.
	let found = unsafe { VerQueryValueW(info.as_ptr().cast(), query, &mut start, &mut length) };
	let at = start.addr().checked_sub(info.as_ptr().addr())?;
	let rest = info.get(at..).filter(|_| found.as_bool())?;
	Some((rest, length as usize))
}
