//! memphis as the Windows shell: how its programs start each other, and what
//! happens when one of them ends.

use crate::{
	autostart::split,
	crash::{ENDED_BY_WINDOWS, is_crash},
};

/// memphis is the shell, there is no explorer to fall back on.
pub const SHELL: &str = "--shell";
/// Someone signed in, so autostart apps have to start if they didn't yet.
pub const SIGN_IN: &str = "--sign-in";
/// Followed by the id of a process to wait for first.
pub const AGAIN: &str = "--again";
/// Followed by the process id of memphis.exe.
pub const WATCH: &str = "--watch";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
	pub shell: bool,
	pub sign_in: bool,
	pub again: Option<u32>,
	pub watch: Option<u32>,
}

impl Args {
	/// Ignores what it doesn't know.
	pub fn parse(mut args: impl Iterator<Item = String>) -> Self {
		let mut parsed = Self::default();
		while let Some(arg) = args.next() {
			match arg.as_str() {
				SHELL => parsed.shell = true,
				SIGN_IN => parsed.sign_in = true,
				AGAIN => parsed.again = args.next().and_then(|id| id.parse().ok()),
				WATCH => parsed.watch = args.next().and_then(|id| id.parse().ok()),
				_ => (),
			}
		}
		parsed
	}
}

/// What goes into the `Shell` setting of Windows, or why this path can't.
pub fn command_line(exe: &str) -> Result<String, &'static str> {
	if exe.contains([',', '"']) {
		return Err(
			"Windows can't start a shell from a folder with a comma or a quote in its name. Move memphis to another folder first.",
		);
	}
	Ok(format!("\"{exe}\" {SHELL}"))
}

/// The `Shell` setting of Windows, as seen by the memphis.exe at a path.
#[derive(Debug, PartialEq, Eq)]
pub enum Setting {
	Off,
	On,
	/// Another program is the shell.
	Other(String),
}

pub fn setting(value: Option<&str>, exe: &str) -> Setting {
	let value = value.unwrap_or_default().trim();
	if value.is_empty() || is_explorer(value) {
		return Setting::Off;
	}
	let (lower, exe) = (value.to_lowercase(), exe.to_lowercase());
	let ours = [format!("\"{exe}\""), exe].iter().any(|exe| {
		lower
			.strip_prefix(exe.as_str())
			.is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
	});
	if ours {
		Setting::On
	} else {
		Setting::Other(value.into())
	}
}

/// Some tools write down what is the default anyway.
fn is_explorer(value: &str) -> bool {
	let Some((program, _)) = split(value) else {
		return false;
	};
	program
		.rsplit('\\')
		.next()
		.is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"))
}

/// The memphis.exe that a `Shell` value starts.
pub fn memphis_in(value: &str) -> Option<String> {
	let (program, _) = split(value)?;
	let is_memphis = program.to_lowercase().ends_with(r"\memphis.exe");
	is_memphis.then_some(program)
}

/// What memphis.exe does after the window manager ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
	End,
	/// Signing out can still be cancelled, and then it has to come back.
	WaitForShutdown,
	/// It was closed on purpose, and nothing else would be on screen.
	OpenExplorer,
	StartAgain,
	RollBack,
}

pub fn after_exit(code: Option<i32>, shutting_down: bool, shell: bool, too_often: bool) -> Next {
	if is_crash(code, shutting_down) {
		if too_often {
			Next::RollBack
		} else {
			Next::StartAgain
		}
	} else if !shell {
		Next::End
	} else if shutting_down || code == Some(ENDED_BY_WINDOWS) {
		Next::WaitForShutdown
	} else {
		Next::OpenExplorer
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const EXE: &str = r"C:\Users\chloë b\memphis\memphis.exe";

	#[test]
	fn arguments() {
		let parse = |s: &str| Args::parse(s.split(' ').map(String::from));
		assert_eq!(
			parse("--shell --again 42"),
			Args {
				shell: true,
				again: Some(42),
				..Args::default()
			}
		);
		assert_eq!(
			parse("--watch 7 --shell --sign-in"),
			Args {
				shell: true,
				sign_in: true,
				watch: Some(7),
				again: None
			}
		);
		assert_eq!(parse("--watch nope --what"), Args::default());
		assert_eq!(parse("--watch"), Args::default());
	}

	#[test]
	fn command_lines() {
		assert_eq!(command_line(EXE).unwrap(), format!("\"{EXE}\" --shell"));
		assert!(command_line(r"C:\a, b\memphis.exe").is_err());
		assert!(command_line("C:\\a\"b\\memphis.exe").is_err());
	}

	#[test]
	fn settings() {
		let ours = command_line(EXE).unwrap();
		assert_eq!(setting(None, EXE), Setting::Off);
		assert_eq!(setting(Some("  "), EXE), Setting::Off);
		assert_eq!(setting(Some(&ours), EXE), Setting::On);
		assert_eq!(setting(Some(&ours.to_uppercase()), EXE), Setting::On);
		assert_eq!(setting(Some(&format!("{EXE} --shell")), EXE), Setting::On);
		for other in [
			"other.exe",
			r"C:\Windows\myexplorer.exe",
			r#""D:\old\memphis.exe" --shell"#,
			&format!("{EXE}2"),
		] {
			assert_eq!(setting(Some(other), EXE), Setting::Other(other.into()));
		}
	}

	#[test]
	fn explorer_is_no_other_shell() {
		for explorer in [
			"explorer.exe",
			r"C:\WINDOWS\Explorer.EXE",
			"\"explorer.exe\"",
		] {
			assert_eq!(setting(Some(explorer), EXE), Setting::Off, "{explorer}");
		}
	}

	#[test]
	fn another_memphis() {
		let old = r"D:\my games\Memphis.exe";
		assert_eq!(memphis_in(&format!("\"{old}\" --shell")), Some(old.into()));
		assert_eq!(memphis_in(&format!("{old} --shell")), Some(old.into()));
		for other in ["other.exe", r"C:\notmemphis.exe", "memphis.exe", ""] {
			assert_eq!(memphis_in(other), None, "{other}");
		}
	}

	#[test]
	fn after_an_exit() {
		let next = after_exit;
		assert_eq!(next(Some(0), false, false, false), Next::End);
		assert_eq!(next(Some(0), false, true, false), Next::OpenExplorer);
		assert_eq!(next(Some(1), false, true, false), Next::StartAgain);
		assert_eq!(next(Some(1), false, false, false), Next::StartAgain);
		assert_eq!(next(None, false, true, true), Next::RollBack);
		for code in [Some(0), Some(1), None] {
			assert_eq!(next(code, true, false, true), Next::End);
			// Someone can still cancel it.
			assert_eq!(next(code, true, true, true), Next::WaitForShutdown);
		}
		let ended_by_windows = Some(0x4001_0004);
		assert_eq!(next(ended_by_windows, false, false, false), Next::End);
		assert_eq!(
			next(ended_by_windows, false, true, false),
			Next::WaitForShutdown
		);
	}
}
