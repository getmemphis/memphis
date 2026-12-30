//! memphis.exe: runs the current version and goes back to the previous one
//! if it keeps crashing. As the shell, it opens the Windows desktop when it
//! can't go on. Updates never replace this program.
#![windows_subsystem = "windows"]

use std::{
	env, fs,
	process::{self, Command, ExitCode},
	ptr, thread,
	time::{Duration, Instant},
};

use memphis_core::{
	Version,
	crash::{CrashCounter, is_crash},
	shell::{Args, Next, SHELL, SIGN_IN, Setting, WATCH, after_exit, setting},
	state::State,
};
use memphis_win::{claim_single_instance, shell, wide};
use windows_sys::Win32::{
	System::Threading::SetProcessShutdownParameters,
	UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
};

/// Raise this when a release needs something only a newer memphis.exe has.
const STUB_VERSION: u32 = 2;

/// Windows ends programs with a higher level first; the default is 0x280.
const SHUTDOWN_LEVEL: u32 = 0x3ff;
/// The shell has to stay for the others, or Windows doesn't wait for them to
/// save. The window manager goes last.
const SHELL_SHUTDOWN_LEVEL: u32 = 0x110;

/// How long the last window manager gets to put the windows back.
const HANDOVER: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
	let args = Args::parse(env::args().skip(1));
	if let Some(process) = args.again {
		shell::wait_for(process, HANDOVER);
	}
	if !claim_single_instance("Local\\memphis-stub") {
		return ExitCode::SUCCESS;
	}
	let level = if args.shell {
		SHELL_SHUTDOWN_LEVEL
	} else {
		SHUTDOWN_LEVEL
	};
	// Go before the window manager at logoff, so nothing restarts it.
	// SAFETY: takes no pointers.
	unsafe { SetProcessShutdownParameters(level, 0) };
	let Err(message) = run(&args) else {
		return ExitCode::SUCCESS;
	};
	if !args.shell {
		show_error(&message);
	} else if back_to_explorer() {
		show_error(&format!(
			"{message}\n\nWindows uses its own desktop again. You can turn memphis back on in its launcher."
		));
	} else {
		// The last resort, since it closes everything.
		let _ = shell::sign_out();
	}
	ExitCode::FAILURE
}

/// Makes explorer the shell again, now and for the next sign-in.
fn back_to_explorer() -> bool {
	let exe = env::current_exe().unwrap_or_default();
	if setting(shell::read().as_deref(), &exe.to_string_lossy()) == Setting::On {
		let _ = shell::remove();
	}
	shell::open_explorer()
}

fn run(args: &Args) -> Result<(), String> {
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
	let signing_in = args.shell && args.again.is_none();
	if signing_in {
		shell::prepare_autostart();
	}
	loop {
		let mut wm = command(&state, version, "memphis-wm.exe");
		wm.args([WATCH, &process::id().to_string()]);
		if args.shell {
			wm.arg(SHELL);
		}
		if signing_in {
			wm.arg(SIGN_IN);
		}
		let code = wm.status().ok().and_then(|s| s.code());
		let shutting_down = shell::shutting_down();
		let too_often = is_crash(code, shutting_down) && crashes.record(started.elapsed());
		match after_exit(code, shutting_down, args.shell, too_often) {
			Next::End => return Ok(()),
			Next::OpenExplorer => {
				shell::open_explorer();
				return Ok(());
			}
			// Windows ends this program too, unless someone cancels.
			Next::WaitForShutdown => loop {
				thread::sleep(Duration::from_secs(1));
				if !shell::shutting_down() {
					break;
				}
			},
			Next::StartAgain => (),
			Next::RollBack => {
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
