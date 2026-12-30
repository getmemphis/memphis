//! Finds, joins and forgets Wi-Fi networks. The service and drivers can be
//! slow, so everything happens on a thread of its own.

use std::{
	ffi::c_void,
	ptr, slice,
	sync::mpsc::{self, RecvTimeoutError},
	thread,
	time::{Duration, Instant},
};

use memphis_core::wifi::{
	Access, Ask, Auth, Found, Link, Lock, Saved, State, Why, merge, only_saved,
};
use windows::{
	Foundation::TypedEventHandler,
	Networking::Connectivity::{
		ConnectionProfile, NetworkConnectivityLevel, NetworkInformation,
		NetworkStatusChangedEventHandler,
	},
	Security::Authorization::AppCapabilityAccess::{AppCapability, AppCapabilityAccessStatus},
	Win32::{
		Foundation::*,
		NetworkManagement::WiFi::*,
		System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
		UI::WindowsAndMessaging::PostMessageW,
	},
	core::{GUID, HSTRING, PCWSTR, PWSTR, Result, h},
};

use crate::WIFI;

pub enum Wish {
	/// The page is open: look around again and again.
	Look,
	/// It is closed.
	Rest,
	Ask(Ask),
	/// Something is different now.
	Changed,
	/// Windows is done with joining this profile.
	Done(String, u32),
	/// Why it isn't going well so far.
	Trouble(String, u32),
}

pub enum News {
	State(State),
	Joined(String),
	NotJoined(String, Why),
}

/// Between two looks around.
const LOOK: Duration = Duration::from_secs(15);
/// While something is about to change.
const SOON: Duration = Duration::from_secs(2);
/// Windows usually gives up long before.
const JOIN: Duration = Duration::from_secs(30);
/// Checking for internet takes Windows a moment.
const CHECK: Duration = Duration::from_secs(6);
/// The question can also be one nobody sees.
const QUESTION: Duration = Duration::from_secs(30);

struct Joining {
	profile: String,
	since: Instant,
	/// Not remembered before, so nothing is lost by forgetting it.
	new: bool,
	reason: Option<u32>,
}

/// Posts `WIFI` with a `Box<News>`. Returns where to send what should happen.
pub fn watch(window: HWND) -> mpsc::Sender<Wish> {
	let (sender, wishes) = mpsc::channel();
	let window = window.0 as isize;
	let own = sender.clone();
	thread::spawn(move || {
		// SAFETY: this thread is only used for this.
		let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
		let changed = own.clone();
		let handler = NetworkStatusChangedEventHandler::new(move |_| {
			let _ = changed.send(Wish::Changed);
			Ok(())
		});
		let _ = NetworkInformation::NetworkStatusChanged(&handler);
		let Some(service) = Service::open(own) else {
			// Otherwise the page would wait for an answer.
			let access = Access::No;
			post(
				window,
				News::State(State {
					access,
					..State::default()
				}),
			);
			return;
		};
		Worker {
			service,
			window,
			looking: false,
			asked: None,
			joining: None,
			local_since: None,
		}
		.run(&wishes);
	});
	sender
}

struct Worker {
	service: Service,
	window: isize,
	looking: bool,
	/// Since when Windows asks for permission.
	asked: Option<Instant>,
	joining: Option<Joining>,
	/// Since when there is a connection without internet.
	local_since: Option<Instant>,
}

impl Worker {
	fn run(mut self, wishes: &mpsc::Receiver<Wish>) {
		let mut soon = false;
		loop {
			let wait = if soon || self.joining.is_some() {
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
				Err(RecvTimeoutError::Timeout) if self.looking && !soon => self.service.scan(),
				Err(RecvTimeoutError::Timeout) => (),
				Err(RecvTimeoutError::Disconnected) => return,
			}
			if let Some(j) = self.joining.take_if(|j| j.since.elapsed() > JOIN) {
				self.not_joined(j, Why::Away);
			}
			if self.looking {
				let state = self.state();
				soon = state.access == Access::Unknown || state.link == Link::Unknown;
				post(self.window, News::State(state));
			}
		}
	}

	fn grant(&mut self, wish: Wish) {
		match wish {
			Wish::Look => {
				self.looking = true;
				self.ask_permission();
				self.service.scan();
			}
			Wish::Rest => self.looking = false,
			Wish::Changed => (),
			Wish::Trouble(profile, reason) => {
				if let Some(j) = self.joining.as_mut().filter(|j| j.profile == profile) {
					j.reason = Some(reason);
				}
			}
			Wish::Done(profile, reason) => {
				let Some(j) = self.joining.take_if(|j| j.profile == profile) else {
					return;
				};
				if reason == WLAN_REASON_CODE_SUCCESS {
					self.local_since = None;
					post(self.window, News::Joined(profile));
				} else {
					let why = why(j.reason.unwrap_or(reason));
					self.not_joined(j, why);
				}
			}
			Wish::Ask(Ask::Join { profile, xml }) => {
				let new = !self.service.saved().iter().any(|s| s.profile == profile);
				let saved = self.service.save(&xml);
				self.join(profile, new, saved);
			}
			Wish::Ask(Ask::Connect(profile)) => self.join(profile, false, true),
			Wish::Ask(Ask::Disconnect) => self.service.disconnect(),
			Wish::Ask(Ask::Forget(profile)) => self.service.forget(&profile),
			Wish::Ask(Ask::Leave | Ask::Switch(_) | Ask::OpenPage) => (),
		}
	}

	fn join(&mut self, profile: String, new: bool, saved: bool) {
		let joining = Joining {
			since: Instant::now(),
			new,
			reason: None,
			profile,
		};
		if saved && self.service.connect(&joining.profile) {
			self.joining = Some(joining);
		} else {
			self.not_joined(joining, Why::Other);
		}
	}

	fn not_joined(&self, joining: Joining, why: Why) {
		if joining.new {
			self.service.forget(&joining.profile);
		}
		post(self.window, News::NotJoined(joining.profile, why));
	}

	fn ask_permission(&mut self) {
		if permission() == Some(AppCapabilityAccessStatus::UserPromptRequired) {
			self.asked.get_or_insert_with(Instant::now);
			// The answer comes later. Waiting for it would hold up the rest.
			if let Ok(capability) = AppCapability::Create(h!("wifiControl")) {
				let _ = capability.RequestAccessAsync();
			}
		}
	}

	fn state(&mut self) -> State {
		let saved = self.service.saved();
		let used = used();
		let (access, networks) = match self.service.found() {
			Some(found) => (Access::Yes, merge(found, &saved)),
			None => {
				let access = match permission() {
					Some(AppCapabilityAccessStatus::DeniedBySystem) => Access::LocationOff,
					Some(AppCapabilityAccessStatus::UserPromptRequired)
						if self.asked.is_some_and(|a| a.elapsed() < QUESTION) =>
					{
						Access::Unknown
					}
					_ => Access::No,
				};
				(
					access,
					only_saved(&saved, used.as_ref().map(|u| u.0.as_str())),
				)
			}
		};
		let level = used
			.as_ref()
			.and_then(|u| u.1.GetNetworkConnectivityLevel().ok());
		let link = match level {
			// Nothing to find out.
			None => Link::Internet,
			Some(NetworkConnectivityLevel::InternetAccess) => Link::Internet,
			Some(NetworkConnectivityLevel::ConstrainedInternetAccess) => Link::SignIn,
			_ => {
				let since = *self.local_since.get_or_insert_with(Instant::now);
				match since.elapsed() < CHECK {
					true => Link::Unknown,
					false => Link::NoInternet,
				}
			}
		};
		if matches!(link, Link::Internet | Link::SignIn) {
			self.local_since = None;
		}
		let speed = used.and_then(|(_, profile)| {
			let bits = profile
				.NetworkAdapter()
				.ok()?
				.OutboundMaxBitsPerSecond()
				.ok()?;
			u32::try_from(bits / 1_000_000).ok().filter(|s| *s > 0)
		});
		State {
			access,
			networks,
			link,
			speed,
		}
	}
}

pub fn post(window: isize, news: News) {
	let news = Box::into_raw(Box::new(news));
	// SAFETY: accepts any handle. Whoever gets the message frees the box.
	unsafe {
		let window = HWND(window as *mut _);
		if PostMessageW(Some(window), WIFI, WPARAM(0), LPARAM(news as isize)).is_err() {
			drop(Box::from_raw(news));
		}
	}
}

fn permission() -> Option<AppCapabilityAccessStatus> {
	AppCapability::Create(h!("wifiControl"))
		.ok()?
		.CheckAccess()
		.ok()
}

/// The Wi-Fi in use and its name. Works without permission.
pub fn used() -> Option<(String, ConnectionProfile)> {
	let profiles = NetworkInformation::GetConnectionProfiles().ok()?;
	let used = profiles.into_iter().find(|p| {
		let level = p.GetNetworkConnectivityLevel();
		p.IsWlanConnectionProfile().unwrap_or(false)
			&& level.is_ok_and(|l| l != NetworkConnectivityLevel::None)
	})?;
	let name = used.ProfileName().ok()?.to_string_lossy();
	Some((name, used))
}

fn why(reason: u32) -> Why {
	/// Where the handshake begins, in which the password is checked.
	const HANDSHAKE: u32 = WLAN_REASON_CODE_MSMSEC_KEY_START_TIMEOUT & !0xfff;
	match reason {
		WLAN_REASON_CODE_KEY_MISMATCH
		| WLAN_REASON_CODE_SECURITY_FAILURE
		| WLAN_REASON_CODE_PRE_SECURITY_FAILURE
		| HANDSHAKE..=WLAN_REASON_CODE_MSMSEC_MAX => Why::Password,
		WLAN_REASON_CODE_NOT_VISIBLE
		| WLAN_REASON_CODE_NETWORK_NOT_AVAILABLE
		| WLAN_REASON_CODE_ASSOCIATION_TIMEOUT => Why::Away,
		_ => Why::Other,
	}
}

fn text(units: &[u16]) -> String {
	let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
	String::from_utf16_lossy(&units[..end])
}

unsafe extern "system" fn on_news(data: *mut L2_NOTIFICATION_DATA, context: *mut c_void) {
	// SAFETY: Windows gives valid data, and the sender is never freed.
	unsafe {
		let (Some(data), Some(sender)) =
			(data.as_ref(), context.cast::<mpsc::Sender<Wish>>().as_ref())
		else {
			return;
		};
		let connection = || {
			let size = size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>();
			let fits = data.dwDataSize as usize >= size && !data.pData.is_null();
			let found = data.pData.cast::<WLAN_CONNECTION_NOTIFICATION_DATA>();
			fits.then(|| (text(&(*found).strProfileName), (*found).wlanReasonCode))
		};
		let wish = match WLAN_NOTIFICATION_ACM(data.NotificationCode as i32) {
			c if c == wlan_notification_acm_connection_complete => {
				connection().map(|(p, r)| Wish::Done(p, r))
			}
			c if c == wlan_notification_acm_connection_attempt_fail => {
				connection().map(|(p, r)| Wish::Trouble(p, r))
			}
			_ => Some(Wish::Changed),
		};
		let _ = sender.send(wish.unwrap_or(Wish::Changed));
	}
}

/// The Wi-Fi service, with the first adapter.
struct Service {
	handle: HANDLE,
	adapter: GUID,
}

impl Service {
	fn open(sender: mpsc::Sender<Wish>) -> Option<Self> {
		// Lives as long as the process, since Windows can call at any time.
		let context = Box::into_raw(Box::new(sender.clone())).cast_const().cast();
		// SAFETY: plain calls. What Windows made is freed.
		let service = unsafe {
			let (mut version, mut handle) = (0, HANDLE::default());
			if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
				return None;
			}
			let mut list = ptr::null_mut();
			if WlanEnumInterfaces(handle, None, &mut list) != 0 || list.is_null() {
				return None;
			}
			let adapter =
				((*list).dwNumberOfItems > 0).then(|| (*list).InterfaceInfo[0].InterfaceGuid);
			WlanFreeMemory(list.cast());
			let source = WLAN_NOTIFICATION_SOURCE_ACM;
			WlanRegisterNotification(
				handle,
				source,
				true,
				Some(on_news),
				Some(context),
				None,
				None,
			);
			Self {
				handle,
				adapter: adapter?,
			}
		};
		if let Ok(capability) = AppCapability::Create(h!("wifiControl")) {
			let handler = TypedEventHandler::new(move |_, _| {
				let _ = sender.send(Wish::Look);
				Ok(())
			});
			let _ = capability.AccessChanged(&handler);
			// It would stop telling otherwise.
			std::mem::forget(capability);
		}
		Some(service)
	}

	fn scan(&self) {
		// SAFETY: a plain call. Fails harmlessly without permission.
		unsafe { WlanScan(self.handle, &self.adapter, None, None, None) };
	}

	/// None without permission.
	fn found(&self) -> Option<Vec<Found>> {
		// SAFETY: the list has as many items as it says, and is freed.
		unsafe {
			let mut list = ptr::null_mut();
			match WlanGetAvailableNetworkList(self.handle, &self.adapter, 0, None, &mut list) {
				0 if !list.is_null() => (),
				e if e == ERROR_ACCESS_DENIED.0 => return None,
				// Switched off, for example.
				_ => return Some(Vec::new()),
			}
			let first = (&raw const (*list).Network).cast::<WLAN_AVAILABLE_NETWORK>();
			let networks = slice::from_raw_parts(first, (*list).dwNumberOfItems as usize);
			let found = networks
				.iter()
				.filter(|n| n.dot11BssType == dot11_BSS_type_infrastructure);
			let found = found.map(|n| {
				let length = (n.dot11Ssid.uSSIDLength as usize).min(n.dot11Ssid.ucSSID.len());
				let profile = text(&n.strProfileName);
				Found {
					ssid: n.dot11Ssid.ucSSID[..length].to_vec(),
					profile: (!profile.is_empty()).then_some(profile),
					quality: n.wlanSignalQuality.min(100) as u8,
					lock: lock(n),
					connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
				}
			});
			let found = found.collect();
			WlanFreeMemory(list.cast());
			Some(found)
		}
	}

	fn saved(&self) -> Vec<Saved> {
		// SAFETY: as in `found`.
		unsafe {
			let mut list = ptr::null_mut();
			if WlanGetProfileList(self.handle, &self.adapter, None, &mut list) != 0
				|| list.is_null()
			{
				return Vec::new();
			}
			let first = (&raw const (*list).ProfileInfo).cast::<WLAN_PROFILE_INFO>();
			let profiles = slice::from_raw_parts(first, (*list).dwNumberOfItems as usize);
			let saved = profiles.iter().map(|p| {
				let profile = text(&p.strProfileName);
				Saved {
					auto: self.joins_by_itself(&profile),
					profile,
				}
			});
			let saved = saved.collect();
			WlanFreeMemory(list.cast());
			saved
		}
	}

	fn joins_by_itself(&self, profile: &str) -> bool {
		let mut xml = PWSTR::null();
		// SAFETY: the name outlives the call. Windows made the text, so it is
		// freed.
		unsafe {
			let name = HSTRING::from(profile);
			let result = WlanGetProfile(
				self.handle,
				&self.adapter,
				&name,
				None,
				&mut xml,
				None,
				None,
			);
			if result != 0 || xml.is_null() {
				return false;
			}
			let auto = xml
				.to_string()
				.is_ok_and(|x| x.contains("<connectionMode>auto</connectionMode>"));
			WlanFreeMemory(xml.0.cast());
			auto
		}
	}

	fn save(&self, xml: &str) -> bool {
		let xml = HSTRING::from(xml);
		let save = |whose| {
			let mut reason = 0;
			// SAFETY: the text outlives the call.
			unsafe {
				WlanSetProfile(
					self.handle,
					&self.adapter,
					whose,
					&xml,
					PCWSTR::null(),
					true,
					None,
					&mut reason,
				)
			}
		};
		match save(0) {
			// Some PCs only let admins save networks for everyone.
			e if e == ERROR_ACCESS_DENIED.0 => save(WLAN_PROFILE_USER) == 0,
			result => result == 0,
		}
	}

	fn connect(&self, profile: &str) -> bool {
		let name = HSTRING::from(profile);
		let how = WLAN_CONNECTION_PARAMETERS {
			wlanConnectionMode: wlan_connection_mode_profile,
			strProfile: PCWSTR(name.as_ptr()),
			pDot11Ssid: ptr::null_mut(),
			pDesiredBssidList: ptr::null_mut(),
			dot11BssType: dot11_BSS_type_infrastructure,
			dwFlags: 0,
		};
		// SAFETY: everything outlives the call.
		unsafe { WlanConnect(self.handle, &self.adapter, &how, None) == 0 }
	}

	fn disconnect(&self) {
		// SAFETY: a plain call.
		unsafe { WlanDisconnect(self.handle, &self.adapter, None) };
	}

	fn forget(&self, profile: &str) {
		// SAFETY: the name outlives the call.
		unsafe { WlanDeleteProfile(self.handle, &self.adapter, &HSTRING::from(profile), None) };
	}
}

impl Drop for Service {
	fn drop(&mut self) {
		// SAFETY: opened in `open`.
		unsafe { WlanCloseHandle(self.handle, None) };
	}
}

fn lock(network: &WLAN_AVAILABLE_NETWORK) -> Lock {
	match network.dot11DefaultAuthAlgorithm {
		DOT11_AUTH_ALGO_80211_OPEN if !network.bSecurityEnabled.as_bool() => Lock::Open,
		DOT11_AUTH_ALGO_OWE => Lock::Private,
		DOT11_AUTH_ALGO_WPA_PSK => Lock::Password(Auth::Wpa),
		DOT11_AUTH_ALGO_RSNA_PSK => Lock::Password(Auth::Wpa2),
		DOT11_AUTH_ALGO_WPA3_SAE => Lock::Password(Auth::Wpa3),
		DOT11_AUTH_ALGO_WPA
		| DOT11_AUTH_ALGO_RSNA
		| DOT11_AUTH_ALGO_WPA3
		| DOT11_AUTH_ALGO_WPA3_ENT => Lock::Account,
		_ => Lock::Unknown,
	}
}

/// Opens the page of a network that wants a sign-in, in the browser.
pub fn open_page() -> Result<()> {
	use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
	// Any page without https is replaced by that of the network.
	let page = h!("http://www.msftconnecttest.com/redirect");
	// SAFETY: the text is static.
	let result = unsafe { ShellExecuteW(None, h!("open"), page, None, None, SW_SHOWNORMAL) };
	match result.0 as isize {
		..=32 => Err(windows::core::Error::from_thread()),
		_ => Ok(()),
	}
}
