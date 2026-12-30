//! Where results come from. Everything the launcher can find is a source.

mod apps;
mod power;

use memphis_core::{
	config::LauncherConfig,
	launcher::{Entry, Mode, finder::Finder},
};
use windows::Win32::{
	Foundation::*,
	UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

use crate::open::{Action, How};

/// Posted to the window when a source has something new.
pub const CHANGED: u32 = WM_APP + 3;

pub trait Source {
	fn mode(&self) -> Mode;

	/// The panel opens. Looks for new things in the background.
	fn refresh(&mut self, _config: &LauncherConfig) {}

	/// The panel closed. Frees what isn't needed to open it again.
	fn close(&mut self) {}

	/// What fits, as far as it is known. Has to be quick: whatever takes time
	/// happens on another thread that posts `CHANGED`, and this is asked again.
	fn find(&mut self, finder: &Finder) -> Vec<Entry>;

	/// None if it isn't an entry of this source.
	fn open(&self, id: &str, how: How) -> Option<Action>;

	/// Still looking.
	fn busy(&self) -> bool {
		false
	}

	/// Something to know about the results.
	fn hint(&self) -> Option<String> {
		None
	}
}

pub fn all(window: HWND, wm: Option<HWND>) -> Vec<Box<dyn Source>> {
	vec![
		Box::new(apps::Apps::new(window)),
		Box::new(power::Power { wm }),
	]
}

/// Tells the window that there is something new.
fn changed(window: isize) {
	let window = HWND(window as *mut _);
	// SAFETY: accepts any handle.
	let _ = unsafe { PostMessageW(Some(window), CHANGED, WPARAM(0), LPARAM(0)) };
}

/// Commands and power entries aren't kept in the history.
pub fn remembered(id: &str) -> bool {
	["app:", "steam:", "file:"]
		.iter()
		.any(|s| id.starts_with(s))
}
