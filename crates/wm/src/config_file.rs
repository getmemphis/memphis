use std::{
	env, fs,
	io::{self, Write},
	path::PathBuf,
};

use memphis_core::config::{DEFAULT, upgraded};
use memphis_win::wide;
use windows_sys::Win32::{
	Foundation::{HANDLE, INVALID_HANDLE_VALUE},
	Storage::FileSystem::*,
};

/// `%APPDATA%\memphis\config.kdl`.
pub struct ConfigFile {
	path: PathBuf,
	changed: Option<HANDLE>,
	/// What was read last, to skip saves that change nothing.
	last: Option<String>,
}

impl ConfigFile {
	/// Creates the file with the defaults if there is none. Without a place
	/// for it, memphis simply runs on the defaults. Defaults of an older version
	/// that were never edited are replaced.
	pub fn open() -> Self {
		let folder = PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("memphis");
		let path = folder.join("config.kdl");
		let _ = fs::create_dir_all(&folder);
		if let Ok(mut file) = fs::File::create_new(&path) {
			let _ = file.write_all(DEFAULT.as_bytes());
		} else if let Some(text) = fs::read_to_string(&path).ok().as_deref().and_then(upgraded) {
			// Never half a file, whatever happens.
			let new = folder.join("config.kdl.new");
			let _ = fs::write(&new, text).and_then(|()| fs::rename(&new, &path));
		}
		let filter =
			FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
		// SAFETY: the path is NUL-terminated.
		let changed = unsafe {
			FindFirstChangeNotificationW(wide(&folder.to_string_lossy()).as_ptr(), 0, filter)
		};
		Self {
			path,
			changed: (changed != INVALID_HANDLE_VALUE).then_some(changed),
			last: None,
		}
	}

	/// The text, if it is different from last time. Editors can empty the file
	/// before they write it, so a file that became empty is an error at first,
	/// unless it is the `last_try`.
	pub fn read(&mut self, last_try: bool) -> io::Result<Option<String>> {
		let bytes = fs::read(&self.path)?;
		let text = String::from_utf8_lossy(&bytes).into_owned();
		if text.trim().is_empty() && self.last.is_some() && !last_try {
			return Err(io::ErrorKind::UnexpectedEof.into());
		}
		if self.last.as_ref() == Some(&text) {
			return Ok(None);
		}
		self.last = Some(text.clone());
		Ok(Some(text))
	}

	/// Signaled when something in the folder changes.
	pub fn changed_event(&self) -> Option<HANDLE> {
		self.changed
	}

	/// Has to be called after every signal to get the next one.
	pub fn listen_again(&mut self) {
		if let Some(changed) = self.changed {
			// SAFETY: a handle from FindFirstChangeNotificationW.
			if unsafe { FindNextChangeNotification(changed) } == 0 {
				self.changed = None;
			}
		}
	}
}

impl Drop for ConfigFile {
	fn drop(&mut self) {
		if let Some(changed) = self.changed {
			// SAFETY: closed only here.
			unsafe { FindCloseChangeNotification(changed) };
		}
	}
}
