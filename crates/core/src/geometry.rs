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
}
