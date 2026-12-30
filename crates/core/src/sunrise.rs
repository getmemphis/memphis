//! The sun in the brightness popup. Its canvas is 200 by 108.

use std::f32::consts::PI;

use crate::svg::Point;

pub const RADIUS: f32 = 34.0;
pub const HORIZON: f32 = 100.0;
/// Where the stripes across the sun begin, below its center, and their heights.
pub const STRIPES: [(f32, f32); 3] = [(6.0, 3.0), (15.0, 4.0), (25.0, 5.0)];

/// The brighter, the higher.
pub fn center(percent: u8) -> Point {
	(100.0, HORIZON - 0.47 * f32::from(percent.min(100)))
}

/// Both ends of each ray, from left to right.
pub fn rays(percent: u8) -> [(Point, Point); 7] {
	let (x, y) = center(percent);
	[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0].map(|n| {
		let (sin, cos) = (n * PI / 6.0).sin_cos();
		let at = |r: f32| (x - r * cos, y - r * sin);
		(at(44.0), at(58.0))
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn near(a: Point, b: Point) -> bool {
		(a.0 - b.0).abs() < 0.06 && (a.1 - b.1).abs() < 0.06
	}

	#[test]
	fn looks_like_the_mockup() {
		assert!(near(center(80), (100.0, 62.4)));
		let rays = rays(80);
		assert!(near(rays[0].0, (56.0, 62.4)) && near(rays[0].1, (42.0, 62.4)));
		assert!(near(rays[1].0, (61.9, 40.4)) && near(rays[1].1, (49.8, 33.4)));
		assert!(near(rays[6].0, (144.0, 62.4)) && near(rays[6].1, (158.0, 62.4)));
	}

	#[test]
	fn rises_from_the_horizon() {
		assert_eq!(center(0).1, HORIZON);
		assert!(center(100).1 < center(50).1);
		assert_eq!(center(255), center(100));
	}
}
