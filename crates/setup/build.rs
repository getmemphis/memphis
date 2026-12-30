#[path = "../win/icon.rs"]
mod icon;

use std::{env, fmt::Write, fs, path::Path};

/// Puts the programs from the folder `MEMPHIS_FILES` into setup.
/// `tools/package.sh` sets it. Without, setup only has its pages.
fn main() {
	icon::embed();
	println!("cargo:rerun-if-env-changed=MEMPHIS_FILES");
	println!("cargo:rerun-if-env-changed=MEMPHIS_VERSION");
	let version = env::var("MEMPHIS_VERSION").or(env::var("CARGO_PKG_VERSION"));
	println!("cargo:rustc-env=SETUP_VERSION={}", version.unwrap());

	let mut code = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
	if let Ok(folder) = env::var("MEMPHIS_FILES") {
		let mut names: Vec<_> = fs::read_dir(&folder)
			.expect("MEMPHIS_FILES is a folder")
			.map(|e| e.unwrap().path())
			.collect();
		names.sort();
		for path in names {
			println!("cargo:rerun-if-changed={}", path.display());
			let name = path.file_name().unwrap().to_str().unwrap();
			writeln!(code, "({name:?}, include_bytes!({path:?})),").unwrap();
		}
	}
	code.push_str("];\n");
	let out = env::var("OUT_DIR").unwrap();
	fs::write(Path::new(&out).join("files.rs"), code).unwrap();
}
