use std::{
	env,
	os::windows::io::AsRawHandle,
	process::{self, Child, Command},
	time::Instant,
};

use memphis_core::{config::Bind, crash::CrashCounter, desktop::Action, geometry::Rect};
use memphis_win::shell::shutting_down;
use windows_sys::Win32::{
	Foundation::{HANDLE, HWND, RECT},
	Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromRect},
	UI::WindowsAndMessaging::*,
};

use crate::{shell, windows};

/// Opens or closes the launcher on the monitor in `wparam`.
const OPEN: u32 = WM_APP + 1;
/// From the launcher: its window, in `wparam`, listens now.
pub const WM_READY: u32 = WM_APP + 2;

/// memphis-launcher.exe, as long as a shortcut needs it.
pub struct Launcher {
	/// Our own window.
	window: HWND,
	wanted: bool,
	running: Option<Running>,
	/// The shortcut was pressed before it was ready.
	open_on: Option<Rect>,
	crashes: CrashCounter,
	since: Instant,
}

struct Running {
	process: Child,
	window: Option<HWND>,
}

impl Launcher {
	pub fn new(window: HWND) -> Self {
		Self {
			window,
			wanted: false,
			running: None,
			open_on: None,
			crashes: CrashCounter::new(),
			since: Instant::now(),
		}
	}

	/// Starts or ends it, if the shortcuts changed.
	pub fn configure(&mut self, binds: &[Bind]) {
		self.wanted = binds.iter().any(|b| b.action == Action::OpenLauncher);
		if self.wanted {
			// Without one, the first press shows what is wrong.
			let _ = self.start();
		} else if let Some(mut running) = self.running.take() {
			match running.window {
				Some(window) => windows::close(window),
				None => drop(running.process.kill()),
			}
		}
	}

	fn start(&mut self) -> std::io::Result<()> {
		if self.running.is_some() {
			return Ok(());
		}
		let exe = env::current_exe()?.with_file_name("memphis-launcher.exe");
		let mut command = Command::new(exe);
		command
			.arg(process::id().to_string())
			.arg((self.window as isize).to_string());
		if let Some(home) = env::var_os("USERPROFILE") {
			// Not memphis' own folder, that would keep updates from replacing it.
			command.current_dir(home);
		}
		self.running = Some(Running {
			process: command.spawn()?,
			window: None,
		});
		Ok(())
	}

	pub fn open(&mut self, monitor: Rect) {
		if let Err(e) = self.start() {
			return shell::tell(format!("Couldn't start the launcher.\n{e}"));
		}
		let Some(running) = &self.running else { return };
		match running.window {
			Some(window) => {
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
					AllowSetForegroundWindow(running.process.id());
					PostMessageW(window, OPEN, handle as usize, 0);
				}
			}
			None => self.open_on = Some(monitor),
		}
	}

	pub fn ready(&mut self, window: HWND) {
		let mut process = 0;
		// SAFETY: `process` is a local.
		unsafe { GetWindowThreadProcessId(window, &mut process) };
		if let Some(running) = &mut self.running
			&& running.process.id() == process
		{
			running.window = Some(window);
			if let Some(monitor) = self.open_on.take() {
				self.open(monitor);
			}
		}
	}

	/// Signaled when it ended.
	pub fn process(&self) -> Option<HANDLE> {
		Some(self.running.as_ref()?.process.as_raw_handle())
	}

	/// Starts it again, unless it keeps crashing. Then the next press does.
	pub fn ended(&mut self) {
		self.running = None;
		// At a shutdown the next press starts it, if there is one.
		if self.wanted && !shutting_down() && !self.crashes.record(self.since.elapsed()) {
			let _ = self.start();
		}
	}
}
