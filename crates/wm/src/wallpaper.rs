use memphis_core::wallpaper::Wallpaper as Picture;
use windows_sys::Win32::Foundation::{HANDLE, HWND};

use crate::{helper::Helper, shell};

/// memphis-wallpaper.exe. Next to explorer it isn't needed.
pub struct Wallpaper {
	helper: Helper,
	as_shell: bool,
	shown: Option<Picture>,
}

impl Wallpaper {
	pub fn new(window: HWND, as_shell: bool) -> Self {
		Self {
			helper: Helper::new("memphis-wallpaper.exe", None, window),
			as_shell,
			shown: None,
		}
	}

	pub fn configure(&mut self, picture: &Picture) {
		if !self.as_shell || self.shown.as_ref() == Some(picture) {
			return;
		}
		self.shown = Some(picture.clone());
		let _ = self.helper.want(false);
		self.helper.set_argument(picture.text().into());
		if let Err(e) = self.helper.want(true) {
			shell::tell(format!("Couldn't show the wallpaper.\n{e}"));
		}
	}

	pub fn ready(&mut self, window: HWND) {
		self.helper.ready(window);
	}

	/// Signaled when it ended.
	pub fn process(&self) -> Option<HANDLE> {
		self.helper.process()
	}

	/// Without it the screen is just black, so there is nothing to tell.
	pub fn ended(&mut self) {
		self.helper.ended();
	}
}
