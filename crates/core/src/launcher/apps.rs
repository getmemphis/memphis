//! The entries of the Start menu.

use std::collections::HashSet;

use super::{Entry, Group, Icon, finder::Finder};

const DOCUMENTS: [&str; 14] = [
	"chm", "doc", "docx", "hlp", "htm", "html", "ini", "jpg", "log", "md", "pdf", "png", "rtf",
	"txt",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
	/// AppUserModelID, or an address for links.
	pub id: String,
	pub name: String,
	/// The program, empty for Store apps.
	pub target: String,
}

impl App {
	/// Not a website, a manual or an uninstaller.
	pub fn is_wanted(&self) -> bool {
		let (id, name) = (self.id.to_lowercase(), self.name.to_lowercase());
		let target = self.target.to_lowercase();
		let file = target.rsplit(['\\', '/']).next().unwrap_or_default();
		let website = |s: &str| s.starts_with("http:") || s.starts_with("https:");
		let document = file
			.rsplit_once('.')
			.is_some_and(|(_, kind)| DOCUMENTS.contains(&kind));
		let uninstaller = file.starts_with("unins")
			|| name.starts_with("uninstall ")
			|| name.starts_with("odinstaluj ");
		!(name.is_empty() || website(&id) || website(&target) || document || uninstaller)
	}

	pub fn entry_id(&self) -> String {
		let game = self.id.strip_prefix("steam://rungameid/");
		match game.and_then(|g| g.trim_end_matches('/').parse::<u32>().ok()) {
			Some(game) => format!("steam:{game}"),
			None => format!("app:{}", self.id),
		}
	}

	/// `running` has ids and programs in lower case.
	pub fn is_running(&self, running: &HashSet<String>) -> bool {
		running.contains(&self.id.to_lowercase()) || running.contains(&self.target.to_lowercase())
	}

	pub fn entry(&self, finder: &Finder, running: &HashSet<String>) -> Option<Entry> {
		let id = self.entry_id();
		let found = finder.find(&id, &self.name)?;
		let detail = match () {
			() if found.last => "Last opened",
			() if self.is_running(running) => "Running",
			() => "",
		};
		let icon = match self.id.as_str() {
			"Microsoft.Windows.Explorer" => Icon::Tile("folder"),
			id if id.starts_with("Microsoft.WindowsTerminal") => Icon::Tile("terminal"),
			id => Icon::App(id.into()),
		};
		Some(Entry {
			id,
			name: self.name.clone(),
			detail: detail.into(),
			icon,
			group: Group::Apps,
			matched: found.matched,
			score: found.score,
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::launcher::{Icon, history::History};

	fn app(id: &str, name: &str, target: &str) -> App {
		App {
			id: id.into(),
			name: name.into(),
			target: target.into(),
		}
	}

	#[test]
	fn leaves_out_what_is_not_an_app() {
		for (id, name, target) in [
			("https://example.com", "Website", "https://example.com"),
			("HTTP://example.com", "Website", ""),
			("a", "Manual", r"C:\Foo\manual.PDF"),
			("b", "Read me", r"C:\Foo\readme.txt"),
			("c", "Uninstall Foo", r"C:\Windows\System32\msiexec.exe"),
			("d", "Odinstaluj Foo", r"C:\Foo\remove.exe"),
			("e", "Foo entfernen", r"C:\Foo\unins000.exe"),
			("f", "", r"C:\Foo\foo.exe"),
		] {
			assert!(!app(id, name, target).is_wanted(), "{name}");
		}
	}

	#[test]
	fn keeps_apps() {
		for (id, name, target) in [
			("Foo", "Foo", r"C:\Foo\foo.exe"),
			("Microsoft.App_x!App", "Store app", ""),
			("Services", "Services", r"C:\WINDOWS\system32\services.msc"),
			("steam://rungameid/570", "Dota 2", "steam://rungameid/570"),
			(
				"com.epicgames.launcher://apps/x",
				"Game",
				"com.epicgames.launcher://apps/x",
			),
			("Bcu", "Bulk Crap Uninstaller", r"C:\Bcu\BCUninstaller.exe"),
			("Folder", "Folder", r"C:\some.folder\tool"),
		] {
			assert!(app(id, name, target).is_wanted(), "{name}");
		}
	}

	#[test]
	fn knows_running_apps_by_id_and_by_program() {
		let running = HashSet::from(["store!app".to_string(), r"c:\foo\foo.exe".into()]);
		assert!(app("Store!App", "", "").is_running(&running));
		assert!(app("Foo", "", r"C:\Foo\Foo.exe").is_running(&running));
		assert!(!app("Bar", "", "").is_running(&running));
	}

	#[test]
	fn makes_entries() {
		let history = History::parse("5 1 app:Foo\n");
		let running = HashSet::from(["foo".to_string(), "bar".into()]);
		let detail = |id: &str, text: &str| {
			let entry = app(id, "Foo", "").entry(&Finder::new(text, &history, 5), &running);
			entry.unwrap().detail
		};
		assert_eq!(detail("Foo", ""), "Last opened");
		assert_eq!(detail("Foo", "fo"), "Running");
		assert_eq!(detail("Bar", ""), "Running");
		assert_eq!(detail("Baz", ""), "");
	}

	/// So one that is also installed in Steam shows once.
	#[test]
	fn steam_games_have_the_id_of_the_game() {
		assert_eq!(
			app("steam://rungameid/570", "Dota 2", "").entry_id(),
			"steam:570"
		);
		assert_eq!(
			app("steam://open/games", "Games", "").entry_id(),
			"app:steam://open/games"
		);
		assert_eq!(app("Foo", "Foo", "").entry_id(), "app:Foo");
	}

	#[test]
	fn terminal_and_files_have_drawn_icons() {
		let history = History::default();
		let finder = Finder::new("", &history, 0);
		let icon = |id: &str| {
			app(id, "x", "")
				.entry(&finder, &HashSet::new())
				.unwrap()
				.icon
		};
		assert_eq!(icon("Microsoft.Windows.Explorer"), Icon::Tile("folder"));
		assert_eq!(
			icon("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
			Icon::Tile("terminal")
		);
		assert_eq!(icon("Foo"), Icon::App("Foo".into()));
	}
}
