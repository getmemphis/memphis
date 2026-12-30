//! Networks for `tools/vm/wifi.ps1`, since virtual machines have none. The
//! right password is always "right-password".

use std::{sync::mpsc, thread, time::Duration};

use memphis_core::wifi::{Access, Ask, Auth, Found, Link, Lock, Network, State, Why, merge};
use windows::Win32::Foundation::HWND;

use crate::wlan::{News, Wish, post};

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
