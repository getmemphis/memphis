//! The rainbow in the volume popup. Its canvas is 200 by 108.

use std::f32::consts::PI;

use crate::svg::{Point, Segment};

/// From the inside out. Each one stands for a fifth.
pub const RADII: [f32; 5] = [28.0, 43.0, 58.0, 73.0, 88.0];
const WIDTH: f32 = 11.0;
const CENTER: Point = (100.0, 96.0);
/// Both ends go straight down from the center by this much.
const FOOT: f32 = 8.0;

/// How much of each arc is filled, 0 to 1.
pub fn filled(percent: u8) -> [f32; 5] {
	let fifths = f32::from(percent.min(100)) / 20.0;
	[0.0, 1.0, 2.0, 3.0, 4.0].map(|below| (fifths - below).clamp(0.0, 1.0))
}

/// The outline of the first `share` of an arc, beginning at the bottom left.
pub fn band(radius: f32, share: f32) -> Vec<Segment> {
	let (outer, inner) = (radius + WIDTH / 2.0, radius - WIDTH / 2.0);
	let curve = PI * radius;
	let length = (curve + 2.0 * FOOT) * share.clamp(0.0, 1.0);
	let first = length.min(FOOT);
	let angle = ((length - FOOT).clamp(0.0, curve)) / radius;
	let last = (length - FOOT - curve).max(0.0);
	let (x, y) = CENTER;

	let at = |r: f32| (x - r * angle.cos(), y - r * angle.sin());
	let arc = |r: f32, clockwise, to| Segment::Arc {
		radius: (r, r),
		rotation: 0.0,
		large: false,
		clockwise,
		to,
	};
	let bottom = y + FOOT;
	let mut path = vec![
		Segment::Move((x - outer, bottom)),
		Segment::Line((x - outer, bottom - first)),
	];
	if angle > 0.0 {
		path.push(arc(outer, true, at(outer)));
	}
	if last > 0.0 {
		path.push(Segment::Line((x + outer, y + last)));
		path.push(Segment::Line((x + inner, y + last)));
	}
	let (px, py) = at(inner);
	path.push(Segment::Line(if angle > 0.0 {
		(px, py)
	} else {
		(x - inner, bottom - first)
	}));
	if angle > 0.0 {
		path.push(arc(inner, false, (x - inner, y)));
	}
	path.push(Segment::Line((x - inner, bottom)));
	path.push(Segment::Close);
	path
}

/// The small door in the middle.
pub fn middle() -> Vec<Segment> {
	vec![
		Segment::Move((89.0, 104.0)),
		Segment::Line((89.0, 95.0)),
		Segment::Arc {
			radius: (11.0, 11.0),
			rotation: 0.0,
			large: false,
			clockwise: true,
			to: (111.0, 95.0),
		},
		Segment::Line((111.0, 104.0)),
		Segment::Close,
	]
}

/// A straight line with round ends.
pub fn stroke(from: Point, to: Point, width: f32) -> Vec<Segment> {
	let (dx, dy) = (to.0 - from.0, to.1 - from.1);
	let half = width / 2.0;
	let length = dx.hypot(dy).max(f32::MIN_POSITIVE);
	let (nx, ny) = (-dy / length * half, dx / length * half);
	let end = |to| Segment::Arc {
		radius: (half, half),
		rotation: 0.0,
		large: false,
		clockwise: false,
		to,
	};
	vec![
		Segment::Move((from.0 + nx, from.1 + ny)),
		Segment::Line((to.0 + nx, to.1 + ny)),
		end((to.0 - nx, to.1 - ny)),
		Segment::Line((from.0 - nx, from.1 - ny)),
		end((from.0 + nx, from.1 + ny)),
		Segment::Close,
	]
}

#[cfg(test)]
mod tests {
	use super::*;

	fn points(path: &[Segment]) -> Vec<Point> {
		path.iter()
			.filter_map(|s| match *s {
				Segment::Move(p) | Segment::Line(p) | Segment::Arc { to: p, .. } => Some(p),
				_ => None,
			})
			.collect()
	}

	fn has(path: &[Segment], want: Point) -> bool {
		let near = |p: &Point| (p.0 - want.0).abs() < 0.01 && (p.1 - want.1).abs() < 0.01;
		points(path).iter().any(near)
	}

	#[test]
	fn each_arc_is_a_fifth() {
		assert_eq!(filled(0), [0.0; 5]);
		assert_eq!(filled(100), [1.0; 5]);
		assert_eq!(filled(200), [1.0; 5]);
		let [a, b, c, d, e] = filled(64);
		assert_eq!((a, b, c, e), (1.0, 1.0, 1.0, 0.0));
		assert!((d - 0.2).abs() < 0.001);
	}

	#[test]
	fn a_whole_band_reaches_both_feet() {
		let path = band(28.0, 1.0);
		for foot in [(66.5, 104.0), (77.5, 104.0), (133.5, 104.0), (122.5, 104.0)] {
			assert!(has(&path, foot), "{foot:?}");
		}
	}

	#[test]
	fn half_a_band_ends_at_the_top() {
		let path = band(58.0, 0.5);
		assert!(has(&path, (100.0, 96.0 - 63.5)));
		assert!(has(&path, (100.0, 96.0 - 52.5)));
	}

	#[test]
	fn every_share_stays_on_the_canvas() {
		for radius in RADII {
			for percent in 0..=100u8 {
				for (x, y) in points(&band(radius, f32::from(percent) / 100.0)) {
					assert!((0.0..=200.0).contains(&x) && (0.0..=108.0).contains(&y));
				}
			}
		}
	}
}
