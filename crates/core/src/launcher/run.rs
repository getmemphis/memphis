//! Commands, as in the Run window of Windows.

use std::path::PathBuf;

use super::{
	Entry, Group, Icon,
	matching::{self, Rank},
};

/// Something in one of the folders of the PATH.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
	pub path: PathBuf,
	/// Without the extension.
	pub name: String,
	/// What it says about itself.
	pub detail: String,
}

/// What is started for a text: the program and everything behind it.
pub fn parse(text: &str) -> (&str, &str) {
	let text = text.trim();
	let (program, rest) = match text.strip_prefix('"') {
		Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
		None => text.split_once(char::is_whitespace).unwrap_or((text, "")),
	};
	(program, rest.trim_start())
}

/// Replaces `%NAME%`, and leaves alone what isn't set.
pub fn expand(text: &str, get: impl Fn(&str) -> Option<String>) -> String {
	let mut result = String::new();
	let mut rest = text;
	while let Some((before, after)) = rest.split_once('%') {
		result += before;
		let value = after
			.split_once('%')
			.and_then(|(name, after)| Some((get(name)?, after)));
		rest = match value {
			Some((value, after)) => {
				result += &value;
				after
			}
			None => {
				result.push('%');
				after
			}
		};
	}
	result + rest
}

/// Programs that start like the text, and always the text itself.
pub fn entries(text: &str, programs: &[Program]) -> Vec<Entry> {
	let text = text.trim();
	let (program, args) = parse(text);
	let fits = |p: &Program| {
		let found = matching::find(program, &p.name)?;
		let exact = args.is_empty() || p.name.to_lowercase() == program.to_lowercase();
		(found.rank == Rank::Start && exact).then(|| Entry {
			id: format!("run:{}", p.path.display()),
			name: p.name.clone(),
			detail: p.detail.clone(),
			icon: Icon::File(p.path.clone()),
			group: Group::Apps,
			score: found.score(0),
			matched: found.matched,
		})
	};
	let mut entries: Vec<_> = programs.iter().filter_map(fits).collect();
	entries.sort_by_cached_key(|e| e.name.to_lowercase());
	if !text.is_empty() {
		entries.push(Entry {
			id: "run:".into(),
			name: text.into(),
			detail: "Run as typed".into(),
			icon: Icon::Tile("terminal"),
			group: Group::Apps,
			matched: Vec::new(),
			score: 0,
		});
	}
	entries
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn separates_the_program() {
		assert_eq!(parse("notepad"), ("notepad", ""));
		assert_eq!(parse(" ping  1.1.1.1 -t "), ("ping", "1.1.1.1 -t"));
		assert_eq!(
			parse(r#""C:\a b\c.exe" "d e""#),
			(r"C:\a b\c.exe", r#""d e""#)
		);
		assert_eq!(parse(r#""C:\a b"#), (r"C:\a b", ""));
		assert_eq!(parse(""), ("", ""));
	}

	#[test]
	fn expands_variables() {
		let get = |name: &str| (name == "TEMP").then(|| r"C:\t".to_string());
		assert_eq!(expand(r"%TEMP%\a", get), r"C:\t\a");
		assert_eq!(expand("%NOPE% 100% x", get), "%NOPE% 100% x");
		assert_eq!(expand("%NOPE%TEMP%", get), r"%NOPEC:\t");
	}

	fn names(text: &str) -> Vec<String> {
		let program = |name: &str| Program {
			path: format!("/bin/{name}.exe").into(),
			name: name.into(),
			detail: format!("about {name}"),
		};
		let all = ["netsh", "net", "notepad", "pnet", "my net"].map(program);
		entries(text, &all).into_iter().map(|e| e.name).collect()
	}

	#[test]
	fn typed_text_is_always_there_and_last() {
		assert_eq!(names("note"), ["notepad", "note"]);
		assert_eq!(names("zzz --help"), ["zzz --help"]);
		assert!(!names("").contains(&String::new()));
	}

	/// Enter must not start something that only looks similar.
	#[test]
	fn only_names_that_start_like_it() {
		assert_eq!(names("net"), ["net", "netsh", "net"]);
		assert_eq!(names("nt"), ["nt"]);
	}

	#[test]
	fn with_arguments_the_name_has_to_be_exact() {
		assert_eq!(names("net use"), ["net", "net use"]);
		assert_eq!(names("nets x"), ["nets x"]);
	}

	#[test]
	fn describes_them() {
		let all = [Program {
			path: "/bin/a.exe".into(),
			name: "a".into(),
			detail: "about".into(),
		}];
		let entries = entries("a", &all);
		assert_eq!(entries[0].detail, "about");
		assert_eq!(entries[0].icon, Icon::File("/bin/a.exe".into()));
		assert_eq!(entries[1].detail, "Run as typed");
		assert_eq!(
			(entries[0].id.as_str(), entries[1].id.as_str()),
			("run:/bin/a.exe", "run:")
		);
		assert!(entries[0].score > entries[1].score);
	}
}
