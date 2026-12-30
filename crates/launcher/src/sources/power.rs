use std::path::Path;

use memphis_core::{
	config::LauncherConfig,
	launcher::{Entry, Group, Icon, Mode, finder::Finder, history::History},
	shell::{Setting, command_line, memphis_in, setting},
};
use memphis_win::shell;
use windows::{
	Win32::{
		Foundation::*,
		Security::*,
		System::{Power::SetSuspendState, Shutdown::*, Threading::*},
	},
	core::{Error, Result},
};

use super::Source;
use crate::{
	ask::may_end,
	open::{Action, How},
};

pub struct Power {
	wm: Option<HWND>,
	/// As of when the panel opened.
	is_shell: bool,
}

impl Power {
	pub fn new(wm: Option<HWND>) -> Self {
		Self {
			wm,
			is_shell: false,
		}
	}
}

/// Id, name, detail and icon.
const ALL: [(&str, &str, &str, &str); 5] = [
	("power:lock", "Lock", "", "sign-in"),
	("power:sleep", "Sleep", "", "sleep"),
	("power:sign-out", "Sign out", "", "sign-out"),
	("power:restart", "Restart", "", "restart"),
	("power:shut-down", "Shut down", "", "power"),
];
/// Next to explorer.
const NEXT_TO: [(&str, &str, &str, &str); 2] = [
	(
		"power:desktop",
		"Back to the Windows desktop",
		"Closes memphis",
		"desktop",
	),
	(
		"power:use-shell",
		"Use memphis as my shell",
		"Instead of the Windows desktop",
		"startup",
	),
];
/// While memphis is the shell.
const INSTEAD: [(&str, &str, &str, &str); 2] = [
	(
		"power:desktop",
		"Back to the Windows desktop",
		"Until the next sign-in",
		"desktop",
	),
	(
		"power:stop-shell",
		"Stop using memphis as my shell",
		"The Windows desktop is back at the next sign-in",
		"startup",
	),
];

impl Source for Power {
	fn mode(&self) -> Mode {
		Mode::Power
	}

	fn opened(&mut self, _: &LauncherConfig, _: &History) {
		self.is_shell = matches!(current(), Ok((_, Setting::On)));
	}

	fn find(&mut self, finder: &Finder) -> Vec<Entry> {
		let rest = if self.is_shell { INSTEAD } else { NEXT_TO };
		let all: Vec<_> = ALL.into_iter().chain(rest).collect();
		let entry = |(at, (id, name, detail, icon)): (usize, &(&str, &str, &str, &'static str))| {
			let found = finder.find(id, name)?;
			Some(Entry {
				id: id.to_string(),
				name: name.to_string(),
				detail: detail.to_string(),
				icon: Icon::Tile(icon),
				group: Group::Apps,
				matched: found.matched,
				// In their own order.
				score: found.score + (all.len() - at) as u32,
			})
		};
		all.iter().enumerate().filter_map(entry).collect()
	}

	fn open(&self, id: &str, _: How) -> Option<Action> {
		// Nothing is forced, so programs can still ask to save.
		Some(match id {
			// SAFETY: always works or fails harmlessly.
			"power:lock" => Action::Call("Lock", || unsafe { LockWorkStation() }),
			"power:sleep" => Action::Call("Sleep", || {
				may_shut_down()?;
				// SAFETY: always works or fails harmlessly.
				match unsafe { SetSuspendState(0, 0, 0) } {
					0 => Err(Error::from_thread()),
					_ => Ok(()),
				}
			}),
			"power:sign-out" => Action::Call("Sign out", || end(EWX_LOGOFF)),
			"power:restart" => Action::Call("Restart", || end(EWX_REBOOT)),
			"power:shut-down" => Action::Call("Shut down", || end(EWX_POWEROFF)),
			"power:use-shell" => Action::Tell(use_shell),
			"power:stop-shell" => Action::Tell(stop_shell),
			"power:desktop" => Action::Close(self.wm?),
			_ => return None,
		})
	}
}

const STARTS: &str = "memphis is your shell from the next sign-in on.

There is no clock, volume or tray yet. To go back, open the launcher and type :stop";

/// The path of memphis.exe, and whether it is the shell.
fn current() -> std::result::Result<(String, Setting), String> {
	let exe = shell::memphis_exe().ok_or("Can't find memphis.exe.")?;
	let exe = exe.to_string_lossy().into_owned();
	let now = setting(shell::read().as_deref(), &exe);
	Ok((exe, now))
}

fn use_shell() -> String {
	let change = || {
		let (exe, now) = current()?;
		// Nobody can turn off a memphis that was moved or deleted.
		let is_gone = |old: &str| memphis_in(old).is_some_and(|exe| !Path::new(&exe).exists());
		if let Setting::Other(other) = now
			&& !is_gone(&other)
		{
			return Ok(format!(
				"Another program is already set as your shell:\n{other}\n\nTurn it off there first."
			));
		}
		shell::write(&command_line(&exe)?).map_err(|e| e.to_string())?;
		Ok(STARTS.to_string())
	};
	change().unwrap_or_else(did_not_work)
}

fn stop_shell() -> String {
	let change = || {
		// Someone else's setting is none of our business.
		if current()?.1 == Setting::On {
			shell::remove().map_err(|e| e.to_string())?;
		}
		Ok("The Windows desktop is back from the next sign-in on.".to_string())
	};
	change().unwrap_or_else(did_not_work)
}

fn did_not_work(reason: String) -> String {
	format!("That didn't work.\n{reason}")
}

fn end(how: EXIT_WINDOWS_FLAGS) -> Result<()> {
	if !shell::taskbar_is_open() && !may_end(how == EWX_LOGOFF) {
		return Ok(());
	}
	may_shut_down()?;
	let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
	// SAFETY: always works or fails harmlessly.
	unsafe { ExitWindowsEx(how, reason) }
}

/// Every user has this right, but it has to be switched on.
fn may_shut_down() -> Result<()> {
	// SAFETY: plain Win32 calls with pointers to locals.
	unsafe {
		let mut token = HANDLE::default();
		OpenProcessToken(
			GetCurrentProcess(),
			TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
			&mut token,
		)?;
		let mut rights = TOKEN_PRIVILEGES {
			PrivilegeCount: 1,
			..Default::default()
		};
		rights.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
		let luid = &mut rights.Privileges[0].Luid;
		let result = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, luid)
			.and_then(|()| AdjustTokenPrivileges(token, false, Some(&rights), 0, None, None));
		let _ = CloseHandle(token);
		result
	}
}
