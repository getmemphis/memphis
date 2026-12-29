use std::fmt;

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

use crate::Version;

const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024;
const REQUIRED: [&str; 2] = ["memphis-wm.exe", "memphis-update.exe"];

#[derive(Debug)]
pub struct FileEntry {
	pub sha256: [u8; 32],
	pub size: u64,
	pub name: String,
}

#[derive(Debug)]
pub struct Manifest {
	pub version: Version,
	pub min_stub: u32,
	pub files: Vec<FileEntry>,
}

#[derive(Debug)]
pub enum ManifestError {
	BadKey,
	BadSignature,
	Malformed(String),
}

impl fmt::Display for ManifestError {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::BadKey => write!(f, "built-in public key is invalid"),
			Self::BadSignature => write!(f, "signature is missing or wrong"),
			Self::Malformed(why) => write!(f, "malformed manifest: {why}"),
		}
	}
}

/// Checks the signature first; nothing unsigned is ever parsed.
/// `public_key` is a bare base64 key or the contents of a `.pub` file.
pub fn open_manifest(bytes: &[u8], sig: &str, public_key: &str) -> Result<Manifest, ManifestError> {
	let key = public_key.trim().lines().last().unwrap_or_default().trim();
	let key = PublicKey::from_base64(key).map_err(|_| ManifestError::BadKey)?;
	let sig = Signature::decode(sig).map_err(|_| ManifestError::BadSignature)?;
	key.verify(bytes, &sig, false)
		.map_err(|_| ManifestError::BadSignature)?;
	let text = str::from_utf8(bytes).map_err(|_| ManifestError::Malformed("not utf-8".into()))?;
	parse(text).map_err(ManifestError::Malformed)
}

fn parse(text: &str) -> Result<Manifest, String> {
	let mut lines = text.lines();
	if lines.next() != Some("memphis-manifest 1") {
		return Err("unknown header".into());
	}
	let (mut version, mut min_stub) = (None, None);
	let mut files: Vec<FileEntry> = Vec::new();
	for line in lines {
		let fields: Vec<_> = line.split(' ').collect();
		let bad = || format!("bad line: {line}");
		match fields[..] {
			["version", v] if version.is_none() => version = Some(v.parse().map_err(|_| bad())?),
			["min-stub", n] if min_stub.is_none() => min_stub = Some(n.parse().map_err(|_| bad())?),
			["file", hash, size, name] => {
				let duplicate = files.iter().any(|f| f.name.eq_ignore_ascii_case(name));
				let size = size.parse().map_err(|_| bad())?;
				if duplicate || size > MAX_FILE_SIZE || !is_safe_name(name) {
					return Err(bad());
				}
				files.push(FileEntry {
					sha256: parse_hash(hash).ok_or_else(bad)?,
					size,
					name: name.into(),
				});
			}
			_ => return Err(bad()),
		}
	}
	for name in REQUIRED {
		if !files.iter().any(|f| f.name == name) {
			return Err(format!("{name} is missing"));
		}
	}
	Ok(Manifest {
		version: version.ok_or("no version")?,
		min_stub: min_stub.ok_or("no min-stub")?,
		files,
	})
}

fn parse_hash(hex: &str) -> Option<[u8; 32]> {
	if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
		return None;
	}
	let mut out = [0; 32];
	for (i, byte) in out.iter_mut().enumerate() {
		*byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
	}
	Some(out)
}

/// A plain Windows file name that can't leave its folder or open a device.
fn is_safe_name(name: &str) -> bool {
	let chars = name
		.bytes()
		.all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
	let stem = name
		.split('.')
		.next()
		.unwrap_or_default()
		.to_ascii_uppercase();
	let numbered = stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"));
	let device = numbered || ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str());
	chars && !name.is_empty() && !name.starts_with('.') && !name.ends_with('.') && !device
}

impl FileEntry {
	pub fn matches(&self, data: &[u8]) -> bool {
		data.len() as u64 == self.size && Sha256::digest(data)[..] == self.sha256
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::testutil::Signer;

	const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"; // "abc"

	fn text() -> String {
		format!(
			"memphis-manifest 1\nversion 0.1.0\nmin-stub 1\nfile {HASH} 3 memphis-wm.exe\nfile {HASH} 3 memphis-update.exe\n"
		)
	}

	fn open_signed(text: &str) -> Result<Manifest, ManifestError> {
		let signer = Signer::new();
		open_manifest(
			text.as_bytes(),
			&signer.sign(text.as_bytes()),
			&signer.public_key(),
		)
	}

	#[test]
	fn valid_manifest_opens() {
		let m = open_signed(&text()).unwrap();
		assert_eq!(m.version.to_string(), "0.1.0");
		assert_eq!(m.min_stub, 1);
		let names: Vec<_> = m.files.iter().map(|f| f.name.as_str()).collect();
		assert_eq!(names, ["memphis-wm.exe", "memphis-update.exe"]);
	}

	#[test]
	fn public_key_file_is_accepted() {
		let signer = Signer::new();
		let t = text();
		assert!(
			open_manifest(
				t.as_bytes(),
				&signer.sign(t.as_bytes()),
				&signer.public_key_file()
			)
			.is_ok()
		);
	}

	#[test]
	fn garbage_key_is_bad_key() {
		let signer = Signer::new();
		let t = text();
		let r = open_manifest(t.as_bytes(), &signer.sign(t.as_bytes()), "nope");
		assert!(matches!(r, Err(ManifestError::BadKey)));
	}

	#[test]
	fn tampered_manifest_is_bad_signature() {
		let signer = Signer::new();
		let sig = signer.sign(text().as_bytes());
		let tampered = text().replace("version 0.1.0", "version 0.1.1");
		let r = open_manifest(tampered.as_bytes(), &sig, &signer.public_key());
		assert!(matches!(r, Err(ManifestError::BadSignature)));
	}

	#[test]
	fn wrong_key_is_bad_signature() {
		let t = text();
		let sig = Signer::new().sign(t.as_bytes());
		let r = open_manifest(t.as_bytes(), &sig, &Signer::new().public_key());
		assert!(matches!(r, Err(ManifestError::BadSignature)));
	}

	#[test]
	fn html_is_bad_signature() {
		let r = open_manifest(b"<html>login</html>", "<html>", &Signer::new().public_key());
		assert!(matches!(r, Err(ManifestError::BadSignature)));
	}

	#[test]
	fn signed_but_malformed_is_rejected() {
		let t = text();
		let cases = [
			String::new(),
			t.replace("memphis-manifest 1", "memphis-manifest 2"),
			format!("{t}hello there\n"),
			t.replace("version 0.1.0\n", ""),
			t.replace("min-stub 1\n", ""),
			format!("{t}version 0.2.0\n"),
			format!("{t}file {HASH} 3 MEMPHIS-WM.exe\n"),
			t.replace("memphis-wm.exe", "other.exe"),
			t.replace("memphis-update.exe", "other.exe"),
			t.replace(" 3 memphis-wm", " 67108865 memphis-wm"),
			t.replace(&HASH[..10], "ba7816"),
			t.replace("ba7816", "zz7816"),
		];
		for case in cases {
			assert!(
				matches!(open_signed(&case), Err(ManifestError::Malformed(_))),
				"accepted:\n{case}"
			);
		}
	}

	#[test]
	fn unsafe_names_are_rejected() {
		for name in [
			"../a.exe", "a\\b.exe", "a/b.exe", "C:a.exe", "..", "con.exe", "NUL", "com1.txt",
			"a.exe.", ".hidden", "ä.exe",
		] {
			let t = format!("{}file {HASH} 3 {name}\n", text());
			assert!(
				matches!(open_signed(&t), Err(ManifestError::Malformed(_))),
				"accepted {name}"
			);
		}
	}

	#[test]
	fn file_matches_checks_size_and_hash() {
		let mut f = open_signed(&text()).unwrap().files.remove(0);
		assert!(f.matches(b"abc"));
		assert!(!f.matches(b"abd"));
		f.size = 4;
		assert!(!f.matches(b"abc"));
	}
}
