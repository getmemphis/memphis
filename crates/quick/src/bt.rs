//! Finds, pairs and connects bluetooth devices. Drivers can be slow, so
//! everything happens on a thread of its own.

#![allow(non_upper_case_globals)]

use std::{
	collections::HashMap,
	ffi::c_void,
	sync::mpsc::{self, RecvTimeoutError},
	thread,
	time::{Duration, Instant},
};

use memphis_core::bluetooth::{Ask, Device, Kind, State, Step, tidy};
use windows::{
	Devices::{
		Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
		Enumeration::*,
	},
	Foundation::{Deferral, IPropertyValue, TypedEventHandler},
	Win32::{
		Devices::FunctionDiscovery::PKEY_Device_ContainerId,
		Foundation::*,
		Media::{Audio::*, KernelStreaming::*},
		System::Com::{StructuredStorage::PropVariantToStringAlloc, *},
		UI::{Shell::PropertiesSystem::IPropertyStore, WindowsAndMessaging::PostMessageW},
	},
	core::{HSTRING, Interface, PCWSTR, PWSTR, Result, h},
};
use windows_collections::IIterable;
use windows_future::IAsyncOperation;

use crate::BLUETOOTH;

/// What the page gets to know.
pub enum News {
	State(State),
	/// This device wants something before it pairs.
	Asked(String, Step),
	/// Pairing or connecting is over, and whether it worked.
	Done(String, bool),
}

pub enum Wish {
	/// The page is open.
	Look,
	/// It isn't anymore.
	Rest,
	Ask(Ask),
	/// The first is whether it was found among the paired ones.
	Added(bool, DeviceInformation),
	Updated(bool, DeviceInformationUpdate),
	Removed(bool, String),
	/// Looked everywhere once.
	Looked,
	Number(DevicePairingRequestedEventArgs, Deferral),
	Paired(String, bool),
}

const CONNECT: Duration = Duration::from_secs(12);
/// Between looks at what makes no noise about itself, like the batteries.
const LOOK: Duration = Duration::from_secs(10);
const SOON: Duration = Duration::from_millis(500);
const BATTERY: &HSTRING = h!("{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2");
const CONNECTED: &HSTRING = h!("System.Devices.Aep.IsConnected");
const CONTAINER: &HSTRING = h!("System.Devices.Aep.ContainerId");
const ADDRESS: &HSTRING = h!("System.Devices.Aep.DeviceAddress");
const MAJOR: &HSTRING = h!("System.Devices.Aep.Bluetooth.Cod.Major");
const MINOR: &HSTRING = h!("System.Devices.Aep.Bluetooth.Cod.Minor");
const APPEARANCE: &HSTRING = h!("System.Devices.Aep.Bluetooth.Le.Appearance");

/// Posts `BLUETOOTH` with a `Box<News>`. Returns where to send what should
/// happen.
pub fn watch(window: HWND) -> mpsc::Sender<Wish> {
	let (sender, wishes) = mpsc::channel();
	let window = window.0 as isize;
	let own = sender.clone();
	thread::spawn(move || {
		// SAFETY: this thread is only used for this.
		let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
		Worker {
			window,
			own,
			watchers: Vec::new(),
			paired: HashMap::new(),
			new: HashMap::new(),
			looking: false,
			batteries: HashMap::new(),
			looked: None,
			pairing: None,
			connecting: None,
		}
		.run(&wishes);
	});
	sender
}

pub fn post(window: isize, news: News) {
	let news = Box::into_raw(Box::new(news));
	// SAFETY: accepts any handle. Whoever gets the message frees the box.
	unsafe {
		let window = HWND(window as *mut _);
		if PostMessageW(Some(window), BLUETOOTH, WPARAM(0), LPARAM(news as isize)).is_err() {
			drop(Box::from_raw(news));
		}
	}
}

/// The names of whatever is connected, for the first page.
pub fn connected() -> Result<Vec<String>> {
	let status = BluetoothConnectionStatus::Connected;
	let mut names = Vec::new();
	for filter in [
		BluetoothDevice::GetDeviceSelectorFromConnectionStatus(status)?,
		BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(status)?,
	] {
		for device in DeviceInformation::FindAllAsyncAqsFilter(&filter)?.join()? {
			let name = device.Name()?.to_string_lossy();
			if !name.is_empty() && !names.contains(&name) {
				names.push(name);
			}
		}
	}
	Ok(names)
}

struct Pairing {
	id: String,
	custom: DeviceInformationCustomPairing,
	going: IAsyncOperation<DevicePairingResult>,
	/// Until somebody compared the numbers.
	question: Option<(DevicePairingRequestedEventArgs, Deferral)>,
}

struct Worker {
	window: isize,
	own: mpsc::Sender<Wish>,
	/// They stop once they are dropped by us.
	watchers: Vec<DeviceWatcher>,
	paired: HashMap<String, DeviceInformation>,
	new: HashMap<String, DeviceInformation>,
	looking: bool,
	/// By container.
	batteries: HashMap<String, u8>,
	/// When the batteries were read, and for which containers.
	looked: Option<(Instant, Vec<String>)>,
	pairing: Option<Pairing>,
	connecting: Option<(String, Instant)>,
}

impl Worker {
	fn run(mut self, wishes: &mpsc::Receiver<Wish>) {
		loop {
			let wait = if self.connecting.is_some() {
				SOON
			} else {
				LOOK
			};
			match wishes.recv_timeout(wait) {
				Ok(wish) => {
					self.grant(wish);
					// They often come in groups.
					while let Ok(wish) = wishes.try_recv() {
						self.grant(wish);
					}
				}
				Err(RecvTimeoutError::Timeout) => (),
				Err(RecvTimeoutError::Disconnected) => return,
			}
			if self.watchers.is_empty() {
				continue;
			}
			let devices = self.devices();
			if let Some((id, since)) = &self.connecting {
				let there = devices.iter().any(|d| d.id == *id && d.connected);
				if there || since.elapsed() > CONNECT {
					let id = id.clone();
					self.connecting = None;
					self.tell(devices);
					post(self.window, News::Done(id, there));
					continue;
				}
			}
			self.tell(devices);
		}
	}

	fn tell(&self, devices: Vec<Device>) {
		let looking = self.looking;
		post(self.window, News::State(State { devices, looking }));
	}

	fn grant(&mut self, wish: Wish) {
		match wish {
			Wish::Look => self.look(),
			Wish::Rest => {
				self.stop_pairing();
				self.connecting = None;
				for watcher in self.watchers.drain(..) {
					let _ = watcher.Stop();
				}
				self.looking = false;
			}
			Wish::Looked => self.looking = false,
			Wish::Added(paired, device) => {
				if let Ok(id) = device.Id() {
					self.list(paired).insert(id.to_string_lossy(), device);
				}
			}
			Wish::Updated(paired, update) => {
				let id = update.Id().map(|i| i.to_string_lossy());
				if let Some(device) = id.ok().and_then(|id| self.list(paired).get(&id).cloned()) {
					let _ = device.Update(&update);
				}
			}
			Wish::Removed(paired, id) => {
				self.list(paired).remove(&id);
			}
			Wish::Number(question, deferral) => self.number(question, deferral),
			Wish::Paired(id, worked) => {
				if self.pairing.take_if(|p| p.id == id).is_some() {
					if worked && let Some(device) = self.new.remove(&id) {
						// Until Windows says so itself.
						self.paired.insert(id.clone(), device);
					}
					let devices = self.devices();
					self.tell(devices);
					post(self.window, News::Done(id, worked));
				}
			}
			Wish::Ask(ask) => self.ask(ask),
		}
	}

	fn ask(&mut self, ask: Ask) {
		match ask {
			Ask::Pair(id) => {
				if self.pair(&id).is_err() {
					post(self.window, News::Done(id, false));
				}
			}
			Ask::Answer(same) => {
				let question = self.pairing.as_mut().and_then(|p| p.question.take());
				if let Some((question, deferral)) = question {
					if same {
						let _ = question.Accept();
					}
					let _ = deferral.Complete();
				}
				if !same {
					self.stop_pairing();
				}
			}
			Ask::StopPairing => self.stop_pairing(),
			Ask::Connect(id) => {
				if self.sound(&id, KSPROPERTY_ONESHOT_RECONNECT) {
					self.connecting = Some((id, Instant::now()));
				} else {
					post(self.window, News::Done(id, false));
				}
			}
			Ask::Disconnect(id) => {
				self.sound(&id, KSPROPERTY_ONESHOT_DISCONNECT);
			}
			Ask::Forget(id) => self.forget(&id),
			Ask::Leave | Ask::Switch(_) => (),
		}
	}

	fn list(&mut self, paired: bool) -> &mut HashMap<String, DeviceInformation> {
		match paired {
			true => &mut self.paired,
			false => &mut self.new,
		}
	}

	/// New devices are only looked for once, because it takes time away from
	/// music and controllers.
	fn look(&mut self) {
		if !self.watchers.is_empty() {
			return;
		}
		self.paired.clear();
		self.new.clear();
		for paired in [true, false] {
			let filters = [
				BluetoothDevice::GetDeviceSelectorFromPairingState(paired),
				BluetoothLEDevice::GetDeviceSelectorFromPairingState(paired),
			];
			let [Ok(classic), Ok(low_energy)] = filters else {
				continue;
			};
			let (classic, low_energy) = (classic.to_string_lossy(), low_energy.to_string_lossy());
			let filter = HSTRING::from(format!("({classic}) OR ({low_energy})"));
			if let Ok(watcher) = self.start(&filter, paired) {
				self.watchers.push(watcher);
				self.looking |= !paired;
			}
		}
	}

	fn start(&self, filter: &HSTRING, paired: bool) -> Result<DeviceWatcher> {
		let wanted = [CONNECTED, CONTAINER, ADDRESS, MAJOR, MINOR, APPEARANCE];
		let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
			filter,
			&strings(&wanted),
			DeviceInformationKind::AssociationEndpoint,
		)?;
		let own = self.own.clone();
		watcher.Added(&TypedEventHandler::new(
			move |_, device: windows::core::Ref<DeviceInformation>| {
				let _ = own.send(Wish::Added(paired, device.ok()?.clone()));
				Ok(())
			},
		))?;
		let own = self.own.clone();
		watcher.Updated(&TypedEventHandler::new(
			move |_, update: windows::core::Ref<DeviceInformationUpdate>| {
				let _ = own.send(Wish::Updated(paired, update.ok()?.clone()));
				Ok(())
			},
		))?;
		let own = self.own.clone();
		watcher.Removed(&TypedEventHandler::new(
			move |_, update: windows::core::Ref<DeviceInformationUpdate>| {
				let id = update.ok()?.Id()?.to_string_lossy();
				let _ = own.send(Wish::Removed(paired, id));
				Ok(())
			},
		))?;
		if !paired {
			let own = self.own.clone();
			watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
				let _ = own.send(Wish::Looked);
				Ok(())
			}))?;
		}
		watcher.Start()?;
		Ok(watcher)
	}

	fn devices(&mut self) -> Vec<Device> {
		let new = self
			.new
			.iter()
			.filter(|(id, _)| !self.paired.contains_key(*id));
		let all = self.paired.iter().map(|d| (d, true));
		let mut found: Vec<(Device, String)> = all
			.chain(new.map(|d| (d, false)))
			.filter_map(|((id, info), paired)| describe(id, info, paired).ok())
			.collect();
		found.sort_by(|a, b| a.0.id.cmp(&b.0.id));

		let mut connected: Vec<String> = found
			.iter()
			.filter(|(d, container)| d.paired && d.connected && !container.is_empty())
			.map(|(_, container)| container.clone())
			.collect();
		connected.sort();
		connected.dedup();
		let known =
			|(at, which): &(Instant, Vec<String>)| at.elapsed() < LOOK && *which == connected;
		if !self.looked.as_ref().is_some_and(known) {
			let read = |c: &String| battery(c).ok().flatten().map(|b| (c.clone(), b));
			self.batteries = connected.iter().filter_map(read).collect();
			self.looked = Some((Instant::now(), connected));
		}
		let sounds = if found.iter().any(|(d, _)| d.paired) {
			endpoints().unwrap_or_default()
		} else {
			Vec::new()
		};
		let devices = found.into_iter().map(|(mut device, container)| {
			if device.paired {
				let mut own = sounds
					.iter()
					.filter(|s| s.belongs_to(&container, &device.address));
				device.sound = own.clone().next().is_some();
				device.playing = device.connected && own.any(|s| s.playing);
				device.battery = self.batteries.get(&container).copied();
			}
			device
		});
		tidy(devices.collect())
	}

	fn pair(&mut self, id: &str) -> Result<()> {
		self.stop_pairing();
		let device = self.new.get(id).ok_or(E_FAIL)?;
		let custom = device.Pairing()?.Custom()?;
		let own = self.own.clone();
		custom.PairingRequested(&TypedEventHandler::new(
			move |_, question: windows::core::Ref<DevicePairingRequestedEventArgs>| {
				let question = question.ok()?.clone();
				match question.PairingKind()? {
					// It was just asked for.
					DevicePairingKinds::ConfirmOnly => question.Accept()?,
					// Old ones without a display nearly always want this.
					DevicePairingKinds::ProvidePin => question.AcceptWithPin(h!("0000"))?,
					_ => {
						let deferral = question.GetDeferral()?;
						let _ = own.send(Wish::Number(question, deferral));
					}
				}
				Ok(())
			},
		))?;
		let kinds = DevicePairingKinds::ConfirmOnly
			| DevicePairingKinds::DisplayPin
			| DevicePairingKinds::ConfirmPinMatch
			| DevicePairingKinds::ProvidePin;
		let going = custom.PairAsync(kinds)?;
		let (waiting, own, name) = (going.clone(), self.own.clone(), id.to_string());
		thread::spawn(move || {
			let status = waiting.join().and_then(|r| r.Status());
			let worked = matches!(
				status,
				Ok(DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired)
			);
			let _ = own.send(Wish::Paired(name, worked));
		});
		self.pairing = Some(Pairing {
			id: id.into(),
			custom,
			going,
			question: None,
		});
		Ok(())
	}

	fn number(&mut self, question: DevicePairingRequestedEventArgs, deferral: Deferral) {
		let from = question.DeviceInformation().and_then(|d| d.Id());
		let from = from.map(|i| i.to_string_lossy()).unwrap_or_default();
		let Some(pairing) = self.pairing.as_mut().filter(|p| p.id == from) else {
			let _ = deferral.Complete();
			return;
		};
		let pin = question.Pin().unwrap_or_default().to_string_lossy();
		let step = if question.PairingKind() == Ok(DevicePairingKinds::DisplayPin) {
			// The device checks it on its own.
			let _ = question.Accept();
			let _ = deferral.Complete();
			Step::Type(pin)
		} else {
			pairing.question = Some((question, deferral));
			Step::Compare(pin)
		};
		post(self.window, News::Asked(from, step));
	}

	fn stop_pairing(&mut self) {
		if let Some(pairing) = self.pairing.take() {
			if let Some((_, deferral)) = pairing.question {
				let _ = deferral.Complete();
			}
			let _ = pairing.going.Cancel();
			drop(pairing.custom);
		}
	}

	/// Both halves, if it has two.
	fn forget(&mut self, id: &str) {
		let address = |info: &DeviceInformation| text(info, ADDRESS);
		let wanted = self.paired.get(id).map(address).unwrap_or_default();
		for (other, info) in &self.paired {
			if other == id || (!wanted.is_empty() && address(info) == wanted) {
				let _ = info.Pairing().and_then(|p| p.UnpairAsync()?.join());
			}
		}
	}

	/// Tells the sound driver to connect or disconnect. Returns whether it
	/// understood.
	fn sound(&self, id: &str, what: KSPROPERTY_BTAUDIO) -> bool {
		let Some(info) = self.paired.get(id) else {
			return false;
		};
		let (container, address) = (container(info), text(info, ADDRESS));
		let sounds = endpoints().unwrap_or_default();
		let own = sounds.iter().filter(|s| s.belongs_to(&container, &address));
		// One for music and one for calls.
		own.filter(|s| s.send(what).is_ok()).count() > 0
	}
}

fn strings(texts: &[&HSTRING]) -> IIterable<HSTRING> {
	let texts: Vec<HSTRING> = texts.iter().map(|t| (*t).clone()).collect();
	texts.into()
}

fn value(info: &DeviceInformation, name: &HSTRING) -> Result<IPropertyValue> {
	info.Properties()?.Lookup(name)?.cast()
}

fn text(info: &DeviceInformation, name: &HSTRING) -> String {
	let text = value(info, name).and_then(|v| v.GetString());
	text.unwrap_or_default().to_string_lossy()
}

/// Windows isn't clear about the size of some.
fn number(info: &DeviceInformation, name: &HSTRING) -> Option<u16> {
	let value = value(info, name).ok()?;
	let small = value
		.GetUInt16()
		.or_else(|_| value.GetUInt8().map(u16::from));
	small
		.ok()
		.or_else(|| value.GetUInt32().ok()?.try_into().ok())
}

fn container(info: &DeviceInformation) -> String {
	let container = value(info, CONTAINER).and_then(|v| v.GetGuid());
	container.map_or(String::new(), |c| format!("{c:?}").to_lowercase())
}

/// The device and its container.
fn describe(id: &str, info: &DeviceInformation, paired: bool) -> Result<(Device, String)> {
	let class = number(info, MAJOR).zip(number(info, MINOR));
	let class = class.map(|(major, minor)| Kind::from_class(major, minor));
	let appearance = || number(info, APPEARANCE).map(Kind::from_appearance);
	let device = Device {
		id: id.into(),
		address: text(info, ADDRESS),
		low_energy: id.starts_with("BluetoothLE#"),
		name: info.Name()?.to_string_lossy(),
		kind: class.or_else(appearance).unwrap_or_default(),
		paired,
		connected: value(info, CONNECTED).and_then(|v| v.GetBoolean()) == Ok(true),
		..Device::default()
	};
	Ok((device, container(info)))
}

/// In percent, from whichever part of the device knows it.
fn battery(container: &str) -> Result<Option<u8>> {
	let filter = format!("System.Devices.ContainerId:=\"{{{container}}}\"");
	let parts = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
		&HSTRING::from(filter),
		&strings(&[BATTERY]),
		DeviceInformationKind::Device,
	)?;
	let parts = parts.join()?.into_iter();
	Ok(parts
		.filter_map(|p| number(&p, BATTERY))
		.find_map(|b| u8::try_from(b).ok().filter(|b| *b <= 100)))
}

/// Something Windows can play to or record from.
struct Endpoint {
	device: IMMDevice,
	container: String,
	playing: bool,
}

fn endpoints() -> Result<Vec<Endpoint>> {
	// SAFETY: plain COM calls.
	unsafe {
		let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
		let playing = all.GetDefaultAudioEndpoint(eRender, eConsole);
		let playing = playing.and_then(|d| owned(d.GetId()?)).unwrap_or_default();
		// Those of a device that isn't connected count as unplugged.
		let states = DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0);
		let found = all.EnumAudioEndpoints(eAll, states)?;
		let mut endpoints = Vec::new();
		for n in 0..found.GetCount()? {
			let device = found.Item(n)?;
			let store: IPropertyStore = device.OpenPropertyStore(STGM_READ)?;
			let container = store.GetValue(&PKEY_Device_ContainerId);
			let container = container
				.and_then(|c| owned(PropVariantToStringAlloc(&c)?))
				.unwrap_or_default();
			endpoints.push(Endpoint {
				playing: !playing.is_empty() && owned(device.GetId()?)? == playing,
				container: container.trim_matches(['{', '}']).to_lowercase(),
				device,
			});
		}
		Ok(endpoints)
	}
}

/// Takes a text Windows made and frees it.
unsafe fn owned(text: PWSTR) -> Result<String> {
	// SAFETY: the caller got it from Windows.
	unsafe {
		let copy = text.to_string();
		CoTaskMemFree(Some(text.0.cast::<c_void>()));
		Ok(copy?)
	}
}

impl Endpoint {
	fn belongs_to(&self, container: &str, address: &str) -> bool {
		if !container.is_empty() && self.container == container {
			return true;
		}
		// The driver of some has the address in its name.
		let address = address.replace(':', "").to_lowercase();
		address.len() == 12
			&& self
				.driver()
				.is_ok_and(|d| d.to_lowercase().contains(&address))
	}

	/// The name of the driver behind it.
	fn driver(&self) -> Result<String> {
		// SAFETY: plain COM calls.
		unsafe {
			let parts: IDeviceTopology = self.device.Activate(CLSCTX_ALL, None)?;
			owned(parts.GetConnector(0)?.GetDeviceIdConnectedTo()?)
		}
	}

	fn send(&self, what: KSPROPERTY_BTAUDIO) -> Result<()> {
		let property = KSIDENTIFIER {
			Anonymous: KSIDENTIFIER_0 {
				Anonymous: KSIDENTIFIER_0_0 {
					Set: KSPROPSETID_BtAudio,
					Id: what.0 as u32,
					Flags: KSPROPERTY_TYPE_GET,
				},
			},
		};
		let driver = HSTRING::from(self.driver()?);
		// SAFETY: plain COM calls. This property has no value.
		unsafe {
			let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
			let device = all.GetDevice(PCWSTR(driver.as_ptr()))?;
			let control: IKsControl = device.Activate(CLSCTX_ALL, None)?;
			let size = size_of::<KSIDENTIFIER>() as u32;
			let mut written = 0;
			control.KsProperty(&property, size, std::ptr::null_mut(), 0, &mut written)
		}
	}
}
