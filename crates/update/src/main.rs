//! memphis-update.exe: checks for a release once, stages it and exits.
//! The result goes to update.log in the install folder.
#![windows_subsystem = "windows"]

mod http;

use std::{env, fs, process::ExitCode};

use memphis_core::{
	state::State,
	update::{Channel, FetchError, UpdateError, run_update},
};
use memphis_win::claim_single_instance;

const CHANNEL: Channel = Channel {
	base_url: match option_env!("MEMPHIS_BASE_URL") {
		Some(url) => url,
		None => "https://github.com/getmemphis/memphis/releases",
	},
	public_key: env!("MEMPHIS_BUILD_PUBKEY"),
};

fn main() -> ExitCode {
	if !claim_single_instance("Local\\memphis-update") {
		return ExitCode::SUCCESS;
	}
	// <root>\versions\<version>\memphis-update.exe
	let Some(root) = env::current_exe()
		.ok()
		.and_then(|exe| Some(exe.ancestors().nth(3)?.to_owned()))
	else {
		return ExitCode::FAILURE;
	};
	let state = State::new(root);
	let (line, code) = match run_update(&state, &http::WinHttp, &CHANNEL) {
		Ok(outcome) => (outcome.to_string(), ExitCode::SUCCESS),
		Err(e @ UpdateError::Fetch(FetchError::Offline)) => (e.to_string(), ExitCode::SUCCESS),
		Err(e) => (format!("error: {e}"), ExitCode::FAILURE),
	};
	let _ = fs::write(state.root().join("update.log"), line + "\n");
	code
}
