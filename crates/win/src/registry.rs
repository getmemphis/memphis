//! Single values in the registry.

use std::io;

use windows_sys::Win32::{
	Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
	System::Registry::{
		HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_DWORD, REG_SZ, RRF_RT_REG_DWORD,
		RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteKeyW, RegGetValueW, RegSetKeyValueW,
	},
};

use crate::wide;

#[derive(Clone, Copy)]
pub enum Root {
	User,
	Machine,
}

impl Root {
	fn key(self) -> HKEY {
		match self {
			Self::User => HKEY_CURRENT_USER,
			Self::Machine => HKEY_LOCAL_MACHINE,
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
	Text(String),
	Number(u32),
}

/// None if there is no such value, or it is of another kind.
pub fn read(root: Root, key: &str, name: &str) -> Option<Value> {
	let (key, name) = (wide(key), wide(name));
	let mut data = vec![0u16; 2048];
	let mut size = size_of_val(&data[..]) as u32;
	let mut kind = 0;
	// SAFETY: both names are NUL-terminated and `size` is that of `data`.
	let result = unsafe {
		RegGetValueW(
			root.key(),
			key.as_ptr(),
			name.as_ptr(),
			RRF_RT_REG_SZ | RRF_RT_REG_DWORD,
			&mut kind,
			data.as_mut_ptr().cast(),
			&mut size,
		)
	};
	if result != ERROR_SUCCESS {
		return None;
	}
	if kind == REG_DWORD {
		return Some(Value::Number(u32::from(data[0]) | u32::from(data[1]) << 16));
	}
	let end = data.iter().position(|c| *c == 0)?;
	Some(Value::Text(String::from_utf16_lossy(&data[..end])))
}

pub fn read_text(root: Root, key: &str, name: &str) -> Option<String> {
	match read(root, key, name)? {
		Value::Text(text) => Some(text),
		Value::Number(_) => None,
	}
}

/// Also makes the key.
pub fn write(root: Root, key: &str, name: &str, value: &Value) -> io::Result<()> {
	let (key, name) = (wide(key), wide(name));
	let (kind, data) = match value {
		Value::Text(text) => (REG_SZ, wide(text)),
		Value::Number(n) => (REG_DWORD, vec![*n as u16, (n >> 16) as u16]),
	};
	// SAFETY: both names are NUL-terminated, and the size is that of `data`.
	check(unsafe {
		RegSetKeyValueW(
			root.key(),
			key.as_ptr(),
			name.as_ptr(),
			kind,
			data.as_ptr().cast(),
			size_of_val(&data[..]) as u32,
		)
	})
}

/// Fine if there is none.
pub fn remove(root: Root, key: &str, name: &str) -> io::Result<()> {
	let (key, name) = (wide(key), wide(name));
	// SAFETY: both names are NUL-terminated.
	gone(unsafe { RegDeleteKeyValueW(root.key(), key.as_ptr(), name.as_ptr()) })
}

/// Only a key without others in it. Fine if there is none.
pub fn remove_key(root: Root, key: &str) -> io::Result<()> {
	// SAFETY: the name is NUL-terminated.
	gone(unsafe { RegDeleteKeyW(root.key(), wide(key).as_ptr()) })
}

fn gone(result: WIN32_ERROR) -> io::Result<()> {
	match result {
		ERROR_FILE_NOT_FOUND => Ok(()),
		result => check(result),
	}
}

fn check(result: WIN32_ERROR) -> io::Result<()> {
	match result {
		ERROR_SUCCESS => Ok(()),
		e => Err(io::Error::from_raw_os_error(e as i32)),
	}
}
