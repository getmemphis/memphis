use crate::geometry::{Rect, WindowId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
	Third,
	Half,
	TwoThirds,
	Full,
	Pixels(i32),
}

impl Width {
	/// Pixels for a column, sized so that presets and gaps add up exactly.
	pub fn resolve(self, area_w: i32, gap: i32) -> i32 {
		let room = area_w - gap;
		let width = match self {
			Self::Third => room / 3,
			Self::Half => room / 2,
			Self::TwoThirds => room * 2 / 3,
			Self::Full => room,
			Self::Pixels(width) => return width.min(room - gap),
		};
		width - gap
	}

	pub fn next_preset(self) -> Self {
		match self {
			Self::Half => Self::TwoThirds,
			Self::TwoThirds => Self::Third,
			_ => Self::Half,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
	Left,
	Right,
}

#[derive(Debug)]
struct Column {
	window: WindowId,
	/// What the user asked for.
	width: Width,
	/// What the program insists on instead.
	actual: Option<i32>,
}

impl Column {
	fn pixels(&self, area_w: i32, gap: i32) -> i32 {
		self.actual.unwrap_or(self.width.resolve(area_w, gap))
	}
}

/// The columns of one workspace, side by side, wider than the screen if
/// needed. Scrolls just enough to show the focused one.
#[derive(Debug, Default)]
pub struct Strip {
	columns: Vec<Column>,
	focused: usize,
	offset: i32,
}

impl Strip {
	/// Adds a column right of the focused one and focuses it.
	pub fn insert(&mut self, window: WindowId, width: Width) {
		let at = (self.focused + 1).min(self.columns.len());
		let column = Column {
			window,
			width,
			actual: None,
		};
		self.columns.insert(at, column);
		self.focused = at;
	}

	/// The right neighbour takes over focus, or the left one at the end.
	pub fn remove(&mut self, window: WindowId) -> bool {
		let Some(at) = self.position(window) else {
			return false;
		};
		self.columns.remove(at);
		if at < self.focused || self.focused == self.columns.len() {
			self.focused = self.focused.saturating_sub(1);
		}
		true
	}

	pub fn focus(&mut self, window: WindowId) -> bool {
		let at = self.position(window);
		self.focused = at.unwrap_or(self.focused);
		at.is_some()
	}

	pub fn focus_side(&mut self, side: Side) {
		self.focused = self.neighbour(side);
	}

	pub fn move_focused(&mut self, side: Side) {
		let to = self.neighbour(side);
		if to != self.focused {
			self.columns.swap(self.focused, to);
			self.focused = to;
		}
	}

	pub fn set_width(&mut self, window: WindowId, width: Width) {
		if let Some(at) = self.position(window) {
			self.columns[at].width = width;
			self.columns[at].actual = None;
		}
	}

	/// The program refused its width and has this one instead.
	pub fn set_actual(&mut self, window: WindowId, pixels: i32) {
		if let Some(at) = self.position(window) {
			self.columns[at].actual = Some(pixels);
		}
	}

	/// Programs may accept other widths now, for example on another monitor.
	pub fn forget_actual(&mut self) {
		for column in &mut self.columns {
			column.actual = None;
		}
	}

	pub fn pixels(&self, window: WindowId, area_w: i32, gap: i32) -> Option<i32> {
		self.position(window)
			.map(|at| self.columns[at].pixels(area_w, gap))
	}

	pub fn width(&self, window: WindowId) -> Option<Width> {
		self.position(window).map(|at| self.columns[at].width)
	}

	pub fn focused(&self) -> Option<WindowId> {
		self.columns.get(self.focused).map(|c| c.window)
	}

	pub fn windows(&self) -> impl Iterator<Item = WindowId> {
		self.columns.iter().map(|c| c.window)
	}

	/// Where every column goes. Some may lie outside `area`.
	pub fn place(&mut self, area: Rect, gap: i32) -> Vec<(WindowId, Rect)> {
		let mut x = gap;
		let mut placed: Vec<_> = self
			.columns
			.iter()
			.map(|column| {
				let w = column.pixels(area.w, gap);
				let rect = Rect::new(x, area.y + gap, w, area.h - 2 * gap);
				x += w + gap;
				(column.window, rect)
			})
			.collect();

		self.offset = self.offset.clamp(0, (x - area.w).max(0));
		if let Some((_, focused)) = placed.get(self.focused) {
			let (left, right) = (focused.x - gap, focused.right() + gap);
			// Whatever doesn't fit is cut off on the right.
			self.offset = self.offset.max(right - area.w).min(left);
		}
		for (_, rect) in &mut placed {
			rect.x += area.x - self.offset;
		}
		placed
	}

	fn position(&self, window: WindowId) -> Option<usize> {
		self.columns.iter().position(|c| c.window == window)
	}

	fn neighbour(&self, side: Side) -> usize {
		match side {
			Side::Left => self.focused.saturating_sub(1),
			Side::Right => (self.focused + 1).min(self.columns.len().saturating_sub(1)),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const AREA: Rect = Rect::new(0, 0, 1920, 1040);

	fn strip(widths: &[Width]) -> Strip {
		let mut strip = Strip::default();
		for (i, width) in widths.iter().enumerate() {
			strip.insert(i as WindowId + 1, *width);
		}
		strip
	}

	fn xs(strip: &mut Strip) -> Vec<i32> {
		strip.place(AREA, 10).iter().map(|(_, r)| r.x).collect()
	}

	fn order(strip: &Strip) -> Vec<WindowId> {
		strip.windows().collect()
	}

	#[test]
	fn presets_fill_the_area_exactly() {
		assert_eq!(Width::Half.resolve(1920, 10), 945);
		assert_eq!(Width::Third.resolve(1920, 10), 626);
		assert_eq!(Width::TwoThirds.resolve(1920, 10), 1263);
		assert_eq!(Width::Full.resolve(1920, 10), 1900);
		assert_eq!(Width::Pixels(700).resolve(1920, 10), 700);
		assert_eq!(Width::Pixels(3000).resolve(1920, 10), 1900);
	}

	#[test]
	fn presets_cycle() {
		assert_eq!(Width::Third.next_preset(), Width::Half);
		assert_eq!(Width::Half.next_preset(), Width::TwoThirds);
		assert_eq!(Width::TwoThirds.next_preset(), Width::Third);
		assert_eq!(Width::Full.next_preset(), Width::Half);
		assert_eq!(Width::Pixels(9).next_preset(), Width::Half);
	}

	#[test]
	fn one_window_starts_left() {
		let placed = strip(&[Width::Half]).place(AREA, 10);
		assert_eq!(placed, [(1, Rect::new(10, 10, 945, 1020))]);
	}

	#[test]
	fn scrolls_to_the_newest_window() {
		assert_eq!(xs(&mut strip(&[Width::Half; 3])), [-945, 10, 965]);
	}

	#[test]
	fn inserts_right_of_focus() {
		let mut s = strip(&[Width::Third; 3]);
		s.focus(1);
		s.insert(9, Width::Third);
		assert_eq!(order(&s), [1, 9, 2, 3]);
		assert_eq!(s.focused(), Some(9));
	}

	#[test]
	fn scrolls_only_as_needed() {
		let mut s = strip(&[Width::Half; 3]);
		s.place(AREA, 10);
		s.focus(2);
		assert_eq!(xs(&mut s), [-945, 10, 965]);
		s.focus(1);
		assert_eq!(xs(&mut s), [10, 965, 1920]);
	}

	#[test]
	fn no_empty_space_after_closing_the_last_column() {
		let mut s = strip(&[Width::Half; 3]);
		s.place(AREA, 10);
		assert!(s.remove(3));
		assert_eq!(xs(&mut s), [10, 965]);
	}

	#[test]
	fn closing_focuses_the_right_neighbour_then_the_left() {
		let mut s = strip(&[Width::Half; 3]);
		s.focus(2);
		s.remove(2);
		assert_eq!(s.focused(), Some(3));
		s.remove(3);
		assert_eq!(s.focused(), Some(1));
		s.remove(1);
		assert_eq!(s.focused(), None);
		assert!(!s.remove(1));
		assert!(s.place(AREA, 10).is_empty());
	}

	#[test]
	fn closing_another_column_keeps_focus() {
		let mut s = strip(&[Width::Half; 3]);
		s.remove(1);
		assert_eq!(s.focused(), Some(3));
	}

	#[test]
	fn too_wide_column_is_left_aligned() {
		let mut s = strip(&[Width::Half; 2]);
		s.set_actual(2, 3000);
		assert_eq!(xs(&mut s), [-945, 10]);
	}

	#[test]
	fn focus_and_move_stop_at_the_ends() {
		let mut s = strip(&[Width::Half; 3]);
		s.focus_side(Side::Right);
		assert_eq!(s.focused(), Some(3));
		s.move_focused(Side::Right);
		assert_eq!(order(&s), [1, 2, 3]);
		s.move_focused(Side::Left);
		assert_eq!(order(&s), [1, 3, 2]);
		s.move_focused(Side::Left);
		s.move_focused(Side::Left);
		assert_eq!(order(&s), [3, 1, 2]);
		assert_eq!(s.focused(), Some(3));
		s.focus_side(Side::Left);
		assert_eq!(s.focused(), Some(3));
	}

	#[test]
	fn width_changes_one_column() {
		let mut s = strip(&[Width::Half; 2]);
		s.set_width(1, Width::Third);
		assert_eq!(s.width(1), Some(Width::Third));
		assert_eq!(s.width(2), Some(Width::Half));
		assert_eq!(s.width(7), None);
	}

	#[test]
	fn works_on_an_area_not_at_the_origin() {
		let placed = strip(&[Width::Half]).place(Rect::new(-1920, 200, 1920, 1040), 10);
		assert_eq!(placed[0].1, Rect::new(-1910, 210, 945, 1020));
	}
}
