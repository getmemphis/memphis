use std::{collections::VecDeque, time::Duration};

const LIMIT: usize = 3;
const WINDOW: Duration = Duration::from_secs(60);

/// Tells a version that keeps crashing from one unlucky crash.
#[derive(Default)]
pub struct CrashCounter(VecDeque<Duration>);

impl CrashCounter {
	pub fn new() -> Self {
		Self::default()
	}

	/// Returns true once the version has crashed too often.
	/// `now` is the time since any fixed point.
	pub fn record(&mut self, now: Duration) -> bool {
		self.0.push_back(now);
		self.0.retain(|t| now.saturating_sub(*t) <= WINDOW);
		self.0.len() >= LIMIT
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn record(seconds: &[u64]) -> Vec<bool> {
		let mut counter = CrashCounter::new();
		seconds
			.iter()
			.map(|s| counter.record(Duration::from_secs(*s)))
			.collect()
	}

	#[test]
	fn three_crashes_in_a_minute() {
		assert_eq!(record(&[0, 30, 59]), [false, false, true]);
	}

	#[test]
	fn spread_out_crashes_are_fine() {
		assert_eq!(record(&[0, 30, 61]), [false, false, false]);
	}

	#[test]
	fn old_crashes_are_forgotten() {
		assert_eq!(record(&[0, 30, 61, 62]), [false, false, false, true]);
	}
}
