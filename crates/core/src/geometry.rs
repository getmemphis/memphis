/// A window handle, as a plain number.
pub type WindowId = isize;

/// Screen pixels. `right` and `bottom` are just outside the rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
	pub x: i32,
	pub y: i32,
	pub w: i32,
	pub h: i32,
}

impl Rect {
	pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
		Self { x, y, w, h }
	}

	pub const fn right(&self) -> i32 {
		self.x + self.w
	}

	pub const fn bottom(&self) -> i32 {
		self.y + self.h
	}

	pub fn intersects(&self, other: &Rect) -> bool {
		self.x < other.right()
			&& other.x < self.right()
			&& self.y < other.bottom()
			&& other.y < self.bottom()
	}

	/// Squared distance between the closest edges, 0 when touching.
	pub fn distance(&self, other: &Rect) -> i64 {
		let dx = (other.x - self.right()).max(self.x - other.right()).max(0);
		let dy = (other.y - self.bottom())
			.max(self.y - other.bottom())
			.max(0);
		i64::from(dx).pow(2) + i64::from(dy).pow(2)
	}

	/// The same size, centred on `area`. What is too large starts top left.
	pub fn centred_on(&self, area: &Rect) -> Rect {
		let x = area.x + ((area.w - self.w) / 2).max(0);
		let y = area.y + ((area.h - self.h) / 2).max(0);
		Rect::new(x, y, self.w, self.h)
	}

	/// The same size in `new`, as close to each side as it was in `old`.
	pub fn carried_over(&self, old: &Rect, new: &Rect) -> Rect {
		let along = |at: i32, size: i32, old: (i32, i32), new: (i32, i32)| {
			let (before, after) = ((old.1 - size).max(0), (new.1 - size).max(0));
			if before == 0 {
				return new.0 + after / 2;
			}
			let from_start = i64::from((at - old.0).clamp(0, before));
			let (before, after) = (i64::from(before), i64::from(after));
			new.0 + ((from_start * after + before / 2) / before) as i32
		};
		let x = along(self.x, self.w, (old.x, old.w), (new.x, new.w));
		let y = along(self.y, self.h, (old.y, old.h), (new.y, new.h));
		Rect::new(x, y, self.w, self.h)
	}

	pub fn contains(&self, other: &Rect) -> bool {
		self.x <= other.x
			&& self.y <= other.y
			&& self.right() >= other.right()
			&& self.bottom() >= other.bottom()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn touching_edges_do_not_intersect() {
		let a = Rect::new(0, 0, 10, 10);
		assert!(!a.intersects(&Rect::new(10, 0, 10, 10)));
		assert!(a.intersects(&Rect::new(9, 9, 10, 10)));
	}

	#[test]
	fn contains_itself_but_nothing_larger() {
		let a = Rect::new(0, 0, 10, 10);
		assert!(a.contains(&a));
		assert!(!a.contains(&Rect::new(0, 0, 11, 10)));
	}

	#[test]
	fn keeps_its_side_when_the_area_changes() {
		let (old, new) = (Rect::new(0, 0, 1920, 1040), Rect::new(100, 0, 1280, 680));
		let on = |x, y| Rect::new(x, y, 400, 240).carried_over(&old, &new);
		assert_eq!(on(0, 0), Rect::new(100, 0, 400, 240));
		assert_eq!(on(1520, 800), Rect::new(980, 440, 400, 240));
		assert_eq!(on(760, 400), Rect::new(540, 220, 400, 240));
		// Partly outside before, inside now.
		assert_eq!(on(-50, 900), Rect::new(100, 440, 400, 240));
		let wide = Rect::new(0, 10, 1920, 240).carried_over(&old, &new);
		assert_eq!((wide.x, wide.w), (100, 1920));
	}
}
