//! Antivirus programs briefly hold new files open, and Windows refuses to
//! rename or delete them until they let go.

use std::{io, thread, time::Duration};

const ATTEMPTS: usize = 50;
const PAUSE: Duration = Duration::from_millis(100);
const SHARING_VIOLATION: i32 = 32;

/// Repeats `action` for up to about five seconds while a file is in use.
pub fn retry_in_use(action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
	retry(PAUSE, action)
}

fn retry(pause: Duration, mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
	for _ in 1..ATTEMPTS {
		match action() {
			Err(e) if is_in_use(&e) => thread::sleep(pause),
			result => return result,
		}
	}
	action()
}

fn is_in_use(e: &io::Error) -> bool {
	e.kind() == io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(SHARING_VIOLATION)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Fails with the given errors in order, then succeeds.
	fn run(errors: &[i32]) -> (io::Result<()>, usize) {
		let mut calls = 0;
		let result = retry(Duration::ZERO, || {
			calls += 1;
			match errors.get(calls - 1) {
				Some(code) => Err(io::Error::from_raw_os_error(*code)),
				None => Ok(()),
			}
		});
		(result, calls)
	}

	const DENIED: i32 = if cfg!(windows) { 5 } else { 13 };
	const NOT_FOUND: i32 = 2;

	#[test]
	fn waits_out_a_file_in_use() {
		let (result, calls) = run(&[DENIED, SHARING_VIOLATION, DENIED]);
		assert!(result.is_ok());
		assert_eq!(calls, 4);
	}

	#[test]
	fn gives_up_eventually() {
		let (result, calls) = run(&[DENIED; 100]);
		assert!(result.is_err());
		assert_eq!(calls, ATTEMPTS);
	}

	#[test]
	fn other_errors_fail_at_once() {
		let (result, calls) = run(&[NOT_FOUND]);
		assert!(result.is_err());
		assert_eq!(calls, 1);
	}
}
