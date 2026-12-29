use minisign::{KeyAlgorithm, KeyPair};

pub struct Signer(KeyPair);

impl Signer {
	pub fn new() -> Self {
		Self(KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap())
	}

	pub fn public_key(&self) -> String {
		self.0.pk.to_base64()
	}

	pub fn public_key_file(&self) -> String {
		self.0.pk.to_box().unwrap().to_string()
	}

	pub fn sign(&self, data: &[u8]) -> String {
		minisign::sign(Some(&self.0.pk), &self.0.sk, data, None, None)
			.unwrap()
			.to_string()
	}
}

/// A temporary folder that is removed when dropped.
pub struct TempDir(pub std::path::PathBuf);

impl TempDir {
	pub fn new() -> Self {
		use std::sync::atomic::{AtomicU32, Ordering};
		static NEXT: AtomicU32 = AtomicU32::new(0);
		let id = NEXT.fetch_add(1, Ordering::Relaxed);
		let dir = std::env::temp_dir().join(format!("memphis-test-{}-{id}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		Self(dir)
	}
}

impl Drop for TempDir {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.0);
	}
}
