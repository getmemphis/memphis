//! Where results come from. Everything the launcher can find is a source.

mod apps;
mod files;
mod power;
mod run;
mod steam;

use std::{
	sync::{
		Arc, Mutex, MutexGuard,
		atomic::{AtomicBool, Ordering},
	},
	thread,
};

use memphis_core::{
	config::LauncherConfig,
	launcher::{Entry, Mode, finder::Finder, history::History},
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

	/// The panel is open now.
	fn opened(&mut self, _config: &LauncherConfig, _history: &History) {}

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
		// Before the apps, it knows more about games that are in both.
		Box::new(steam::Steam::new(window)),
		Box::new(apps::Apps::new(window)),
		Box::new(files::Documents::new(window)),
		Box::new(run::Run::new(window)),
		Box::new(power::Power::new(wm)),
	]
}

/// A list that is read on another thread, and stays until the next one.
struct Listed<T> {
	window: isize,
	all: Arc<Mutex<Vec<T>>>,
	reading: Arc<AtomicBool>,
}

impl<T: PartialEq + Send + 'static> Listed<T> {
	fn new(window: HWND) -> Self {
		Self {
			window: window.0 as isize,
			all: Arc::default(),
			reading: Arc::default(),
		}
	}

	/// Without a new list the old one stays.
	fn read(&self, read: impl FnOnce() -> Option<Vec<T>> + Send + 'static) {
		if self.reading.swap(true, Ordering::Relaxed) {
			return;
		}
		let (window, all) = (self.window, self.all.clone());
		let reading = self.reading.clone();
		thread::spawn(move || {
			let new = read();
			let mut all = all.lock().unwrap();
			reading.store(false, Ordering::Relaxed);
			if let Some(new) = new
				&& *all != new
			{
				*all = new;
				drop(all);
				changed(window);
			}
		});
	}

	fn get(&self) -> MutexGuard<'_, Vec<T>> {
		self.all.lock().unwrap()
	}

	/// The first list isn't there yet.
	fn is_missing(&self) -> bool {
		self.reading.load(Ordering::Relaxed) && self.get().is_empty()
	}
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
