use std::ptr;

use memphis_core::{
	bar::{Command, HEIGHT, MARGIN, State},
	geometry::Rect,
};
use windows_sys::Win32::{
	Foundation::{HANDLE, HWND, LPARAM},
	System::DataExchange::COPYDATASTRUCT,
	UI::WindowsAndMessaging::*,
};

use crate::{helper::Helper, shell, windows};

/// Marks our own texts in WM_COPYDATA, in both directions.
const TEXT: usize = 0x6d62;
/// Gives the bar on the monitor in `lparam` the keyboard.
const FOCUS: u32 = WM_APP + 6;
/// The same for quick settings.
const QUICK: u32 = WM_APP + 7;
/// The bar only takes a moment, unless something is wrong with it.
const PATIENCE_MS: u32 = 200;

/// memphis-bar.exe, and the space it takes on every monitor.
pub struct Bar {
	helper: Helper,
	/// Windows' taskbar isn't there to look after the space.
	as_shell: bool,
	shown: bool,
	/// What the bar knows.
	sent: Option<State>,
}

/// Something to tell the bar.
pub struct Message {
	to: HWND,
	from: HWND,
	text: String,
}

impl Bar {
	pub fn new(window: HWND, as_shell: bool) -> Self {
		let argument = as_shell.then_some("--shell");
		Self {
			helper: Helper::new("memphis-bar.exe", argument, window),
			as_shell,
			shown: false,
			sent: None,
		}
	}

	pub fn as_shell(&self) -> bool {
		self.as_shell
	}

	pub fn configure(&mut self, shown: bool) {
		if shown == self.shown {
			return;
		}
		self.shown = shown;
		if let Err(e) = self.helper.want(shown) {
			self.shown = false;
			shell::tell(format!("Couldn't start the bar.\n{e}"));
		}
		self.sent = None;
		self.reserve();
	}

	/// Keeps other windows off the bar, or gives the space back. Next to
	/// explorer the bar does that itself. The monitors have to be read again
	/// afterwards.
	pub fn reserve(&self) {
		if !self.as_shell {
			return;
		}
		for monitor in windows::monitors() {
			let taken = match self.shown {
				true => {
					(HEIGHT + MARGIN) * windows::bar_dpi(monitor.dpi, &monitor.bounds) as i32 / 96
				}
				false => 0,
			};
			let work = Rect {
				h: monitor.bounds.h - taken,
				..monitor.bounds
			};
			if work != monitor.work {
				windows::set_work_area(work);
			}
		}
	}

	pub fn ready(&mut self, window: HWND) {
		if self.helper.ready(window) {
			self.sent = None;
		}
	}

	/// Signaled when it ended.
	pub fn process(&self) -> Option<HANDLE> {
		self.helper.process()
	}

	pub fn ended(&mut self) {
		self.sent = None;
		if self.shown && !self.helper.ended() && !memphis_win::shell::shutting_down() {
			self.shown = false;
			self.reserve();
			shell::tell("The bar keeps crashing, so memphis goes on without it. Restart memphis to get it back.".into());
		}
	}

	/// Gives it the keyboard on the monitor with this id.
	pub fn focus(&self, monitor: isize) {
		self.post(FOCUS, monitor);
	}

	/// Opens quick settings there, or closes it.
	pub fn open_quick_settings(&self, monitor: isize) {
		self.post(QUICK, monitor);
	}

	fn post(&self, message: u32, monitor: isize) {
		if let (Some(window), Some(process)) = (self.helper.window(), self.helper.process_id()) {
			// Only whoever got the key press may hand out the keyboard.
			// SAFETY: accepts any values.
			unsafe {
				AllowSetForegroundWindow(process);
				PostMessageW(window, message, 0, monitor);
			}
		}
	}

	/// Returns what to send if the bar doesn't know this yet.
	pub fn update(&mut self, owner: HWND, state: State) -> Option<Message> {
		let to = self.helper.window()?;
		if self.sent.as_ref() == Some(&state) {
			return None;
		}
		let text = state.encode();
		self.sent = Some(state);
		Some(Message {
			to,
			from: owner,
			text,
		})
	}

	/// The last message didn't get through.
	pub fn forget_sent(&mut self) {
		self.sent = None;
	}

	/// What was clicked, if this really comes from the bar.
	pub fn command(&self, from: HWND, text: &str) -> Option<Command> {
		(self.helper.window() == Some(from)).then(|| Command::decode(text))?
	}
}

impl Message {
	/// Waits for the bar, which may ask something of us meanwhile. Returns
	/// whether it got through.
	pub fn send(&self) -> bool {
		let data = COPYDATASTRUCT {
			dwData: TEXT,
			cbData: self.text.len() as u32,
			lpData: self.text.as_ptr().cast_mut().cast(),
		};
		// SAFETY: `data` and the text outlive the call, which doesn't change them.
		unsafe {
			SendMessageTimeoutW(
				self.to,
				WM_COPYDATA,
				self.from as usize,
				&raw const data as LPARAM,
				SMTO_ABORTIFHUNG,
				PATIENCE_MS,
				ptr::null_mut(),
			) != 0
		}
	}
}

/// The text in a WM_COPYDATA, if it is one of ours.
///
/// # Safety
/// `lparam` has to come from such a message, and only lasts as long as it.
pub unsafe fn text<'a>(lparam: LPARAM) -> Option<&'a str> {
	// SAFETY: Windows copied both into our process.
	unsafe {
		let data = (lparam as *const COPYDATASTRUCT).as_ref()?;
		if data.dwData != TEXT || data.lpData.is_null() {
			return None;
		}
		let bytes = std::slice::from_raw_parts(data.lpData.cast(), data.cbData as usize);
		std::str::from_utf8(bytes).ok()
	}
}
