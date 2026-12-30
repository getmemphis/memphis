//! What the launcher finds and shows, without any Windows calls.

use std::path::PathBuf;

pub mod matching;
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
