//! memphis.exe: runs the current version and goes back to the previous one
//! if it keeps crashing. Updates never replace this program.
#![windows_subsystem = "windows"]

use std::{
	env, fs,
	process::{Command, ExitCode},
	ptr,
	time::Instant,
};

use memphis_core::{
	Version,
	crash::{CrashCounter, is_crash},
	state::State,
};
use memphis_win::{claim_single_instance, wide};
use windows_sys::Win32::{
	System::Threading::SetProcessShutdownParameters,
	UI::WindowsAndMessaging::{
		GetSystemMetrics, MB_ICONERROR, MB_OK, MessageBoxW, SM_SHUTTINGDOWN,
	},
};

/// Raise this when a release needs something only a newer memphis.exe has.
const STUB_VERSION: u32 = 1;

/// Windows ends programs with a higher level first; the default is 0x280.
const SHUTDOWN_LEVEL: u32 = 0x3ff;

fn main() -> ExitCode {
	if !claim_single_instance("Local\\memphis-stub") {
		return ExitCode::SUCCESS;
	}
	// Go before the window manager at logoff, so nothing restarts it.
	// SAFETY: takes no pointers.
	unsafe { SetProcessShutdownParameters(SHUTDOWN_LEVEL, 0) };
	match run() {
		Ok(()) => ExitCode::SUCCESS,
		Err(message) => {
			show_error(&message);
			ExitCode::FAILURE
		}
	}
}

fn run() -> Result<(), String> {
	let exe = env::current_exe().map_err(|e| e.to_string())?;
	let root = exe.parent().ok_or("memphis.exe has no folder")?;
	let state = State::new(root);
	let start_failed = |e: &dyn std::fmt::Display| format!("memphis can't start: {e}");

	// Only updates need this, so a failure mustn't stop the start.
	let _ = state.set_stub_version(STUB_VERSION);
	let mut version = state.prepare_start().map_err(|e| start_failed(&e))?;

	start_updater(&state, version);

	let started = Instant::now();
	let mut crashes = CrashCounter::new();
	loop {
		let status = command(&state, version, "memphis-wm.exe").status();
		// SAFETY: takes no pointers.
		let shutting_down = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
		if !is_crash(status.ok().and_then(|s| s.code()), shutting_down) {
			return Ok(());
		}
		if crashes.record(started.elapsed()) {
			version = state
				.roll_back()
				.map_err(|e| format!("memphis {version} keeps crashing: {e}"))?
				.ok_or(format!(
					"memphis {version} keeps crashing and there is no older version to go back to."
				))?;
			crashes = CrashCounter::new();
		}
	}
}

/// Uses the previous version's updater if this one's is gone, for example
/// quarantined, so a fix can still arrive.
fn start_updater(state: &State, version: Version) {
	let started = [Some(version), state.previous()]
		.into_iter()
		.flatten()
		.any(|v| command(state, v, "memphis-update.exe").spawn().is_ok());
	if !started {
		let line = "error: can't start memphis-update.exe, extract the latest zip again\n";
		let _ = fs::write(state.root().join("update.log"), line);
	}
}

fn command(state: &State, version: Version, exe: &str) -> Command {
	let dir = state.version_dir(version);
	let mut command = Command::new(dir.join(exe));
	command.current_dir(dir);
	command
}

fn show_error(message: &str) {
	let (text, title) = (wide(message), wide("memphis"));
	// SAFETY: both strings are NUL-terminated and outlive the call.
	unsafe {
		MessageBoxW(
			ptr::null_mut(),
			text.as_ptr(),
			title.as_ptr(),
			MB_OK | MB_ICONERROR,
		);
	}
}
