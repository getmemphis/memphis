/// How well a name fits, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
	/// The name starts with the text.
	Start,
	/// A word in it does.
	WordStart,
	Inside,
	/// Only the letters are there, in the same order.
	Scattered,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
	pub rank: Rank,
	/// Positions of the matching characters in the name.
	pub matched: Vec<usize>,
}

impl Match {
	/// `boost` never lifts a name over one with a better rank.
	pub fn score(&self, boost: u32) -> u32 {
		(Rank::Scattered as u32 - self.rank as u32) * 1000 + boost.min(999)
	}
}

/// A character of a name, simplified for comparing.
struct Letter {
	folded: char,
	position: usize,
	starts_word: bool,
}

/// Looks for `query` in `name`, ignoring case and accents.
pub fn find(query: &str, name: &str) -> Option<Match> {
	let query: Vec<char> = query.trim().chars().flat_map(fold).collect();
	let name = letters(name);
	if query.is_empty() {
		return Some(Match {
			rank: Rank::Start,
			matched: Vec::new(),
		});
	}
	let (rank, mut matched) = whole(&query, &name)
		.or_else(|| words(&query, &name))
		.or_else(|| scattered(&query, &name))?;
	matched.sort_unstable();
	matched.dedup();
	Some(Match { rank, matched })
}

fn whole(query: &[char], name: &[Letter]) -> Option<(Rank, Vec<usize>)> {
	let mut inside = None;
	for (at, part) in name.windows(query.len()).enumerate() {
		if !part.iter().map(|l| &l.folded).eq(query) {
			continue;
		}
		if part[0].starts_word {
			let rank = if at == 0 {
				Rank::Start
			} else {
				Rank::WordStart
			};
			return Some((rank, positions(part)));
		}
		inside = inside.or(Some(part));
	}
	inside.map(|part| (Rank::Inside, positions(part)))
}

fn positions(letters: &[Letter]) -> Vec<usize> {
	letters.iter().map(|l| l.position).collect()
}

/// Every word of the query on its own, in any order.
fn words(query: &[char], name: &[Letter]) -> Option<(Rank, Vec<usize>)> {
	let words: Vec<_> = query
		.split(|c| c.is_whitespace())
		.filter(|w| !w.is_empty())
		.collect();
	if words.len() < 2 {
		return None;
	}
	let mut worst = Rank::WordStart;
	let mut matched = Vec::new();
	for word in words {
		let (rank, mut positions) = whole(word, name)?;
		worst = worst.max(rank);
		matched.append(&mut positions);
	}
	Some((worst, matched))
}

/// Single letters, preferably at the start of words.
fn scattered(query: &[char], name: &[Letter]) -> Option<(Rank, Vec<usize>)> {
	let mut matched = Vec::new();
	let mut from = 0;
	for (n, letter) in query.iter().enumerate() {
		let rest = &query[n + 1..];
		let fits = |at: &usize| name[*at].folded == *letter && in_order(rest, &name[at + 1..]);
		let at = (from..name.len())
			.filter(|at| name[*at].starts_word)
			.find(fits)
			.or_else(|| (from..name.len()).filter(|_| n > 0).find(fits))?;
		matched.push(name[at].position);
		from = at + 1;
	}
	Some((Rank::Scattered, matched))
}

fn in_order(query: &[char], name: &[Letter]) -> bool {
	let mut name = name.iter();
	query.iter().all(|c| name.any(|l| l.folded == *c))
}

fn letters(name: &str) -> Vec<Letter> {
	let mut letters = Vec::with_capacity(name.len());
	let mut before = ' ';
	for (position, c) in name.chars().enumerate() {
		let after_sign = !before.is_alphanumeric() && !is_mark(before);
		let mut starts_word =
			c.is_alphanumeric() && (after_sign || before.is_lowercase() && c.is_uppercase());
		for folded in fold(c) {
			letters.push(Letter {
				folded,
				position,
				starts_word,
			});
			starts_word = false;
		}
		before = c;
	}
	letters
}

/// Accents written as their own character.
fn is_mark(c: char) -> bool {
	('\u{300}'..='\u{36f}').contains(&c)
}

/// Lower case without accents. Some letters become two, marks none.
fn fold(c: char) -> impl Iterator<Item = char> {
	let plain = |c: char| {
		Some(match c {
			'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
			'æ' => "ae",
			'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
			'ď' | 'đ' | 'ð' => "d",
			'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
			'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
			'ĥ' | 'ħ' => "h",
			'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
			'ĳ' => "ij",
			'ĵ' => "j",
			'ķ' | 'ĸ' => "k",
			'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
			'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => "n",
			'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
			'œ' => "oe",
			'ŕ' | 'ŗ' | 'ř' => "r",
			'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
			'ß' => "ss",
			'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
			'þ' => "th",
			'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
			'ŵ' => "w",
			'ý' | 'ÿ' | 'ŷ' => "y",
			'ź' | 'ż' | 'ž' => "z",
			_ => return None,
		})
	};
	c.to_lowercase().flat_map(move |c| {
		let (text, same) = match plain(c) {
			Some(text) => (text, None),
			None => ("", (!is_mark(c)).then_some(c)),
		};
		text.chars().chain(same)
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn rank(query: &str, name: &str) -> Option<Rank> {
		find(query, name).map(|m| m.rank)
	}

	fn matched(query: &str, name: &str) -> Vec<usize> {
		find(query, name).unwrap().matched
	}

	#[test]
	fn ranks_start_word_inside_scattered() {
		assert_eq!(rank("te", "Terminal"), Some(Rank::Start));
		assert_eq!(rank("te", "Text editor"), Some(Rank::Start));
		assert_eq!(rank("te", "My terminal"), Some(Rank::WordStart));
		assert_eq!(rank("te", "Notes"), Some(Rank::Inside));
		assert_eq!(rank("te", "That one game"), Some(Rank::Scattered));
		assert_eq!(rank("te", "Task manager"), Some(Rank::Scattered));
		assert!(Rank::Start < Rank::WordStart && Rank::Inside < Rank::Scattered);
	}

	#[test]
	fn words_start_at_signs_and_capitals() {
		assert_eq!(rank("drive", "OneDrive"), Some(Rank::WordStart));
		assert_eq!(rank("report", "2026_report.pdf"), Some(Rank::WordStart));
		assert_eq!(rank("ox", "Firefox"), Some(Rank::Inside));
	}

	#[test]
	fn scattered_letters_start_at_a_word_and_stay_close() {
		assert_eq!(matched("te", "That one game"), [0, 7]);
		assert_eq!(matched("te", "Task manager"), [0, 10]);
		assert_eq!(matched("vsc", "Visual Studio Code"), [0, 7, 14]);
	}

	#[test]
	fn ignores_case_and_accents() {
		assert_eq!(matched("zolw", "Żółw"), [0, 1, 2, 3]);
		assert_eq!(matched("ŻÓŁW", "zolw"), [0, 1, 2, 3]);
		assert_eq!(rank("strasse", "Straße"), Some(Rank::Start));
		// The same letter written as two characters.
		assert_eq!(rank("cafe", "Cafe\u{301}"), Some(Rank::Start));
	}

	#[test]
	fn positions_are_chars_not_bytes() {
		assert_eq!(matched("gra", "Moja żółta gra"), [11, 12, 13]);
		assert_eq!(matched("b", "日本 b"), [3]);
	}

	#[test]
	fn a_letter_for_two_is_marked_once() {
		assert_eq!(matched("strasse", "Straße"), [0, 1, 2, 3, 4, 5]);
	}

	#[test]
	fn spaces_match_words_in_any_order() {
		assert_eq!(
			matched("editor text", "Text editor"),
			[0, 1, 2, 3, 5, 6, 7, 8, 9, 10]
		);
		assert_eq!(rank("editor text", "Text editor"), Some(Rank::WordStart));
		assert_eq!(rank("text ed", "Text editor"), Some(Rank::Start));
		assert_eq!(rank("text foo", "Text editor"), None);
	}

	#[test]
	fn prefers_the_best_place() {
		assert_eq!(matched("no", "Piano notes"), [6, 7]);
	}

	#[test]
	fn a_boost_never_beats_a_better_rank() {
		let (start, word) = (find("te", "Term").unwrap(), find("te", "My term").unwrap());
		assert!(start.score(0) > word.score(u32::MAX));
		assert!(word.score(5) > word.score(4));
	}

	#[test]
	fn no_match_is_none() {
		assert_eq!(rank("xyz", "Terminal"), None);
		assert_eq!(rank("terminals", "Terminal"), None);
		assert_eq!(rank("et", "Te"), None);
	}

	#[test]
	fn empty_query_matches_all_without_positions() {
		for query in ["", "  "] {
			assert_eq!(matched(query, "Terminal"), []);
		}
	}

	#[test]
	#[cfg_attr(debug_assertions, ignore)]
	fn matching_5000_names_is_quick() {
		let names: Vec<_> = (0..5000)
			.map(|n| format!("Some program number {n}"))
			.collect();
		let start = std::time::Instant::now();
		let found = names.iter().filter(|n| find("spn9", n).is_some()).count();
		assert!(found > 0);
		assert!(start.elapsed().as_millis() < 16, "{:?}", start.elapsed());
	}
}
