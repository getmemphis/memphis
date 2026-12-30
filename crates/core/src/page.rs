//! What the pages of quick settings have in common: a list that scrolls and
//! steps that open from it.

use std::ops::Range;

use crate::quick::{Area, MOST_HEIGHT, Target, WIDTH};

/// Below the list.
pub const BOTTOM: f32 = 8.0;

pub trait Page {
	/// Which step is open. 0 is the list.
	fn step(&self) -> usize;
	/// What should have the keyboard when the step begins.
	fn first_focus(&self) -> Option<Target>;
	/// The main button of a step.
	fn go_target(&self) -> Target;
	fn back_target(&self) -> Target;
	fn error(&self) -> Option<String>;
	/// Moves the list, `by` lines down.
	fn scroll(&mut self, by: i32);
	/// Moves the list until this is on screen.
	fn reveal(&mut self, target: Target);
	/// Whatever can be chosen in the list, on screen or not.
	fn choices(&self) -> Vec<Target>;
	fn ask_forget(&mut self, target: Target);
}

pub fn area(x: f32, y: f32, w: f32, h: f32) -> Area {
	Area { x, y, w, h }
}

/// A list with lines of different heights that begins at `top`.
pub struct Lines {
	pub heights: Vec<f32>,
	pub top: f32,
}

impl Lines {
	fn fit<'a>(&self, heights: impl Iterator<Item = &'a f32>) -> usize {
		let mut room = MOST_HEIGHT - BOTTOM - self.top;
		let fits = heights.take_while(|h| {
			room -= **h;
			room >= 0.0
		});
		fits.count()
	}

	/// Which lines are on screen, beginning with the first.
	pub fn shown(&self, first: usize) -> Range<usize> {
		let first = first.min(self.heights.len());
		first..first + self.fit(self.heights[first..].iter())
	}

	/// The first line when scrolled to the end.
	pub fn last_first(&self) -> usize {
		self.heights.len() - self.fit(self.heights.iter().rev())
	}

	pub fn scrolled(&self, first: usize, by: i32) -> usize {
		(first as i32 + by).clamp(0, self.last_first() as i32) as usize
	}

	/// The first line, so that the one `at` is on screen. `heading` is
	/// whether there is one above.
	pub fn revealed(&self, mut first: usize, at: usize, heading: bool) -> usize {
		if at < first {
			first = at - usize::from(heading && at > 0);
		}
		while first < at && !self.shown(first).contains(&at) {
			first += 1;
		}
		first
	}

	/// How far the list is scrolled. `bottom` is that of the last line.
	pub fn thumb(&self, shown: &Range<usize>, bottom: f32) -> Option<Area> {
		let count = self.heights.len();
		let (top, all) = (self.top + 8.0, bottom - self.top - 16.0);
		let share = |n: usize| all * n as f32 / count as f32;
		(shown.len() < count).then(|| {
			area(
				WIDTH - 7.0,
				top + share(shown.start),
				3.0,
				share(shown.len()),
			)
		})
	}
}
