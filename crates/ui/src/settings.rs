//! What the user chose in Windows' settings.

use std::ffi::c_void;

use memphis_core::theme::{DARK, LIGHT, Theme};
use windows::{
	Win32::{
		Foundation::ERROR_SUCCESS,
		Graphics::Gdi::*,
		System::Registry::*,
		UI::{Accessibility::*, WindowsAndMessaging::*},
	},
	core::{PCWSTR, w},
};

/// Light, dark or the colors of a contrast theme.
pub fn theme() -> Theme {
	let mut contrast = HIGHCONTRASTW {
		cbSize: size_of::<HIGHCONTRASTW>() as u32,
		..Default::default()
	};
	// SAFETY: `contrast` is as big as it says.
	let known = unsafe {
		SystemParametersInfoW(
			SPI_GETHIGHCONTRAST,
			contrast.cbSize,
			Some((&raw mut contrast).cast::<c_void>()),
			SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
		)
	};
	if known.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON) {
		return contrast_theme();
	}
	let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
	match number(key, w!("AppsUseLightTheme")) {
		Some(0) => DARK,
		_ => LIGHT,
	}
}

/// How much bigger text should be, 1 to 2.25.
pub fn text_scale() -> f32 {
	let key = w!("Software\\Microsoft\\Accessibility");
	let percent = number(key, w!("TextScaleFactor")).unwrap_or(100);
	percent.clamp(100, 225) as f32 / 100.0
}

fn contrast_theme() -> Theme {
	let color = |index| {
		// SAFETY: always works.
		let c = unsafe { GetSysColor(index) };
		// Windows stores them as 0xBBGGRR.
		(c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff
	};
	let (back, text) = (color(COLOR_WINDOW), color(COLOR_WINDOWTEXT));
	let (action, on_action) = (color(COLOR_HIGHLIGHT), color(COLOR_HIGHLIGHTTEXT));
	Theme {
		window: back,
		card: back,
		text,
		text_muted: text,
		outline: text,
		action,
		on_action,
		accent: text,
		focus: action,
		danger: text,
		on_danger: back,
		line: text,
		active: back,
		border: text,
		mark: text,
		mark_on_action: on_action,
		plain_icons: true,
	}
}

fn number(key: PCWSTR, name: PCWSTR) -> Option<u32> {
	let mut value = 0u32;
	let mut size = size_of::<u32>() as u32;
	// SAFETY: `value` is as big as `size` says.
	let result = unsafe {
		RegGetValueW(
			HKEY_CURRENT_USER,
			key,
			name,
			RRF_RT_REG_DWORD,
			None,
			Some((&raw mut value).cast()),
			Some(&mut size),
		)
	};
	(result == ERROR_SUCCESS).then_some(value)
}
