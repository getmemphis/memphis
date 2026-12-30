use memphis_core::{config::Bind, desktop::Action, geometry::Rect};
use windows_sys::Win32::{
	Foundation::{HANDLE, HWND, RECT},
	Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromRect},
	UI::WindowsAndMessaging::*,
};

use crate::{helper::Helper, shell};

/// Opens or closes the launcher on the monitor in `wparam`.
const OPEN: u32 = WM_APP + 1;

/// memphis-launcher.exe, as long as a shortcut or the bar needs it.
pub struct Launcher {
	helper: Helper,
	/// The shortcut was pressed before it was ready.
	open_on: Option<Rect>,
}

impl Launcher {
	pub fn new(window: HWND) -> Self {
		Self {
			helper: Helper::new("memphis-launcher.exe", None, window),
			open_on: None,
		}
	}

	/// Starts or ends it, if the settings changed.
	pub fn configure(&mut self, binds: &[Bind], bar: bool) {
		let wanted = bar || binds.iter().any(|b| b.action == Action::OpenLauncher);
		// Without one, the first press shows what is wrong.
		let _ = self.helper.want(wanted);
	}

	pub fn open(&mut self, monitor: Rect) {
		if let Err(e) = self.helper.start() {
			return shell::tell(format!("Couldn't start the launcher.\n{e}"));
		}
		let (Some(window), Some(process)) = (self.helper.window(), self.helper.process_id()) else {
			self.open_on = Some(monitor);
			return;
		};
		let area = RECT {
			left: monitor.x,
			top: monitor.y,
			right: monitor.x + monitor.w,
			bottom: monitor.y + monitor.h,
		};
		// Only whoever got the key press may hand out the keyboard.
		// SAFETY: accepts any values.
		unsafe {
			let handle = MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST);
			AllowSetForegroundWindow(process);
			PostMessageW(window, OPEN, handle as usize, 0);
		}
	}

	pub fn ready(&mut self, window: HWND) {
		if self.helper.ready(window)
			&& let Some(monitor) = self.open_on.take()
		{
			self.open(monitor);
		}
	}

	/// Signaled when it ended.
	pub fn process(&self) -> Option<HANDLE> {
		self.helper.process()
	}

	/// If it keeps crashing, the next press starts it.
	pub fn ended(&mut self) {
		self.helper.ended();
	}
}
