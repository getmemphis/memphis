//! memphis.exe: runs the current version and goes back to the previous one
//! if it keeps crashing. Updates never replace this program.
#![windows_subsystem = "windows"]

use std::{
	env, io,
	process::{Command, ExitCode},
	ptr,
	time::Instant,
};

use memphis_core::{Version, crash::CrashCounter, state::State};
use memphis_win::{claim_single_instance, wide};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

/// Raise this when a release needs something only a newer memphis.exe has.
const STUB_VERSION: u32 = 1;

fn main() -> ExitCode {
	if !claim_single_instance("Local\\memphis-stub") {
		return ExitCode::SUCCESS;
	}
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

	state
		.set_stub_version(STUB_VERSION)
		.map_err(|e| start_failed(&e))?;
	let mut version = state.prepare_start().map_err(|e| start_failed(&e))?;

	// Updates are optional, the window manager is not.
	let _ = command(&state, version, "memphis-update.exe").spawn();

	let started = Instant::now();
	let mut crashes = CrashCounter::new();
	loop {
		if run_wm(&state, version).is_ok_and(|clean| clean) {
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

/// Waits for the window manager and tells whether it closed normally.
fn run_wm(state: &State, version: Version) -> io::Result<bool> {
	let status = command(state, version, "memphis-wm.exe").status()?;
	Ok(status.success())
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
