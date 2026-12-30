//! Reads the files Steam keeps about its games.

use std::path::PathBuf;

/// Shared parts of other games, installed like a game.
const REDISTRIBUTABLES: u32 = 228980;
/// Set in `StateFlags` once a game is completely there.
const INSTALLED: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
	pub id: u32,
	pub name: String,
	/// Its folder in `steamapps\common`. Can be empty.
	pub folder: String,
}

/// The folders in `steamapps\libraryfolders.vdf`.
pub fn libraries(vdf: &str) -> Vec<PathBuf> {
	let values = values(vdf).unwrap_or_default();
	let paths = values.iter().filter(|v| v.depth == 2 && v.key == "path");
	paths.map(|v| PathBuf::from(&v.value)).collect()
}

/// The game in an `appmanifest_*.acf`, if it can be played.
pub fn game(acf: &str) -> Option<Game> {
	let values = values(acf)?;
	let get = |key: &str| {
		let found = values
			.iter()
			.find(|v| v.depth == 1 && v.key.eq_ignore_ascii_case(key));
		found.map(|v| v.value.as_str())
	};
	let id = get("appid")?.parse().ok()?;
	let name = get("name")?;
	let flags: u32 = get("StateFlags")?.parse().ok()?;
	(flags & INSTALLED != 0 && id != REDISTRIBUTABLES && !name.is_empty()).then(|| Game {
		id,
		name: name.into(),
		folder: get("installdir").unwrap_or_default().into(),
	})
}

/// Whether a file in a game's folder of the library cache is its icon.
/// Everything else in there has a real name.
pub fn is_icon(file: &str) -> bool {
	let hash = file.strip_suffix(".jpg");
	hash.is_some_and(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

struct Value {
	/// How many brackets it is in.
	depth: usize,
	key: String,
	value: String,
}

/// Every key with a text. None if the file isn't complete.
fn values(text: &str) -> Option<Vec<Value>> {
	let mut values = Vec::new();
	let mut depth = 0;
	let mut key: Option<String> = None;
	let mut chars = text.chars();
	while let Some(c) = chars.next() {
		match c {
			'"' => {
				let text = quoted(&mut chars)?;
				match key.take() {
					Some(key) => values.push(Value {
						depth,
						key,
						value: text,
					}),
					None => key = Some(text),
				}
			}
			'{' => {
				key.take()?;
				depth += 1;
			}
			'}' if key.is_none() => depth = depth.checked_sub(1)?,
			c if c.is_whitespace() => (),
			_ => return None,
		}
	}
	(depth == 0 && key.is_none()).then_some(values)
}

/// The rest of a quoted text, after its first quote.
fn quoted(chars: &mut impl Iterator<Item = char>) -> Option<String> {
	let mut text = String::new();
	loop {
		match chars.next()? {
			'"' => return Some(text),
			'\\' => text.push(match chars.next()? {
				'n' => '\n',
				't' => '\t',
				c => c,
			}),
			c => text.push(c),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn acf(id: &str, name: &str, flags: &str) -> String {
		format!(
			"\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{name} files\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"UserConfig\"\n\t{{\n\t\t\"name\"\t\t\"no\"\n\t}}\n}}\n"
		)
	}

	#[test]
	fn finds_all_libraries() {
		let vdf = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps" { "228980" "1" "path" "9" }
	}
	"1"
	{
		"path"		"D:\\Gry \"i\" inne"
	}
}
"#;
		let found = libraries(vdf);
		assert_eq!(
			found,
			["C:\\Program Files (x86)\\Steam", "D:\\Gry \"i\" inne"].map(PathBuf::from)
		);
	}

	#[test]
	fn reads_a_game() {
		let game = game(&acf("570", "Dota \\\"2\\\"", "4")).unwrap();
		assert_eq!((game.id, game.name.as_str()), (570, "Dota \"2\""));
		assert_eq!(game.folder, "Dota \"2\" files");
		// Being updated, but still there.
		assert!(super::game(&acf("570", "Dota 2", "1030")).is_some());
	}

	#[test]
	fn leaves_out_what_cannot_be_played() {
		assert_eq!(game(&acf("570", "Dota 2", "1026")), None);
		assert_eq!(
			game(&acf("228980", "Steamworks Common Redistributables", "4")),
			None
		);
		assert_eq!(game(&acf("x", "Dota 2", "4")), None);
		assert_eq!(game(&acf("570", "", "4")), None);
	}

	#[test]
	fn knows_icons() {
		assert!(is_icon("0bbb630d63262dd66d2fdd0f7d37e8661a410075.jpg"));
		assert!(!is_icon("library_600x900.jpg"));
		assert!(!is_icon("0bbb630d63262dd66d2fdd0f7d37e8661a410075.png"));
		assert!(!is_icon("zbbb630d63262dd66d2fdd0f7d37e8661a410075.jpg"));
	}

	#[test]
	fn broken_files_are_ignored() {
		let whole = acf("570", "Dota 2", "4");
		let whole = whole.trim_end();
		for end in 0..whole.len() {
			assert_eq!(game(&whole[..end]), None, "{end}");
		}
		assert_eq!(game("}}{\"\\"), None);
		assert!(libraries("\"libraryfolders\" { \"0\" { \"path\"").is_empty());
	}
}
