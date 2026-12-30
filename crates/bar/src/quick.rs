//! Opens and closes memphis-quick.exe, which only runs while it is open.

use std::{env, process};

use memphis_core::geometry::Rect;
use windows::Win32::{Foundation::*, System::Power::*, UI::WindowsAndMessaging::*};

/// Between the panel and the bar, and the right ends of both.
const GAP: f32 = 16.0;
const INSET: f32 = 96.0;

#[derive(Default)]
pub struct Quick {
	running: Option<process::Child>,
	/// Once it is there.
	window: Option<HWND>,
	awake: bool,
}

impl Quick {
	pub fn is_open(&self) -> bool {
		self.window.is_some()
	}

	/// `bar` is where the bar is, in pixels, and `top` where its monitor starts.
	pub fn toggle(&mut self, owner: HWND, bar: Rect, top: i32, scale: f32) {
		if let Some(running) = &mut self.running
			&& matches!(running.try_wait(), Ok(None))
		{
			self.close();
			return;
		}
		self.window = None;
		let Ok(exe) = env::current_exe() else {
			return;
		};
		let numbers = [
			process::id() as isize,
			owner.0 as isize,
			(bar.right() - (INSET * scale) as i32) as isize,
			(bar.y - (GAP * scale) as i32) as isize,
			top as isize,
			(scale * 96.0).round() as isize,
			self.awake.into(),
		];
		let mut command = process::Command::new(exe.with_file_name("memphis-quick.exe"));
		command.args(numbers.map(|n| n.to_string()));
		self.running = command.spawn().ok();
		if let Some(running) = &self.running {
			// Only whoever got the click may hand out the keyboard.
			// SAFETY: accepts any process.
			let _ = unsafe { AllowSetForegroundWindow(running.id()) };
		}
	}

	pub fn close(&self) {
		if let Some(window) = self.window {
			// SAFETY: accepts any handle.
			let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
		}
	}

	/// It opened, or closed if there is no window.
	pub fn opened(&mut self, window: HWND) {
		if window.is_invalid() {
			// The process can take a moment longer, that shouldn't keep the
			// next one from opening.
			(self.running, self.window) = (None, None);
			return;
		}
		let mut process = 0;
		// SAFETY: `process` is a local.
		unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
		let ours = self.running.as_ref().is_some_and(|r| r.id() == process);
		self.window = ours.then_some(window);
	}

	/// Ends on its own when we do.
	pub fn stay_awake(&mut self, awake: bool) {
		self.awake = awake;
		let state = match awake {
			true => ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED,
			false => ES_CONTINUOUS,
		};
		// SAFETY: always works.
		unsafe { SetThreadExecutionState(state) };
	}
}
