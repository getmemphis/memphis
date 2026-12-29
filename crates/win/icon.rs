// Shared by the build scripts of the memphis programs.

use std::{env, path::Path, process::Command};

/// Links assets/memphis.ico into the exe as icon 1, which Explorer shows.
pub fn embed() {
	println!("cargo::rerun-if-changed=../win/icon.rs");
	println!("cargo::rerun-if-changed=../../assets/memphis.ico");
	if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
		return;
	}
	let out = env::var("OUT_DIR").unwrap();
	let (rc, object) = (
		Path::new(&out).join("icon.rc"),
		Path::new(&out).join("icon.o"),
	);
	std::fs::write(&rc, "1 ICON \"memphis.ico\"\n").unwrap();
	let status = Command::new("x86_64-w64-mingw32-windres")
		.current_dir("../../assets")
		.args([&rc, &object])
		.status()
		.expect("x86_64-w64-mingw32-windres is missing, install mingw-w64");
	assert!(status.success(), "windres failed");
	println!("cargo::rustc-link-arg-bins={}", object.display());
}
