//! Apps that start when someone signs in. Explorer does that, unless memphis
//! is the shell.

/// Whether Task Manager's switch for an entry is on. No switch means on.
pub fn is_on(approved: Option<&[u8]>) -> bool {
	// Odd numbers mean off, the rest is a date.
	approved.and_then(<[u8]>::first).is_none_or(|b| b % 2 == 0)
}

/// Program and arguments of a `Run` value, after its variables were expanded.
pub fn split(command: &str) -> Option<(String, String)> {
	let command = command.trim();
	let (program, args) = match command.strip_prefix('"') {
		Some(rest) => rest.split_once('"').unwrap_or((rest, "")),
		None => command.split_at(unquoted_end(command)),
	};
	(!program.is_empty()).then(|| (program.into(), args.trim().into()))
}

/// Paths with spaces are often not quoted, so `.exe` ends them if there is one.
fn unquoted_end(command: &str) -> usize {
	let ends = |at: &usize| {
		command[*at..]
			.chars()
			.next()
			.is_none_or(char::is_whitespace)
	};
	// Keeps every offset, unlike to_lowercase.
	let lower = command.to_ascii_lowercase();
	lower
		.match_indices(".exe")
		.map(|(at, exe)| at + exe.len())
		.find(ends)
		.or_else(|| command.find(char::is_whitespace))
		.unwrap_or(command.len())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn switches() {
		assert!(is_on(None) && is_on(Some(&[])));
		assert!(is_on(Some(&[2, 0, 0])) && is_on(Some(&[6, 0, 0])));
		assert!(!is_on(Some(&[3, 0, 0])) && !is_on(Some(&[7, 0, 0])));
	}

	#[test]
	fn commands() {
		for (command, program, args) in [
			(r#""C:\a b\x.exe" -silent"#, r"C:\a b\x.exe", "-silent"),
			(
				r"C:\Program Files\Steam\steam.exe -silent",
				r"C:\Program Files\Steam\steam.exe",
				"-silent",
			),
			(r"C:\Program Files\X\X.EXE", r"C:\Program Files\X\X.EXE", ""),
			(r"C:\my.exes\run.exe /a", r"C:\my.exes\run.exe", "/a"),
			("rundll32 a.dll,Go", "rundll32", "a.dll,Go"),
			(r#"  "C:\x.exe"  "#, r"C:\x.exe", ""),
			(r#""C:\x.exe"#, r"C:\x.exe", ""),
		] {
			assert_eq!(
				split(command),
				Some((program.into(), args.into())),
				"{command}"
			);
		}
		assert_eq!(split("  "), None);
	}
}
