//! Asks explorer for space, for when the bar runs next to the taskbar.

use memphis_core::geometry::Rect;
use windows::Win32::{
	Foundation::{HWND, RECT},
	UI::Shell::*,
};

use crate::APPBAR;

fn data(window: HWND) -> APPBARDATA {
	APPBARDATA {
		cbSize: size_of::<APPBARDATA>() as u32,
		hWnd: window,
		uCallbackMessage: APPBAR,
		uEdge: ABE_BOTTOM,
		..Default::default()
	}
}

/// Takes `tall` pixels at the bottom of a monitor, or above what is there
/// already. Returns the top and bottom of them.
pub fn claim(window: HWND, bounds: Rect, tall: i32) -> (i32, i32) {
	let mut data = data(window);
	data.rc = RECT {
		left: bounds.x,
		top: bounds.bottom() - tall,
		right: bounds.right(),
		bottom: bounds.bottom(),
	};
	// SAFETY: `data` is a local. Asking again for the same window does nothing.
	unsafe {
		SHAppBarMessage(ABM_NEW, &mut data);
		SHAppBarMessage(ABM_QUERYPOS, &mut data);
		data.rc.top = data.rc.bottom - tall;
		SHAppBarMessage(ABM_SETPOS, &mut data);
	}
	(data.rc.top, data.rc.bottom)
}

pub fn release(window: HWND) {
	// SAFETY: the data is a local.
	unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(window)) };
}
