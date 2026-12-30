use std::collections::HashSet;

use super::Entry;

/// The results, the part of them on screen and the selected one.
pub struct List {
	/// Which text the results belong to.
	query: u64,
	rows: usize,
	entries: Vec<Entry>,
	ids: HashSet<String>,
	selected: usize,
	top: usize,
}

impl List {
	/// `rows` fit on screen.
	pub fn new(rows: usize) -> Self {
		Self {
			query: 0,
			rows: rows.max(1),
			entries: Vec::new(),
			ids: HashSet::new(),
			selected: 0,
			top: 0,
		}
	}

	/// Forgets everything, for a new text.
	pub fn start(&mut self, query: u64) {
		self.query = query;
		self.entries.clear();
		self.ids.clear();
		self.selected = 0;
		self.top = 0;
	}

	/// Puts more results below the ones already there. Those stay where they
	/// are, so nothing moves away under the user's fingers.
	pub fn add(&mut self, query: u64, mut entries: Vec<Entry>) {
		if query != self.query {
			return;
		}
		entries.sort_by(|a, b| {
			(a.group.cmp(&b.group))
				.then(b.score.cmp(&a.score))
				.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
		});
		entries.retain(|e| self.ids.insert(e.id.clone()));
		self.entries.append(&mut entries);
	}

	pub fn visible(&self) -> &[Entry] {
		let end = (self.top + self.rows).min(self.entries.len());
		&self.entries[self.top..end]
	}

	pub fn selected(&self) -> Option<&Entry> {
		self.entries.get(self.selected)
	}

	/// Counted from the first visible row.
	pub fn selected_row(&self) -> usize {
		self.selected - self.top
	}

	pub fn count(&self) -> usize {
		self.entries.len()
	}

	/// Moves the selection, negative is up.
	pub fn step(&mut self, by: isize) {
		let last = self.entries.len().saturating_sub(1);
		self.selected = self.selected.saturating_add_signed(by).min(last);
		let highest = (self.selected + 1).saturating_sub(self.rows);
		self.top = self.top.clamp(highest, self.selected);
	}

	pub fn page(&mut self, by: isize) {
		self.step(by * self.rows as isize);
	}

	/// Moves the visible part. The selection comes along if it has to.
	pub fn scroll(&mut self, by: isize) {
		let lowest = self.entries.len().saturating_sub(self.rows);
		self.top = self.top.saturating_add_signed(by).min(lowest);
		self.selected = self.selected.clamp(self.top, self.top + self.rows - 1);
	}

	/// Selects a visible row, if there is something in it.
	pub fn select_row(&mut self, row: usize) -> bool {
		let exists = row < self.visible().len();
		if exists {
			self.selected = self.top + row;
		}
		exists
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::launcher::{Group, Icon};

	fn entry(name: &str, group: Group, score: u32) -> Entry {
		Entry {
			id: name.into(),
			name: name.into(),
			detail: String::new(),
			icon: Icon::Tile("search"),
			group,
			matched: Vec::new(),
			score,
		}
	}

	fn apps(names: &[&str]) -> Vec<Entry> {
		names.iter().map(|n| entry(n, Group::Apps, 0)).collect()
	}

	fn list(rows: usize, names: &[&str]) -> List {
		let mut list = List::new(rows);
		list.start(1);
		list.add(1, apps(names));
		list
	}

	fn shown(list: &List) -> Vec<&str> {
		list.visible().iter().map(|e| e.name.as_str()).collect()
	}

	fn chosen(list: &List) -> &str {
		&list.selected().unwrap().name
	}

	#[test]
	fn the_alphabet_ignores_case() {
		let mut list = List::new(6);
		let entry = |name: &str| Entry {
			id: name.into(),
			name: name.into(),
			detail: String::new(),
			icon: super::super::Icon::Tile("folder"),
			group: super::super::Group::Apps,
			matched: Vec::new(),
			score: 0,
		};
		list.add(0, ["Zebra", "iSCSI", "Paint"].map(entry).to_vec());
		let names: Vec<_> = list.visible().iter().map(|e| e.name.as_str()).collect();
		assert_eq!(names, ["iSCSI", "Paint", "Zebra"]);
	}

	#[test]
	fn sorts_by_group_then_score_then_name() {
		let mut list = List::new(9);
		list.start(1);
		list.add(
			1,
			vec![
				entry("file", Group::Files, 900),
				entry("b", Group::Apps, 5),
				entry("a", Group::Apps, 5),
				entry("best", Group::Apps, 9),
			],
		);
		assert_eq!(shown(&list), ["best", "a", "b", "file"]);
		assert_eq!(chosen(&list), "best");
	}

	#[test]
	fn late_results_go_below_what_is_shown() {
		let mut list = list(9, &["b", "c"]);
		list.add(1, vec![entry("a", Group::Apps, 999)]);
		assert_eq!(shown(&list), ["b", "c", "a"]);
	}

	#[test]
	fn late_results_never_move_the_selection() {
		let mut list = list(9, &["b", "c"]);
		list.step(1);
		list.add(1, vec![entry("a", Group::Apps, 999)]);
		assert_eq!((chosen(&list), list.selected_row()), ("c", 1));
	}

	#[test]
	fn results_of_an_old_text_are_dropped() {
		let mut list = list(9, &["a"]);
		list.start(2);
		list.add(1, apps(&["old"]));
		assert_eq!(list.count(), 0);
		assert!(list.selected().is_none());
		list.add(2, apps(&["new"]));
		assert_eq!(chosen(&list), "new");
	}

	#[test]
	fn first_entry_is_selected_after_typing() {
		let mut list = list(2, &["a", "b", "c"]);
		list.step(2);
		list.start(2);
		list.add(2, apps(&["d", "e", "f"]));
		assert_eq!((chosen(&list), shown(&list)), ("d", vec!["d", "e"]));
	}

	#[test]
	fn same_id_shows_once() {
		let mut list = list(9, &["a", "a", "b"]);
		list.add(1, apps(&["b", "c"]));
		assert_eq!(shown(&list), ["a", "b", "c"]);
	}

	#[test]
	fn selection_stops_at_both_ends() {
		let mut list = list(2, &["a", "b", "c"]);
		list.step(-1);
		assert_eq!(chosen(&list), "a");
		list.step(9);
		assert_eq!((chosen(&list), shown(&list)), ("c", vec!["b", "c"]));
		list.step(-1);
		assert_eq!((chosen(&list), list.selected_row()), ("b", 0));
	}

	#[test]
	fn pages() {
		let mut list = list(2, &["a", "b", "c", "d", "e"]);
		list.page(1);
		assert_eq!(chosen(&list), "c");
		list.page(5);
		assert_eq!(chosen(&list), "e");
		list.page(-1);
		assert_eq!(chosen(&list), "c");
	}

	#[test]
	fn scrolling_keeps_the_selection_visible() {
		let mut list = list(2, &["a", "b", "c", "d"]);
		list.scroll(1);
		assert_eq!((chosen(&list), shown(&list)), ("b", vec!["b", "c"]));
		list.scroll(9);
		assert_eq!((chosen(&list), shown(&list)), ("c", vec!["c", "d"]));
		list.step(1);
		list.scroll(-9);
		assert_eq!((chosen(&list), shown(&list)), ("b", vec!["a", "b"]));
	}

	#[test]
	fn rows_can_be_selected() {
		let mut list = list(3, &["a", "b"]);
		assert!(list.select_row(1));
		assert_eq!(chosen(&list), "b");
		assert!(!list.select_row(2));
		assert_eq!(chosen(&list), "b");
	}

	#[test]
	fn nothing_works_on_an_empty_list() {
		let mut list = List::new(6);
		list.step(1);
		list.page(-1);
		list.scroll(3);
		assert!(!list.select_row(0));
		assert!(list.selected().is_none() && list.visible().is_empty());
	}
}
