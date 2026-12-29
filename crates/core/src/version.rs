use std::{fmt, str::FromStr};

/// `major.minor.patch`, nothing else. Safe to use as a folder name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
	pub major: u32,
	pub minor: u32,
	pub patch: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidVersion;

impl FromStr for Version {
	type Err = InvalidVersion;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		let mut parts = s.split('.').map(number);
		let mut next = || parts.next().flatten().ok_or(InvalidVersion);
		let version = Self {
			major: next()?,
			minor: next()?,
			patch: next()?,
		};
		match parts.next() {
			None => Ok(version),
			Some(_) => Err(InvalidVersion),
		}
	}
}

/// Digits only, no sign, no leading zeros.
fn number(s: &str) -> Option<u32> {
	let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
	let canonical = s == "0" || !s.starts_with('0');
	(digits && canonical).then(|| s.parse().ok()).flatten()
}

impl fmt::Display for Version {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn orders_numerically() {
		assert!("0.10.0".parse::<Version>().unwrap() > "0.9.9".parse().unwrap());
	}

	#[test]
	fn displays_as_parsed() {
		assert_eq!("1.2.3".parse::<Version>().unwrap().to_string(), "1.2.3");
	}

	#[test]
	fn rejects_anything_else() {
		for bad in [
			"",
			"1.2",
			"1.2.3.4",
			"v1.2.3",
			"1.2.x",
			"+1.2.3",
			"01.2.3",
			"1.2.3-rc1",
			"..\\1.2.3",
			"99999999999.0.0",
		] {
			assert!(bad.parse::<Version>().is_err(), "{bad}");
		}
	}
}
