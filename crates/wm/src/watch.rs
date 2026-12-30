use std::{
	env,
	process::{self, Command},
	time::{Duration, Instant},
};

use memphis_core::shell::{AGAIN, Args, SHELL};
use memphis_win::shell::memphis_exe;
use windows_sys::Win32::{
	Foundation::{CloseHandle, HANDLE},
	System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE},
};

/// Two broken programs mustn't restart each other forever.
const MIN_AGE: Duration = Duration::from_secs(20);

/// memphis.exe. While memphis is the shell, nothing else would notice that
/// the window manager ended.
pub struct Watch {
	process: HANDLE,
	since: Instant,
}

impl Watch {
	/// None if memphis isn't the shell, or if it can't be watched.
	pub fn new(args: &Args) -> Option<Self> {
		let id = args.watch.filter(|_| args.shell)?;
		// SAFETY: accepts any id.
		let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) };
		(!process.is_null()).then(|| Self {
			process,
			since: Instant::now(),
		})
	}

	/// Signaled when it ended.
	pub fn process(&self) -> HANDLE {
		self.process
	}

	/// Starts it again. It waits for this process to end, and then starts a
	/// new window manager.
	pub fn restart(&self) -> bool {
		let Some(exe) = memphis_exe().filter(|_| self.since.elapsed() >= MIN_AGE) else {
			return false;
		};
		let mut command = Command::new(exe);
		command.args([SHELL, AGAIN, &process::id().to_string()]);
		if let Some(home) = env::var_os("USERPROFILE") {
			// Not memphis' own folder, that would keep updates from replacing it.
			command.current_dir(home);
		}
		command.spawn().is_ok()
	}
}

impl Drop for Watch {
	fn drop(&mut self) {
		// SAFETY: closed only here.
		unsafe { CloseHandle(self.process) };
	}
}
