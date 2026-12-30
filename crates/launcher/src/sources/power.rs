use std::path::Path;

use memphis_core::{
	config::LauncherConfig,
	launcher::{Entry, Group, Icon, Mode, finder::Finder, history::History},
	quick,
	shell::{Setting, command_line, memphis_in, setting},
};
use memphis_ui::power;
use memphis_win::shell;
use windows::Win32::Foundation::HWND;

use super::Source;
use crate::open::{Action, How};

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
		Some(match id {
			"power:lock" => Action::Call("Lock", || power::run(quick::Power::Lock)),
			"power:sleep" => Action::Call("Sleep", || power::run(quick::Power::Sleep)),
			"power:sign-out" => Action::Call("Sign out", || power::run(quick::Power::SignOut)),
			"power:restart" => Action::Call("Restart", || power::run(quick::Power::Restart)),
			"power:shut-down" => Action::Call("Shut down", || power::run(quick::Power::ShutDown)),
			"power:use-shell" => Action::Tell(use_shell),
			"power:stop-shell" => Action::Tell(stop_shell),
			"power:desktop" => Action::Close(self.wm?),
			_ => return None,
		})
	}
}

const STARTS: &str = "memphis is your shell from the next sign-in on.

There is no tray yet. To go back, open the launcher and type :stop";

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
