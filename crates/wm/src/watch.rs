use std::{
	env,
	process::{self, Command},
	ptr,
	time::{Duration, Instant},
};

use memphis_core::shell::{AGAIN, Args, SHELL};
use memphis_win::shell::{memphis_exe, open_explorer, shutting_down};
use windows_sys::Win32::{
	Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
	System::Threading::{
		OpenProcess, PROCESS_SYNCHRONIZE, SetProcessShutdownParameters, WaitForSingleObject,
	},
};

/// Two broken programs mustn't restart each other all the time.
const MIN_AGE: Duration = Duration::from_secs(20);
const RETRY: Duration = Duration::from_secs(5);

/// The shell has to stay for the others, or Windows doesn't wait for them to
/// save. This is the last one to go, after memphis.exe.
const SHUTDOWN_LEVEL: u32 = 0x100;

/// memphis.exe. While memphis is the shell, nothing else would notice that
/// the window manager ended.
pub struct Watch {
	/// None if it ended or can't be watched.
	process: Option<HANDLE>,
	since: Instant,
	/// A new memphis.exe waits for this process to end.
	handed_over: bool,
}

impl Watch {
	/// None if memphis isn't the shell.
	pub fn new(args: &Args) -> Option<Self> {
		if !args.shell {
			return None;
		}
		// SAFETY: takes no pointers.
		unsafe { SetProcessShutdownParameters(SHUTDOWN_LEVEL, 0) };
		// SAFETY: accepts any id.
		let process = args.watch.map_or(ptr::null_mut(), |id| unsafe {
			OpenProcess(PROCESS_SYNCHRONIZE, 0, id)
		});
		Some(Self {
			process: (!process.is_null()).then_some(process),
			since: Instant::now(),
			handed_over: false,
		})
	}

	/// Signaled when it ended.
	pub fn process(&self) -> Option<HANDLE> {
		self.process
	}

	/// It ended. Returns when to call `restart`.
	pub fn ended(&mut self) -> Duration {
		self.forget();
		MIN_AGE.saturating_sub(self.since.elapsed())
	}

	/// Starts it again. It waits for this process to end, and then starts a
	/// new window manager. If that didn't work, returns when to try again.
	pub fn restart(&mut self) -> Result<(), Duration> {
		// Windows ended it, and someone can still cancel.
		if shutting_down() {
			return Err(RETRY);
		}
		let mut command = Command::new(memphis_exe().ok_or(MIN_AGE)?);
		command.args([SHELL, AGAIN, &process::id().to_string()]);
		if let Some(home) = env::var_os("USERPROFILE") {
			// Not memphis' own folder, that would keep updates from replacing it.
			command.current_dir(home);
		}
		command.spawn().map_err(|_| MIN_AGE)?;
		self.handed_over = true;
		Ok(())
	}

	/// The window manager is done. Without memphis.exe nobody else opens
	/// explorer.
	pub fn finish(self) {
		// SAFETY: an open handle.
		let runs = self
			.process
			.is_some_and(|p| unsafe { WaitForSingleObject(p, 0) } != WAIT_OBJECT_0);
		if !runs && !self.handed_over && !shutting_down() {
			open_explorer();
		}
	}

	fn forget(&mut self) {
		if let Some(process) = self.process.take() {
			// SAFETY: taken, so it is closed only once.
			unsafe { CloseHandle(process) };
		}
	}
}

impl Drop for Watch {
	fn drop(&mut self) {
		self.forget();
	}
}
