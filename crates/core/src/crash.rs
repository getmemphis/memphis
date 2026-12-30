use std::{collections::VecDeque, time::Duration};

const LIMIT: usize = 3;
const WINDOW: Duration = Duration::from_secs(60);

/// What Windows reports for programs it ends at logoff (DBG_TERMINATE_PROCESS).
pub(crate) const ENDED_BY_WINDOWS: i32 = 0x4001_0004;

/// Whether the window manager failed, given its exit code or `None` if it
/// didn't start. Nothing counts while Windows is shutting down.
pub fn is_crash(code: Option<i32>, shutting_down: bool) -> bool {
	!shutting_down && !matches!(code, Some(0 | ENDED_BY_WINDOWS))
}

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

	#[test]
	fn failures_are_crashes() {
		assert!(is_crash(Some(1), false));
		assert!(is_crash(Some(0xC000_0409_u32 as i32), false));
		assert!(is_crash(None, false), "didn't start");
	}

	#[test]
	fn closing_and_logging_off_are_not_crashes() {
		assert!(!is_crash(Some(0), false));
		assert!(!is_crash(Some(0x4001_0004), false));
		assert!(!is_crash(Some(1), true));
		assert!(!is_crash(None, true));
	}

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
