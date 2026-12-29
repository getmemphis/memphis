// Builds the release public key in, or MEMPHIS_PUBKEY for test builds.

#[path = "../win/icon.rs"]
mod icon;

use std::{env, fs};

const KEY_FILE: &str = "../../keys/memphis.pub";

fn main() {
	icon::embed();
	println!("cargo::rerun-if-env-changed=MEMPHIS_PUBKEY");
	println!("cargo::rerun-if-changed={KEY_FILE}");
	let key = env::var("MEMPHIS_PUBKEY")
		.or_else(|_| fs::read_to_string(KEY_FILE))
		.expect("keys/memphis.pub is missing");
	let key = key.trim().lines().last().unwrap_or_default();
	println!("cargo::rustc-env=MEMPHIS_BUILD_PUBKEY={key}");
}
