//! What the launcher finds and shows, without any Windows calls.

use std::path::PathBuf;

pub mod apps;
pub mod field;
pub mod files;
pub mod finder;
pub mod history;
pub mod list;
pub mod matching;
pub mod run;
pub mod steam;
pub mod sum;

/// Groups are listed one after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
	/// Apps, games, commands and power entries.
	Apps,
	Files,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Icon {
	/// One of the drawn tiles.
	Tile(&'static str),
	/// The icon of an app, by its AppUserModelID.
	App(String),
	/// The icon Windows shows for a file.
	File(PathBuf),
	/// The picture itself.
	Picture(PathBuf),
}

/// One result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
	/// Starts with its source, as in `app:` or `file:`.
	pub id: String,
	pub name: String,
	/// Shown at the end of the row.
	pub detail: String,
	pub icon: Icon,
	pub group: Group,
	/// Which characters of `name` match the text.
	pub matched: Vec<usize>,
	/// Higher is better, within the group.
	pub score: u32,
}

/// What the text in the field is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
	Search,
	Run,
	Sum,
	Power,
}

impl Mode {
	/// The mode and the text without its sign.
	pub fn of(text: &str) -> (Self, &str) {
		let signs = [('>', Self::Run), ('=', Self::Sum), (':', Self::Power)];
		signs
			.iter()
			.find_map(|(sign, mode)| Some((*mode, text.strip_prefix(*sign)?)))
			.unwrap_or((Self::Search, text))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn signs_choose_the_mode() {
		assert_eq!(Mode::of(">notepad"), (Mode::Run, "notepad"));
		assert_eq!(Mode::of("= 1+1"), (Mode::Sum, " 1+1"));
		assert_eq!(Mode::of(":"), (Mode::Power, ""));
		assert_eq!(Mode::of("a>b"), (Mode::Search, "a>b"));
		assert_eq!(Mode::of("/emo"), (Mode::Search, "/emo"));
		assert_eq!(Mode::of(""), (Mode::Search, ""));
	}
}
