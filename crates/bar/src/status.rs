//! Sound, network and battery. Windows says when something changed, so there
//! is nothing to do in between.

use std::{cell::RefCell, ffi::c_void};

use memphis_core::bar::{Battery, Network, Status, Volume};
use windows::{
	Win32::{
		Devices::FunctionDiscovery::PKEY_Device_DeviceDesc,
		Foundation::*,
		Media::Audio::{Endpoints::*, *},
		NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
		Networking::WinSock::AF_UNSPEC,
		System::{
			Com::{StructuredStorage::PropVariantToStringAlloc, *},
			Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
		},
		UI::WindowsAndMessaging::PostMessageW,
	},
	core::{PCWSTR, Result, implement},
};

use crate::STATUS;

pub struct Watcher {
	window: HWND,
	devices: Option<(IMMDeviceEnumerator, IMMNotificationClient)>,
	/// Kept until another output is chosen.
	output: RefCell<Option<Output>>,
	network: Option<HANDLE>,
}

/// What plays sound right now.
struct Output {
	id: String,
	/// Like "Headphones".
	name: String,
	volume: IAudioEndpointVolume,
	listener: IAudioEndpointVolumeCallback,
}

/// Posts `STATUS` whenever something changes. Called on other threads.
#[implement(IMMNotificationClient, IAudioEndpointVolumeCallback)]
struct Listener(isize);

fn post(window: isize) {
	let window = HWND(window as *mut _);
	// SAFETY: accepts any handle.
	let _ = unsafe { PostMessageW(Some(window), STATUS, WPARAM(0), LPARAM(0)) };
}

impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
	fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
		post(self.0);
		Ok(())
	}
}

impl IMMNotificationClient_Impl for Listener_Impl {
	fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
		post(self.0);
		Ok(())
	}

	fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
		Ok(())
	}

	fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
		post(self.0);
		Ok(())
	}

	fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
		post(self.0);
		Ok(())
	}

	fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
		Ok(())
	}
}

unsafe extern "system" fn network_changed(
	window: *const c_void,
	_: *const MIB_IPINTERFACE_ROW,
	_: MIB_NOTIFICATION_TYPE,
) {
	post(window as isize);
}

impl Watcher {
	/// Posts `STATUS` to the window when `read` has something new.
	pub fn new(window: HWND) -> Self {
		let mut network = HANDLE::default();
		// SAFETY: the callback only posts a message, and gets no pointer but
		// the window handle.
		let listens = unsafe {
			NotifyIpInterfaceChange(
				AF_UNSPEC,
				Some(network_changed),
				Some(window.0.cast_const()),
				0,
				&mut network,
			)
		};
		Self {
			window,
			devices: watch_devices(window).ok(),
			output: RefCell::new(None),
			network: (listens == NO_ERROR).then_some(network),
		}
	}

	pub fn read(&self) -> Status {
		Status {
			network: network(),
			volume: self.volume().ok(),
			battery: battery(),
		}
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

	fn volume(&self) -> Result<Volume> {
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
			let listener: IAudioEndpointVolumeCallback = Listener(self.window.0 as isize).into();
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

impl Drop for Watcher {
	fn drop(&mut self) {
		// SAFETY: both were registered in `new`.
		unsafe {
			if let Some((devices, listener)) = &self.devices {
				let _ = devices.UnregisterEndpointNotificationCallback(listener);
			}
			if let Some(network) = self.network {
				let _ = CancelMibChangeNotify2(network);
			}
		}
	}
}

impl Drop for Output {
	fn drop(&mut self) {
		// SAFETY: registered when this was made.
		let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.listener) };
	}
}

fn watch_devices(window: HWND) -> Result<(IMMDeviceEnumerator, IMMNotificationClient)> {
	// SAFETY: plain COM calls.
	unsafe {
		let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
		let listener: IMMNotificationClient = Listener(window.0 as isize).into();
		devices.RegisterEndpointNotificationCallback(&listener)?;
		Ok((devices, listener))
	}
}

fn device_name(device: &IMMDevice) -> Result<String> {
	// SAFETY: plain COM calls. The text is freed after it was copied.
	unsafe {
		let store = device.OpenPropertyStore(STGM_READ)?;
		let value = store.GetValue(&PKEY_Device_DeviceDesc)?;
		let text = PropVariantToStringAlloc(&value)?;
		let name = text.to_string().unwrap_or_default();
		CoTaskMemFree(Some(text.0.cast_const().cast()));
		Ok(name)
	}
}

/// Whatever leads out of this PC. A cable wins, as it does in Windows.
fn network() -> Network {
	let flags = GAA_FLAG_INCLUDE_GATEWAYS
		| GAA_FLAG_SKIP_ANYCAST
		| GAA_FLAG_SKIP_MULTICAST
		| GAA_FLAG_SKIP_DNS_SERVER;
	let mut size = 16 * 1024u32;
	let mut found = Network::None;
	// It can grow between two calls.
	for _ in 0..3 {
		// Aligned for the structs in it.
		let mut buffer = vec![0u64; size.div_ceil(8) as usize];
		let first: *mut IP_ADAPTER_ADDRESSES_LH = buffer.as_mut_ptr().cast();
		// SAFETY: the buffer is as big as said, and the list lives in it.
		unsafe {
			let result =
				GetAdaptersAddresses(AF_UNSPEC.0.into(), flags, None, Some(first), &mut size);
			if result == ERROR_BUFFER_OVERFLOW.0 {
				continue;
			}
			if result != NO_ERROR.0 {
				break;
			}
			let mut next = first.cast_const();
			while let Some(adapter) = next.as_ref() {
				let leads_out = !adapter.FirstGatewayAddress.is_null();
				if adapter.OperStatus == IfOperStatusUp && leads_out {
					match adapter.IfType {
						IF_TYPE_IEEE80211 if found == Network::None => found = Network::Wifi,
						IF_TYPE_ETHERNET_CSMACD => found = Network::Cable,
						_ => (),
					}
				}
				next = adapter.Next;
			}
		}
		break;
	}
	found
}

fn battery() -> Option<Battery> {
	const NO_BATTERY: u8 = 128;
	const UNKNOWN: u8 = 255;
	let mut power = SYSTEM_POWER_STATUS::default();
	// SAFETY: `power` is a local.
	unsafe { GetSystemPowerStatus(&mut power).ok()? };
	if power.BatteryFlag == UNKNOWN
		|| power.BatteryFlag & NO_BATTERY != 0
		|| power.BatteryLifePercent == UNKNOWN
	{
		return None;
	}
	Some(Battery {
		percent: power.BatteryLifePercent.min(100),
		charging: power.ACLineStatus == 1,
	})
}
