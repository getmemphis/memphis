//! Programs that belong to memphis-wm.exe. They start and end with it, and get
//! started again after a crash.

use std::{
	env, io,
	os::windows::io::AsRawHandle,
	process::{self, Child, Command},
	time::Instant,
};

use memphis_core::crash::CrashCounter;
use memphis_win::shell::shutting_down;
use windows_sys::Win32::{
	Foundation::{HANDLE, HWND},
	UI::WindowsAndMessaging::GetWindowThreadProcessId,
};

use crate::windows;

pub struct Helper {
	exe: &'static str,
	/// After the arguments every helper gets.
	argument: Option<String>,
	/// Our own window.
	owner: HWND,
	wanted: bool,
	running: Option<Running>,
	crashes: CrashCounter,
	since: Instant,
}

struct Running {
	process: Child,
	window: Option<HWND>,
}

impl Helper {
	pub fn new(exe: &'static str, argument: Option<&str>, owner: HWND) -> Self {
		Self {
			exe,
			argument: argument.map(Into::into),
			owner,
			wanted: false,
			running: None,
			crashes: CrashCounter::new(),
			since: Instant::now(),
		}
	}

	/// For the next start.
	pub fn set_argument(&mut self, argument: String) {
		self.argument = Some(argument);
	}

	/// Starts or ends it.
	pub fn want(&mut self, wanted: bool) -> io::Result<()> {
		self.wanted = wanted;
		if wanted {
			return self.start();
		}
		if let Some(mut running) = self.running.take() {
			match running.window {
				Some(window) => windows::close(window),
				None => drop(running.process.kill()),
			}
		}
		Ok(())
	}

	pub fn start(&mut self) -> io::Result<()> {
		if self.running.is_some() {
			return Ok(());
		}
		let exe = env::current_exe()?.with_file_name(self.exe);
		let mut command = Command::new(exe);
		command
			.arg(process::id().to_string())
			.arg((self.owner as isize).to_string())
			.args(&self.argument);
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

	/// Remembers its window, if it is one of its own.
	pub fn ready(&mut self, window: HWND) -> bool {
		let mut process = 0;
		// SAFETY: `process` is a local.
		unsafe { GetWindowThreadProcessId(window, &mut process) };
		match &mut self.running {
			Some(running) if running.process.id() == process => {
				running.window = Some(window);
				true
			}
			_ => false,
		}
	}

	/// Where it listens, once it does.
	pub fn window(&self) -> Option<HWND> {
		self.running.as_ref()?.window
	}

	pub fn process_id(&self) -> Option<u32> {
		Some(self.running.as_ref()?.process.id())
	}

	/// Signaled when it ended.
	pub fn process(&self) -> Option<HANDLE> {
		Some(self.running.as_ref()?.process.as_raw_handle())
	}

	/// Starts it again, unless it keeps crashing. Returns whether it runs.
	pub fn ended(&mut self) -> bool {
		self.running = None;
		self.wanted
			&& !shutting_down()
			&& !self.crashes.record(self.since.elapsed())
			&& self.start().is_ok()
	}
}
