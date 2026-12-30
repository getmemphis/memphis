//! Windows can't clip another program's window at a screen edge, so columns
//! that would show up on a neighbouring monitor are parked outside all of them.

use crate::geometry::Rect;

/// How far parked windows stay away from any screen, for shadows and borders.
const DISTANCE: i32 = 50;

/// Rounding can leave this much of a scrolled away column on screen.
const SLIVER: i32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
	/// Stays the same while the monitor is plugged in.
	pub id: isize,
	pub bounds: Rect,
	/// Without the taskbar.
	pub work: Rect,
	pub dpi: u32,
	pub primary: bool,
}

/// Where a window with this target really goes, and whether it is parked.
pub fn settle(target: Rect, home: &Monitor, all: &[Monitor]) -> (Rect, bool) {
	let spills = all
		.iter()
		.any(|m| m.id != home.id && m.bounds.intersects(&target));
	let b = &home.bounds;
	let shown = target.right().min(b.right()) - target.x.max(b.x);
	if spills || shown <= SLIVER || !target.intersects(b) {
		(park(target, home, all), true)
	} else {
		(target, false)
	}
}

/// A spot for a window of this size that no monitor shows. Being closest to
/// its own monitor keeps Windows from rescaling it.
pub fn park(size: Rect, home: &Monitor, all: &[Monitor]) -> Rect {
	let (w, h, b) = (size.w, size.h, &home.bounds);
	let spots = [
		Rect::new(b.x, b.bottom() + DISTANCE, w, h),
		Rect::new(b.x, b.y - DISTANCE - h, w, h),
		Rect::new(b.x - DISTANCE - w, b.y, w, h),
		Rect::new(b.right() + DISTANCE, b.y, w, h),
	];
	let hidden = |spot: &&Rect| all.iter().all(|m| !m.bounds.intersects(spot));
	let nearest = |spot: &&Rect| {
		let own = spot.distance(b);
		all.iter()
			.all(|m| m.id == home.id || spot.distance(&m.bounds) > own)
	};
	let lowest = all.iter().map(|m| m.bounds.bottom()).max();
	let below_all = Rect::new(b.x, lowest.unwrap_or(b.bottom()) + DISTANCE, w, h);
	*spots
		.iter()
		.filter(hidden)
		.find(nearest)
		.or_else(|| spots.iter().find(hidden))
		.unwrap_or(&below_all)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn monitor(id: isize, x: i32, y: i32, w: i32, h: i32) -> Monitor {
		let bounds = Rect::new(x, y, w, h);
		Monitor {
			id,
			bounds,
			work: Rect::new(x, y, w, h - 40),
			dpi: 96,
			primary: id == 1,
		}
	}

	fn main_and(other: Option<(i32, i32)>) -> Vec<Monitor> {
		let mut all = vec![monitor(1, 0, 0, 1920, 1080)];
		all.extend(other.map(|(x, y)| monitor(2, x, y, 1920, 1080)));
		all
	}

	const OVER_LEFT: Rect = Rect::new(-500, 10, 945, 1020);
	const OVER_RIGHT: Rect = Rect::new(1500, 10, 945, 1020);

	#[test]
	fn fully_visible_stays() {
		let all = main_and(None);
		let target = Rect::new(10, 10, 945, 1020);
		assert_eq!(settle(target, &all[0], &all), (target, false));
	}

	#[test]
	fn one_monitor_peeks_on_both_sides() {
		let all = main_and(None);
		for target in [OVER_LEFT, OVER_RIGHT] {
			assert_eq!(settle(target, &all[0], &all), (target, false));
		}
	}

	#[test]
	fn no_peeking_into_a_neighbour() {
		for (other, parked, peeks) in [
			((1920, 0), OVER_RIGHT, OVER_LEFT),
			((-1920, 0), OVER_LEFT, OVER_RIGHT),
		] {
			let all = main_and(Some(other));
			assert!(settle(parked, &all[0], &all).1);
			assert_eq!(settle(peeks, &all[0], &all), (peeks, false));
		}
	}

	#[test]
	fn stacked_monitors_still_peek() {
		for y in [1080, -1080] {
			let all = main_and(Some((0, y)));
			assert!(!settle(OVER_LEFT, &all[0], &all).1);
			assert!(!settle(OVER_RIGHT, &all[0], &all).1);
		}
	}

	#[test]
	fn fully_outside_is_parked() {
		let all = main_and(None);
		for x in [1920, 5000, -945, -4000] {
			let (rect, parked) = settle(Rect::new(x, 10, 945, 1020), &all[0], &all);
			assert!(parked, "{x}");
			assert_eq!((rect.w, rect.h), (945, 1020));
		}
	}

	#[test]
	fn slivers_from_rounding_are_parked() {
		let all = main_and(None);
		assert!(settle(Rect::new(-944, 10, 945, 1020), &all[0], &all).1);
		assert!(settle(Rect::new(1918, 10, 945, 1020), &all[0], &all).1);
		assert!(!settle(Rect::new(-942, 10, 945, 1020), &all[0], &all).1);
	}

	#[test]
	fn parked_windows_stay_near_their_own_monitor() {
		let mut layouts: Vec<_> = [(1920, 0), (-1920, 0), (0, 1080), (0, -1080), (1920, 700)]
			.map(|at| main_and(Some(at)))
			.into();
		// An L, and a small screen next to a big one.
		let mut l = main_and(Some((1920, 0)));
		l.push(monitor(3, 0, 1080, 1920, 1080));
		layouts.push(l);
		layouts.push(vec![
			monitor(1, 0, 0, 1280, 800),
			monitor(2, 1280, -600, 3840, 2160),
		]);
		for all in &layouts {
			for home in all {
				let spot = park(Rect::new(0, 0, 945, 700), home, all);
				assert_eq!((spot.w, spot.h), (945, 700));
				for m in all {
					assert!(!spot.intersects(&m.bounds), "{spot:?} on {m:?}");
					if m.id != home.id {
						let (own, other) = (spot.distance(&home.bounds), spot.distance(&m.bounds));
						assert!(own < other, "{spot:?} of {home:?} is nearer to {m:?}");
					}
				}
			}
		}
	}
}
