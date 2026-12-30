//! What plays sound, how loud, and what else could.

#![allow(non_upper_case_globals)]

use std::{cell::RefCell, ffi::c_void};

use memphis_core::bar::Volume;
use windows::{
	Win32::{
		Devices::FunctionDiscovery::{PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName},
		Foundation::*,
		Media::Audio::{Endpoints::*, *},
		System::Com::{StructuredStorage::PropVariantToStringAlloc, *},
		UI::{Shell::PropertiesSystem::IPropertyStore, WindowsAndMessaging::PostMessageW},
	},
	core::{GUID, HRESULT, HSTRING, IUnknown, PCWSTR, Result, implement, interface},
};

pub struct Sound {
	window: HWND,
	message: u32,
	devices: Option<(IMMDeviceEnumerator, IMMNotificationClient)>,
	/// Kept until another output is chosen.
	output: RefCell<Option<Output>>,
}

/// Something that sound could come out of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
	pub id: String,
	pub name: String,
	pub kind: Kind,
	pub chosen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
	Speakers,
	Headphones,
	Screen,
}

/// Not documented, but what every program that switches outputs uses, and
/// unchanged since Windows 7. Only `choose` is called.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
	unsafe fn unused_0(&self) -> HRESULT;
	unsafe fn unused_1(&self) -> HRESULT;
	unsafe fn unused_2(&self) -> HRESULT;
	unsafe fn unused_3(&self) -> HRESULT;
	unsafe fn unused_4(&self) -> HRESULT;
	unsafe fn unused_5(&self) -> HRESULT;
	unsafe fn unused_6(&self) -> HRESULT;
	unsafe fn unused_7(&self) -> HRESULT;
	unsafe fn unused_8(&self) -> HRESULT;
	unsafe fn unused_9(&self) -> HRESULT;
	unsafe fn choose(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// What plays sound right now.
struct Output {
	id: String,
	/// Like "Headphones".
	name: String,
	volume: IAudioEndpointVolume,
	listener: IAudioEndpointVolumeCallback,
}

/// Posts the message whenever something changes. Called on other threads.
#[implement(IMMNotificationClient, IAudioEndpointVolumeCallback)]
struct Listener {
	window: isize,
	message: u32,
}

impl Listener {
	fn post(&self) {
		let window = HWND(self.window as *mut _);
		// SAFETY: accepts any handle.
		let _ = unsafe { PostMessageW(Some(window), self.message, WPARAM(0), LPARAM(0)) };
	}
}

impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
	fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
		self.post();
		Ok(())
	}
}

impl IMMNotificationClient_Impl for Listener_Impl {
	fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
		self.post();
		Ok(())
	}

	fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
		Ok(())
	}

	fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
		self.post();
		Ok(())
	}

	fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
		self.post();
		Ok(())
	}

	fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
		Ok(())
	}
}

impl Sound {
	/// Posts `message` to the window when there is something new.
	pub fn new(window: HWND, message: u32) -> Self {
		let mut sound = Self {
			window,
			message,
			devices: None,
			output: RefCell::new(None),
		};
		sound.devices = watch_devices(sound.listener()).ok();
		sound
	}

	fn listener(&self) -> Listener {
		Listener {
			window: self.window.0 as isize,
			message: self.message,
		}
	}

	/// None without anything that plays sound.
	pub fn volume(&self) -> Option<Volume> {
		self.read().ok()
	}

	pub fn set_volume(&self, percent: u8) {
		if let Some(output) = self.output.borrow().as_ref() {
			let level = f32::from(percent.min(100)) / 100.0;
			// SAFETY: plain COM calls.
			unsafe {
				let _ = output
					.volume
					.SetMasterVolumeLevelScalar(level, std::ptr::null());
				let _ = output.volume.SetMute(false, std::ptr::null());
			}
		}
	}

	/// Everything that is plugged in. Empty if it couldn't be switched.
	pub fn choices(&self) -> Vec<Choice> {
		let Some((devices, _)) = &self.devices else {
			return Vec::new();
		};
		let chosen = self.output.borrow().as_ref().map(|o| o.id.clone());
		// SAFETY: plain COM calls.
		unsafe {
			if policy().is_err() {
				return Vec::new();
			}
			let Ok(all) = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
				return Vec::new();
			};
			let mut choices: Vec<_> = (0..all.GetCount().unwrap_or(0))
				.filter_map(|at| {
					let device = all.Item(at).ok()?;
					let id = device_id(&device).ok()?;
					Some(Choice {
						name: device_name(&device).unwrap_or_default(),
						kind: kind(&device),
						chosen: Some(&id) == chosen.as_ref(),
						id,
					})
				})
				.collect();
			// Two that are only called "Speakers" need more than that.
			let names: Vec<_> = choices.iter().map(|c| c.name.clone()).collect();
			for choice in &mut choices {
				if names.iter().filter(|n| **n == choice.name).count() > 1 {
					let device = devices.GetDevice(&HSTRING::from(&choice.id));
					if let Ok(name) = device.and_then(|d| text(&d, &PKEY_Device_FriendlyName)) {
						choice.name = name;
					}
				}
			}
			choices
		}
	}

	/// For everything, calls included.
	pub fn choose(&self, id: &str) -> Result<()> {
		let id = HSTRING::from(id);
		// SAFETY: `id` outlives the calls.
		unsafe {
			let policy = policy()?;
			for role in [eConsole, eMultimedia, eCommunications] {
				policy.choose(PCWSTR(id.as_ptr()), role).ok()?;
			}
		}
		Ok(())
	}

	/// What the sound comes out of.
	pub fn output_name(&self) -> String {
		let output = self.output.borrow();
		output.as_ref().map(|o| o.name.clone()).unwrap_or_default()
	}

	pub fn toggle_mute(&self) {
		if let Some(output) = self.output.borrow().as_ref() {
			// SAFETY: plain COM calls.
			unsafe {
				let muted = output.volume.GetMute().is_ok_and(|m| m.as_bool());
				let _ = output.volume.SetMute(!muted, std::ptr::null());
			}
		}
	}

	/// By this many percent. Turning it up also ends mute.
	pub fn change_volume(&self, percent: f32) {
		let output = self.output.borrow();
		let Some(output) = output.as_ref() else {
			return;
		};
		// SAFETY: plain COM calls.
		unsafe {
			let Ok(now) = output.volume.GetMasterVolumeLevelScalar() else {
				return;
			};
			let next = (now * 100.0 + percent).round().clamp(0.0, 100.0) / 100.0;
			let _ = output
				.volume
				.SetMasterVolumeLevelScalar(next, std::ptr::null());
			if percent > 0.0 {
				let _ = output.volume.SetMute(false, std::ptr::null());
			}
		}
	}

	fn read(&self) -> Result<Volume> {
		self.find_output()?;
		let output = self.output.borrow();
		let volume = &output.as_ref().ok_or(E_FAIL)?.volume;
		// SAFETY: plain COM calls.
		unsafe {
			Ok(Volume {
				percent: (volume.GetMasterVolumeLevelScalar()? * 100.0).round() as u8,
				muted: volume.GetMute()?.as_bool(),
			})
		}
	}

	/// Follows the output Windows plays on.
	fn find_output(&self) -> Result<()> {
		let mut output = self.output.borrow_mut();
		let (devices, _) = self.devices.as_ref().ok_or(E_FAIL)?;
		// SAFETY: plain COM calls. The id is freed after it was copied.
		unsafe {
			let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia);
			let device = match device {
				Ok(device) => device,
				Err(e) => {
					*output = None;
					return Err(e);
				}
			};
			let id = device.GetId()?;
			let name = id.to_string().unwrap_or_default();
			CoTaskMemFree(Some(id.0.cast_const().cast()));
			if output.as_ref().is_some_and(|o| o.id == name) {
				return Ok(());
			}
			*output = None;
			let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
			let listener: IAudioEndpointVolumeCallback = self.listener().into();
			volume.RegisterControlChangeNotify(&listener)?;
			*output = Some(Output {
				id: name,
				name: device_name(&device).unwrap_or_default(),
				volume,
				listener,
			});
			Ok(())
		}
	}
}

impl Drop for Sound {
	fn drop(&mut self) {
		if let Some((devices, listener)) = &self.devices {
			// SAFETY: registered in `new`.
			let _ = unsafe { devices.UnregisterEndpointNotificationCallback(listener) };
		}
	}
}

impl Drop for Output {
	fn drop(&mut self) {
		// SAFETY: registered when this was made.
		let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.listener) };
	}
}

fn watch_devices(listener: Listener) -> Result<(IMMDeviceEnumerator, IMMNotificationClient)> {
	// SAFETY: plain COM calls.
	unsafe {
		let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
		let listener: IMMNotificationClient = listener.into();
		devices.RegisterEndpointNotificationCallback(&listener)?;
		Ok((devices, listener))
	}
}

unsafe fn policy() -> Result<IPolicyConfig> {
	// SAFETY: a plain COM call.
	unsafe { CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL) }
}

fn device_id(device: &IMMDevice) -> Result<String> {
	// SAFETY: a plain COM call. The id is freed after it was copied.
	unsafe {
		let id = device.GetId()?;
		let text = id.to_string().unwrap_or_default();
		CoTaskMemFree(Some(id.0.cast_const().cast::<c_void>()));
		Ok(text)
	}
}

/// Like "Headphones".
fn device_name(device: &IMMDevice) -> Result<String> {
	text(device, &PKEY_Device_DeviceDesc)
}

fn kind(device: &IMMDevice) -> Kind {
	// SAFETY: plain COM calls.
	let form = unsafe {
		let store = device.OpenPropertyStore(STGM_READ);
		let value = store.and_then(|s: IPropertyStore| s.GetValue(&PKEY_AudioEndpoint_FormFactor));
		value.ok().and_then(|v| u32::try_from(&v).ok())
	};
	match form.map(|f| EndpointFormFactor(f as i32)) {
		Some(Headphones | Headset) => Kind::Headphones,
		Some(DigitalAudioDisplayDevice) => Kind::Screen,
		_ => Kind::Speakers,
	}
}

fn text(device: &IMMDevice, key: &PROPERTYKEY) -> Result<String> {
	// SAFETY: plain COM calls. The text is freed after it was copied.
	unsafe {
		let store = device.OpenPropertyStore(STGM_READ)?;
		let value = store.GetValue(key)?;
		let text = PropVariantToStringAlloc(&value)?;
		let name = text.to_string().unwrap_or_default();
		CoTaskMemFree(Some(text.0.cast_const().cast()));
		Ok(name)
	}
}
