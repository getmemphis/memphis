use std::ptr;

use windows::{
	Win32::{Foundation::SYSTEMTIME, Globalization::*, System::SystemInformation::GetLocalTime},
	core::{HSTRING, PCWSTR},
};

pub struct Clock {
	pub time: String,
	pub date: String,
	/// How long both stay right.
	pub next_ms: u32,
}

/// In the format the user picked in Windows.
pub fn now() -> Clock {
	let mut buffer = [0; 80];
	let text = |buffer: &[u16], length: i32| {
		// The length counts the NUL.
		let end = (length.max(1) - 1) as usize;
		String::from_utf16_lossy(&buffer[..end])
	};
	// SAFETY: every call gets the size of its buffer, which outlives it.
	unsafe {
		let now: SYSTEMTIME = GetLocalTime();
		let user = PCWSTR(ptr::null());
		let length = GetTimeFormatEx(
			user,
			TIME_NOSECONDS,
			Some(&now),
			PCWSTR::null(),
			Some(&mut buffer),
		);
		let time = text(&buffer, length);
		let length = GetLocaleInfoEx(user, LOCALE_SMONTHDAY, Some(&mut buffer));
		// The whole name of the month takes too much space.
		let format = text(&buffer, length).replace("MMMM", "MMM");
		let format = HSTRING::from(format);
		let length = GetDateFormatEx(
			user,
			ENUM_DATE_FORMATS_FLAGS(0),
			Some(&now),
			&format,
			Some(&mut buffer),
			None,
		);
		let date = text(&buffer, length);
		let into = u32::from(now.wSecond) * 1000 + u32::from(now.wMilliseconds);
		Clock {
			time,
			date,
			next_ms: 60_000u32.saturating_sub(into) + 20,
		}
	}
}

/// `C:\\some\\Program.exe` is called `Program`.
pub fn file_name(path: &str) -> &str {
	let name = path.rsplit('\\').next().unwrap_or(path);
	name.rsplit_once('.').map_or(name, |(name, _)| name)
}
