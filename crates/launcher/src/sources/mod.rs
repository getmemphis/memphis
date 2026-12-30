//! Where results come from. Everything the launcher can find is a source.

mod power;

use memphis_core::{
	config::LauncherConfig,
	launcher::{Entry, Mode, history::History},
};
use memphis_ui::Image;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::WM_APP};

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
	fn find(&mut self, text: &str, history: &History, now: u64) -> Vec<Entry>;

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

	/// The icons of these entries, as far as they are loaded.
	fn icons(&mut self, _entries: &[Entry]) -> Vec<(String, Image)> {
		Vec::new()
	}
}

pub fn all(_window: HWND, wm: Option<HWND>) -> Vec<Box<dyn Source>> {
	vec![Box::new(power::Power { wm })]
}

/// Commands and power entries aren't kept in the history.
pub fn remembered(id: &str) -> bool {
	["app:", "steam:", "file:"]
		.iter()
		.any(|s| id.starts_with(s))
}
