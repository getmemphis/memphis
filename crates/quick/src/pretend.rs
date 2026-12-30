//! Networks and devices for `tools/vm/wifi.ps1` and `tools/vm/bluetooth.ps1`,
//! since virtual machines have none. The right password is always
//! "right-password".

use std::{sync::mpsc, thread, time::Duration};

use memphis_core::bluetooth::{self, Device, Kind, Step};
use memphis_core::wifi::{Access, Ask, Auth, Found, Link, Lock, Network, State, Why, merge};
use windows::Win32::Foundation::HWND;

use crate::{
	bt,
	wlan::{News, Wish, post},
};

fn networks() -> Vec<Network> {
	let wpa = Lock::Password(Auth::Wpa2);
	let found = |name: &str, quality, used: bool, lock| Found {
		ssid: name.into(),
		profile: used.then(|| name.into()),
		quality,
		lock,
		connected: name == "Home 5G",
	};
	let mut all = vec![
		found("Home 5G", 90, true, wpa),
		found("Home", 80, true, wpa),
		found("Upstairs", 60, false, wpa),
		found("Kebab Corner Guest", 40, false, Lock::Open),
	];
	all.extend((10..25).map(|n| found(&format!("Neighbour {n}"), 20, false, wpa)));
	merge(all, &[])
}

pub fn watch(window: HWND) -> mpsc::Sender<Wish> {
	let (sender, wishes) = mpsc::channel();
	let window = window.0 as isize;
	thread::spawn(move || {
		let mut networks = networks();
		let connect = |networks: &mut Vec<Network>, name: Option<&str>| {
			for network in networks.iter_mut() {
				network.connected = name == Some(&network.name);
				if network.connected {
					network.profile = Some(network.name.clone());
				}
			}
			networks.sort_by_key(|n| (!n.connected, n.profile.is_none()));
		};
		while let Ok(wish) = wishes.recv() {
			if matches!(wish, Wish::Ask(Ask::Join { .. } | Ask::Connect(_))) {
				thread::sleep(Duration::from_millis(500));
			}
			match wish {
				Wish::Ask(Ask::Join { profile, xml }) => {
					let right = xml.contains(">right-password<") || !xml.contains("sharedKey");
					if right {
						connect(&mut networks, Some(&profile));
						post(window, News::Joined(profile));
					} else {
						post(window, News::NotJoined(profile, Why::Password));
					}
				}
				Wish::Ask(Ask::Connect(profile)) => {
					connect(&mut networks, Some(&profile));
					post(window, News::Joined(profile));
				}
				Wish::Ask(Ask::Disconnect) => connect(&mut networks, None),
				Wish::Ask(Ask::Forget(profile)) => {
					networks.retain(|n| n.profile.as_ref() != Some(&profile));
				}
				_ => (),
			}
			let state = State {
				access: Access::Yes,
				networks: networks.clone(),
				link: Link::Internet,
				speed: Some(412),
			};
			post(window, News::State(state));
		}
	});
	sender
}

fn devices() -> Vec<Device> {
	let new = |name: &str, kind| Device {
		id: name.into(),
		name: name.into(),
		kind,
		..Device::default()
	};
	let paired = |name: &str, kind, connected, battery| Device {
		paired: true,
		connected,
		battery,
		sound: matches!(kind, Kind::Headphones | Kind::Speaker),
		playing: name == "Headphones",
		..new(name, kind)
	};
	vec![
		paired("Headphones", Kind::Headphones, true, Some(70)),
		paired("Mouse", Kind::Mouse, true, Some(45)),
		paired("Kitchen speaker", Kind::Speaker, false, None),
		paired("Old speaker", Kind::Speaker, false, None),
		new("Keyboard K2", Kind::Keyboard),
		new("Pixel", Kind::Phone),
		new("Broken", Kind::Other),
	]
}

/// "Old speaker" and "Broken" never answer.
pub fn watch_bluetooth(window: HWND) -> mpsc::Sender<bt::Wish> {
	use bluetooth::Ask;
	let (sender, wishes) = mpsc::channel();
	let window = window.0 as isize;
	thread::spawn(move || {
		let mut devices = devices();
		let mut pairing = None;
		while let Ok(wish) = wishes.recv() {
			let mut done = None;
			let change = |devices: &mut Vec<Device>, id: &str, connected| {
				for device in devices.iter_mut().filter(|d| d.id == id) {
					(device.connected, device.paired) = (connected, true);
				}
			};
			if let bt::Wish::Ask(ask) = wish {
				thread::sleep(Duration::from_millis(400));
				match ask {
					Ask::Pair(id) => match id.as_str() {
						"Pixel" => {
							let step = Step::Compare("715024".into());
							bt::post(window, bt::News::Asked(id.clone(), step));
							pairing = Some(id);
						}
						"Keyboard K2" => {
							let step = Step::Type("482913".into());
							bt::post(window, bt::News::Asked(id.clone(), step));
							thread::sleep(Duration::from_millis(1500));
							change(&mut devices, &id, true);
							done = Some((id, true));
						}
						_ => done = Some((id, false)),
					},
					Ask::Answer(same) => {
						if let Some(id) = pairing.take().filter(|_| same) {
							change(&mut devices, &id, true);
							done = Some((id, true));
						}
					}
					Ask::Connect(id) => {
						let there = id != "Old speaker";
						change(&mut devices, &id, there);
						done = Some((id, there));
					}
					Ask::Disconnect(id) => change(&mut devices, &id, false),
					Ask::Forget(id) => devices.retain(|d| d.id != id),
					_ => (),
				}
			}
			let state = bluetooth::State {
				devices: bluetooth::tidy(devices.clone()),
				looking: true,
			};
			bt::post(window, bt::News::State(state));
			if let Some((id, worked)) = done {
				bt::post(window, bt::News::Done(id, worked));
			}
		}
	});
	sender
}
