use super::{history::History, matching};

/// Looks for one text, with what was opened often first.
pub struct Finder<'a> {
	text: &'a str,
	history: &'a History,
	now: u64,
	/// Only needed without a text.
	favourites: Vec<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Found {
	pub matched: Vec<usize>,
	pub score: u32,
	/// There is no text, and this was opened last.
	pub last: bool,
}

impl<'a> Finder<'a> {
	pub fn new(text: &'a str, history: &'a History, now: u64) -> Self {
		let text = text.trim();
		let favourites = match text {
			"" => history.favourites(now),
			_ => Vec::new(),
		};
		Self {
			text,
			history,
			now,
			favourites,
		}
	}

	pub fn text(&self) -> &str {
		self.text
	}

	/// Without a text: everything opened before, without the `prefix`.
	pub fn opened<'b>(&'b self, prefix: &'b str) -> impl Iterator<Item = &'b str> {
		let all = self.favourites.iter();
		all.filter_map(move |id| id.strip_prefix(prefix))
	}

	pub fn find(&self, id: &str, name: &str) -> Option<Found> {
		let found = matching::find(self.text, name)?;
		let place = self.favourites.iter().position(|f| *f == id);
		let score = if self.text.is_empty() {
			place.map_or(0, |at| (self.favourites.len() - at) as u32)
		} else {
			found.score(self.history.boost(id, self.now))
		};
		Some(Found {
			matched: found.matched,
			score,
			last: place == Some(0),
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn history() -> History {
		History::parse("100 1 app:new\n90 1 app:rare\n80 9 app:often\n")
	}

	fn score(text: &str, id: &str, name: &str) -> u32 {
		Finder::new(text, &history(), 100)
			.find(id, name)
			.unwrap()
			.score
	}

	#[test]
	fn without_a_text_the_last_comes_first_then_the_most_used() {
		let order = ["app:new", "app:often", "app:rare", "app:never"];
		let scores = order.map(|id| score("", id, "x"));
		assert!(scores.is_sorted_by(|a, b| a > b), "{scores:?}");
	}

	#[test]
	fn only_the_last_one_is_marked_and_only_without_a_text() {
		let history = history();
		let all = Finder::new("", &history, 100);
		assert!(all.find("app:new", "New").unwrap().last);
		assert!(!all.find("app:often", "Often").unwrap().last);
		assert!(
			!Finder::new("n", &history, 100)
				.find("app:new", "New")
				.unwrap()
				.last
		);
	}

	#[test]
	fn lists_what_was_opened_from_one_source() {
		let history = History::parse("3 1 file:/a\n2 1 app:b\n1 1 file:/c\n");
		let opened = |text: &str| {
			let finder = Finder::new(text, &history, 3);
			finder.opened("file:").map(String::from).collect::<Vec<_>>()
		};
		assert_eq!(opened(""), ["/a", "/c"]);
		assert!(opened("a").is_empty());
	}

	#[test]
	fn with_a_text_use_only_decides_between_equal_matches() {
		assert!(score("no", "app:often", "Notes") > score("no", "app:never", "Notepad"));
		assert!(score("no", "app:never", "Notepad") > score("no", "app:often", "My notes"));
		assert_eq!(
			Finder::new("zz", &history(), 100).find("app:new", "New"),
			None
		);
	}
}
