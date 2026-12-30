use std::ops::Range;

/// Longer texts are cut off.
const MAX_CHARS: usize = 1000;

/// A line of text that can be edited.
#[derive(Default)]
pub struct Field {
	text: String,
	/// Byte positions. The selection lies between them.
	cursor: usize,
	anchor: usize,
}

/// Where the cursor goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jump {
	Left,
	Right,
	WordLeft,
	WordRight,
	Home,
	End,
	/// A byte position, from a click.
	To(usize),
}

impl Field {
	pub fn text(&self) -> &str {
		&self.text
	}

	pub fn cursor(&self) -> usize {
		self.cursor
	}

	pub fn selection(&self) -> Range<usize> {
		self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
	}

	pub fn selected(&self) -> &str {
		&self.text[self.selection()]
	}

	pub fn clear(&mut self) {
		*self = Self::default();
	}

	pub fn select_all(&mut self) {
		self.anchor = 0;
		self.cursor = self.text.len();
	}

	/// Replaces the selection.
	pub fn insert(&mut self, text: &str) {
		let selection = self.selection();
		let kept = self.text.chars().count() - self.selected().chars().count();
		let text: String = text
			.replace("\r\n", " ")
			.chars()
			.map(|c| if "\r\n\t".contains(c) { ' ' } else { c })
			.filter(|c| !c.is_control())
			.take(MAX_CHARS.saturating_sub(kept))
			.collect();
		self.text.replace_range(selection.clone(), &text);
		self.cursor = selection.start + text.len();
		self.anchor = self.cursor;
	}

	pub fn jump(&mut self, to: Jump, select: bool) {
		let selection = self.selection();
		self.cursor = match to {
			Jump::Left if !select && !selection.is_empty() => selection.start,
			Jump::Right if !select && !selection.is_empty() => selection.end,
			_ => self.target(to),
		};
		if !select {
			self.anchor = self.cursor;
		}
	}

	/// Removes the selection, or everything up to `to` if there is none.
	pub fn remove(&mut self, to: Jump) {
		if self.selection().is_empty() {
			self.anchor = self.target(to);
		}
		self.insert("");
	}

	fn target(&self, to: Jump) -> usize {
		let end = self.text.len();
		let (before, after) = self.text.split_at(self.cursor);
		let space = |c: char| !c.is_alphanumeric();
		match to {
			Jump::Home => 0,
			Jump::End => end,
			Jump::Left => self.stops().rfind(|s| *s < self.cursor).unwrap_or(0),
			Jump::Right => self.stops().find(|s| *s > self.cursor).unwrap_or(end),
			Jump::To(at) => self.stops().rfind(|s| *s <= at).unwrap_or(0),
			Jump::WordLeft => before
				.trim_end_matches(space)
				.trim_end_matches(char::is_alphanumeric)
				.len(),
			Jump::WordRight => {
				let rest = after
					.trim_start_matches(char::is_alphanumeric)
					.trim_start_matches(space);
				end - rest.len()
			}
		}
	}

	/// Where the cursor may be: not inside of what looks like one character.
	fn stops(&self) -> impl DoubleEndedIterator<Item = usize> {
		let mut stops = Vec::new();
		let mut before = ' ';
		let mut flag_letters = 0;
		for (at, c) in self.text.char_indices() {
			let flag = ('\u{1f1e6}'..='\u{1f1ff}').contains(&c);
			let joined = before == JOINER || extends(c) || flag && flag_letters % 2 == 1;
			flag_letters = if flag { flag_letters + 1 } else { 0 };
			if at == 0 || !joined {
				stops.push(at);
			}
			before = c;
		}
		stops.push(self.text.len());
		stops.into_iter()
	}
}

const JOINER: char = '\u{200d}';

/// Belongs to the character before it: accents, emoji styles, skin tones.
fn extends(c: char) -> bool {
	matches!(c, '\u{300}'..='\u{36f}' | JOINER | '\u{fe00}'..='\u{fe0f}' | '\u{20e3}' | '\u{1f3fb}'..='\u{1f3ff}')
}

#[cfg(test)]
mod tests {
	use super::*;

	fn field(text: &str) -> Field {
		let mut field = Field::default();
		field.insert(text);
		field
	}

	#[test]
	fn typing_and_removing() {
		let mut f = field("ab");
		f.insert("ł");
		assert_eq!((f.text(), f.cursor()), ("abł", 4));
		f.jump(Jump::Left, false);
		f.remove(Jump::Left);
		assert_eq!((f.text(), f.cursor()), ("ał", 1));
		f.remove(Jump::Right);
		f.remove(Jump::Right);
		assert_eq!(f.text(), "a");
		f.clear();
		f.remove(Jump::Left);
		assert_eq!((f.text(), f.cursor()), ("", 0));
	}

	#[test]
	fn words() {
		let mut f = field("one two.txt  three");
		f.jump(Jump::WordLeft, false);
		assert_eq!(f.cursor(), 13);
		f.jump(Jump::WordLeft, false);
		assert_eq!(f.cursor(), 8);
		f.remove(Jump::WordLeft);
		assert_eq!(f.text(), "one txt  three");
		f.jump(Jump::Home, false);
		f.jump(Jump::WordRight, false);
		assert_eq!(f.cursor(), 4);
		f.jump(Jump::WordRight, true);
		assert_eq!(f.selected(), "txt  ");
	}

	#[test]
	fn replacing_a_selection() {
		let mut f = field("hello");
		f.jump(Jump::Left, true);
		f.jump(Jump::Left, true);
		assert_eq!(f.selected(), "lo");
		f.insert("p");
		assert_eq!((f.text(), f.selected()), ("help", ""));
		f.select_all();
		assert_eq!(f.selected(), "help");
		f.remove(Jump::Right);
		assert_eq!(f.text(), "");
	}

	#[test]
	fn arrows_leave_a_selection_at_its_side() {
		let mut f = field("hello");
		f.select_all();
		f.jump(Jump::Left, false);
		assert_eq!((f.cursor(), f.selected()), (0, ""));
		f.select_all();
		f.jump(Jump::Right, false);
		assert_eq!((f.cursor(), f.selected()), (5, ""));
	}

	#[test]
	fn never_splits_a_character() {
		// An accent of its own, a family, a skin tone and a flag.
		for one in ["e\u{301}", "👩\u{200d}👧", "👍🏽", "🇵🇱", "❤\u{fe0f}"] {
			let mut f = field(&format!("a{one}b"));
			f.jump(Jump::Left, false);
			f.remove(Jump::Left);
			assert_eq!(f.text(), "ab", "{one}");
			let mut f = field(&format!("a{one}b"));
			f.jump(Jump::Home, false);
			f.jump(Jump::Right, false);
			f.remove(Jump::Right);
			assert_eq!(f.text(), "ab", "{one}");
		}
		let mut f = field("ał");
		f.jump(Jump::To(2), false);
		assert_eq!(f.cursor(), 1);
		f.jump(Jump::To(99), false);
		assert_eq!(f.cursor(), 3);
	}

	#[test]
	fn newlines_become_spaces() {
		assert_eq!(field("a\r\nb\tc\u{7}").text(), "a b c");
	}

	#[test]
	fn long_texts_are_cut() {
		assert_eq!(field(&"ł".repeat(5000)).text().chars().count(), MAX_CHARS);
	}
}
