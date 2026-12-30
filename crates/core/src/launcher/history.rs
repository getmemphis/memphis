//! What was opened from the launcher.

/// The least used entries are forgotten.
const MAX: usize = 500;
/// After this many seconds, opening something counts half.
const HALF_LIFE: f64 = 14.0 * 24.0 * 3600.0;

/// Newest first.
#[derive(Clone, Default)]
pub struct History {
	entries: Vec<Opened>,
}

#[derive(Clone)]
struct Opened {
	id: String,
	/// Seconds since 1970.
	last: u64,
	/// How often, with older times counting less. As of `last`.
	uses: f64,
}

impl History {
	/// Skips lines that make no sense.
	pub fn parse(text: &str) -> Self {
		let mut entries: Vec<Opened> = Vec::new();
		for line in text.lines() {
			let mut parts = line.splitn(3, ' ');
			let mut next = || parts.next();
			let (Some(last), Some(uses), Some(id)) = (next(), next(), next()) else {
				continue;
			};
			let (Ok(last), Ok(uses)) = (last.parse(), uses.parse::<f64>()) else {
				continue;
			};
			if uses.is_finite()
				&& uses > 0.0
				&& !id.is_empty()
				&& entries.iter().all(|e| e.id != id)
			{
				entries.push(Opened {
					id: id.into(),
					last,
					uses,
				});
			}
		}
		entries.truncate(MAX);
		Self { entries }
	}

	/// One line for each: when, how often, what.
	pub fn to_text(&self) -> String {
		let line = |e: &Opened| format!("{} {} {}\n", e.last, e.uses, e.id);
		self.entries.iter().map(line).collect()
	}

	pub fn opened(&mut self, id: &str, now: u64) {
		if id.contains(['\n', '\r']) {
			return;
		}
		let place = self.entries.iter().position(|e| e.id == id);
		let uses = place.map_or(0.0, |at| self.entries.remove(at).uses_at(now));
		let entry = Opened {
			id: id.into(),
			last: now,
			uses: uses + 1.0,
		};
		self.entries.insert(0, entry);
		if self.entries.len() > MAX {
			let least = (1..self.entries.len())
				.rev()
				.min_by(|a, b| {
					let uses = |at: usize| self.entries[at].uses_at(now);
					uses(*a).total_cmp(&uses(*b))
				})
				.expect("there are more than MAX");
			self.entries.remove(least);
		}
	}

	pub fn last(&self) -> Option<&str> {
		self.entries.first().map(|e| e.id.as_str())
	}

	/// From 0 to 999, for sorting results.
	pub fn boost(&self, id: &str, now: u64) -> u32 {
		let Some(entry) = self.entries.iter().find(|e| e.id == id) else {
			return 0;
		};
		let uses = entry.uses_at(now);
		(uses / (uses + 4.0) * 999.0).ceil() as u32
	}

	/// The last one first, then the most used.
	pub fn favourites(&self, now: u64) -> Vec<&str> {
		let mut all: Vec<&Opened> = self.entries.iter().collect();
		if let Some((_, rest)) = all.split_first_mut() {
			rest.sort_by(|a, b| b.uses_at(now).total_cmp(&a.uses_at(now)));
		}
		all.iter().map(|e| e.id.as_str()).collect()
	}
}

impl Opened {
	fn uses_at(&self, now: u64) -> f64 {
		let age = now.saturating_sub(self.last) as f64;
		self.uses * 0.5f64.powf(age / HALF_LIFE)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const DAY: u64 = 24 * 3600;
	const NOW: u64 = 1000 * DAY;

	#[test]
	fn often_and_recent_beats_often_and_old() {
		let mut h = History::default();
		for _ in 0..5 {
			h.opened("old", NOW - 90 * DAY);
			h.opened("new", NOW - DAY);
		}
		h.opened("once", NOW);
		let boost = |id| h.boost(id, NOW);
		assert!(boost("new") > boost("once"));
		assert!(boost("once") > boost("old"));
		assert!(boost("old") > 0);
		assert_eq!(boost("never"), 0);
		assert_eq!(h.favourites(NOW), ["once", "new", "old"]);
	}

	#[test]
	fn a_boost_stays_below_1000() {
		let mut h = History::default();
		(0..5000).for_each(|_| h.opened("a", NOW));
		assert!((900..1000).contains(&h.boost("a", NOW)));
	}

	#[test]
	fn last_is_the_newest() {
		let mut h = History::default();
		assert_eq!(h.last(), None);
		h.opened("a", NOW);
		h.opened("b", NOW);
		assert_eq!(h.last(), Some("b"));
		// The clock was set back.
		h.opened("a", NOW - 9 * DAY);
		assert_eq!(h.last(), Some("a"));
	}

	#[test]
	fn survives_saving() {
		let mut h = History::default();
		h.opened("app:Some App!x", NOW - DAY);
		h.opened("file:C:\\Żółw \"1\".txt", NOW);
		h.opened("file:C:\\Żółw \"1\".txt", NOW);
		let again = History::parse(&h.to_text());
		assert_eq!(again.favourites(NOW), h.favourites(NOW));
		for id in h.favourites(NOW) {
			assert_eq!(again.boost(id, NOW), h.boost(id, NOW), "{id}");
		}
	}

	#[test]
	fn broken_lines_are_skipped() {
		let h = History::parse(
			"\0\0\nx y z\n5 1 app:a\n5\n5 NaN app:b\n5 -1 app:c\n6 inf app:d\n5 1 \n5 1 app:a\n",
		);
		assert_eq!(h.favourites(NOW), ["app:a"]);
		assert!(History::parse("").favourites(NOW).is_empty());
	}

	#[test]
	fn forgets_the_least_used() {
		let mut h = History::default();
		h.opened("often", NOW);
		h.opened("often", NOW);
		(0..600).for_each(|n| h.opened(&format!("once {n}"), NOW + 1 + n));
		let all = h.favourites(NOW + 600);
		assert_eq!(all.len(), MAX);
		assert!(all.contains(&"often") && all.contains(&"once 599") && !all.contains(&"once 0"));
	}
}
