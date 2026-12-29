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
