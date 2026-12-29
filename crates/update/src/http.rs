//! Downloads through WinHTTP, so Windows brings the TLS and proxy support.

use std::{ffi::c_void, ptr};

use memphis_core::update::{Fetch, FetchError};
use memphis_win::wide;
use windows_sys::Win32::{Foundation::GetLastError, Networking::WinHttp::*};

const TIMEOUT_MS: i32 = 15_000;

pub struct WinHttp;

impl Fetch for WinHttp {
	fn get(&self, url: &str, max: u64) -> Result<Vec<u8>, FetchError> {
		let url = Url::parse(url).ok_or_else(|| FetchError::Other("bad url".into()))?;
		// SAFETY: every string is NUL-terminated and every pointer outlives
		// its call. `Handle` closes in reverse order: request, connection,
		// session.
		unsafe { get(&url, max) }
	}
}

struct Url {
	host: Vec<u16>,
	port: u16,
	path: Vec<u16>,
	secure: bool,
}

impl Url {
	fn parse(url: &str) -> Option<Self> {
		let (scheme, rest) = url.split_once("://")?;
		let secure = match scheme {
			"https" => true,
			"http" => false,
			_ => return None,
		};
		let (authority, path) = rest.split_once('/')?;
		let (host, port) = match authority.split_once(':') {
			Some((host, port)) => (host, port.parse().ok()?),
			None => (authority, if secure { 443 } else { 80 }),
		};
		Some(Self {
			host: wide(host),
			port,
			path: wide(&format!("/{path}")),
			secure,
		})
	}
}

struct Handle(*mut c_void);

impl Handle {
	fn new(raw: *mut c_void) -> Result<Self, FetchError> {
		if raw.is_null() {
			Err(last_error())
		} else {
			Ok(Self(raw))
		}
	}
}

impl Drop for Handle {
	fn drop(&mut self) {
		// SAFETY: the handle came from WinHTTP and is closed only here.
		unsafe { WinHttpCloseHandle(self.0) };
	}
}

fn check(ok: i32) -> Result<(), FetchError> {
	if ok == 0 { Err(last_error()) } else { Ok(()) }
}

fn last_error() -> FetchError {
	// SAFETY: reads this thread's error code.
	match unsafe { GetLastError() } {
		ERROR_WINHTTP_NAME_NOT_RESOLVED
		| ERROR_WINHTTP_CANNOT_CONNECT
		| ERROR_WINHTTP_CONNECTION_ERROR
		| ERROR_WINHTTP_TIMEOUT => FetchError::Offline,
		code => FetchError::Other(format!("WinHTTP error {code}")),
	}
}

unsafe fn get(url: &Url, max: u64) -> Result<Vec<u8>, FetchError> {
	unsafe {
		let session = Handle::new(WinHttpOpen(
			wide("memphis").as_ptr(),
			WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
			ptr::null(),
			ptr::null(),
			0,
		))?;
		check(WinHttpSetTimeouts(
			session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS,
		))?;
		let connection = Handle::new(WinHttpConnect(session.0, url.host.as_ptr(), url.port, 0))?;
		let request = Handle::new(WinHttpOpenRequest(
			connection.0,
			wide("GET").as_ptr(),
			url.path.as_ptr(),
			ptr::null(),
			ptr::null(),
			ptr::null(),
			if url.secure { WINHTTP_FLAG_SECURE } else { 0 },
		))?;
		let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
		check(WinHttpSetOption(
			request.0,
			WINHTTP_OPTION_REDIRECT_POLICY,
			(&raw const policy).cast(),
			size_of_val(&policy) as u32,
		))?;
		check(WinHttpSendRequest(
			request.0,
			ptr::null(),
			0,
			ptr::null(),
			0,
			0,
			0,
		))?;
		check(WinHttpReceiveResponse(request.0, ptr::null_mut()))?;

		let mut status = 0u32;
		let mut size = size_of::<u32>() as u32;
		check(WinHttpQueryHeaders(
			request.0,
			WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
			ptr::null(),
			(&raw mut status).cast(),
			&mut size,
			ptr::null_mut(),
		))?;
		if status != 200 {
			return Err(FetchError::Status(status as u16));
		}

		let mut body = Vec::new();
		let mut buffer = [0u8; 16 * 1024];
		loop {
			let mut read = 0;
			check(WinHttpReadData(
				request.0,
				buffer.as_mut_ptr().cast(),
				buffer.len() as u32,
				&mut read,
			))?;
			if read == 0 {
				return Ok(body);
			}
			body.extend_from_slice(&buffer[..read as usize]);
			if body.len() as u64 > max {
				return Err(FetchError::TooLarge);
			}
		}
	}
}
