//! The entries of the mockups, to compare the two.

use memphis_core::launcher::{Entry, Group, Icon, matching};

pub fn entries(text: &str) -> Vec<Entry> {
	let entry = |name: &str, detail: &str, icon| (name.to_string(), detail.to_string(), icon);
	let app = |id: &str| Icon::App(id.into());
	let long = "A very long name ".repeat(12);
	let all = match text.chars().next() {
		Some('>') => vec![
			entry("notepad", "Text editor", Icon::Tile("launcher-run")),
			entry("note", "Run as typed", Icon::Tile("launcher-run")),
		],
		Some(':') => vec![
			entry("Lock", "", Icon::Tile("sign-in")),
			entry("Sleep", "", Icon::Tile("sleep")),
			entry("Sign out", "", Icon::Tile("sign-out")),
			entry("Restart", "", Icon::Tile("restart")),
			entry("Shut down", "", Icon::Tile("power")),
			entry(
				"Back to the Windows desktop",
				"Closes memphis",
				Icon::Tile("desktop"),
			),
		],
		_ => vec![
			entry("That one game", "Last opened", Icon::Tile("gamepad")),
			entry("Browser", "Running", app("b")),
			entry("Terminal", "", Icon::Tile("terminal")),
			entry("Files", "", Icon::Tile("folder")),
			entry("Text editor", "Running", app("t")),
			entry("Notes", "", app("n")),
			entry("Task manager", "", app("m")),
			entry(&long, "C:\\Users\\tester\\Documents", app("l")),
		],
	};
	let query = text.trim_start_matches(['>', ':']);
	let count = all.len() as u32;
	let found = all
		.into_iter()
		.enumerate()
		.filter_map(|(at, (name, detail, icon))| {
			let found = matching::find(query, &name)?;
			Some(Entry {
				id: name.clone(),
				score: found.score(count - at as u32),
				name,
				detail,
				icon,
				group: Group::Apps,
				matched: found.matched,
			})
		});
	found.collect()
}
