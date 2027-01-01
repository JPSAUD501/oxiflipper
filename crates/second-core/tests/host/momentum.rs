// SPDX-License-Identifier: GPL-3.0-only

//! The packets for the second core, against what Momentum's own code asks of the same library of ST. A radio of ours reads
//! the packets and writes them down as the recordings do. What is not the same on purpose stands in the test.

use crate::radio::{Radio, connected, disconnected, of_st, paired, written};
use oxiflipper_bluetooth::{
    Address, AddressKind, Beacon, Name, Pace, Pairing, Power, Profile, RootKeys, information,
    serial::{self, LONGEST},
};
use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_hid::BluetoothIdentity;
use oxiflipper_parts::identity::Case as Color;
use oxiflipper_second_core::{About, Host, Kind, Layout, News, Role};

/// The Flipper of the oracle, in tools/oracle/shim/computer.c.
const CHIP: u32 = 0x123456;
const FLIPPER: Address = Address::of_chip(CHIP);

fn find<'a>(golden: &'a Golden, name: &str) -> &'a Case {
    golden.cases().iter().find(|case| case.name() == name).unwrap_or_else(|| panic!("{name} was recorded"))
}

fn with_ours(line: &str, differences: &[(&str, &str)]) -> String {
    differences.iter().fold(line.to_owned(), |line, (theirs, ours)| line.replace(theirs, ours))
}

fn from_hex(digits: &str) -> Vec<u8> {
    (0..digits.len() / 2).map(|at| u8::from_str_radix(&digits[at * 2..][..2], 16).expect("hex")).collect()
}

pub fn about() -> About {
    About {
        software: information::software_revision("e1784e7a", "dev", "6912", "25-12-2026"),
        protocol: Name::new("0.25"),
    }
}

pub fn host(role: Role) -> Host {
    host_with(role, &Layout::EMPTY)
}

pub fn host_with(role: Role, layout: &Layout) -> Host {
    let keys = RootKeys {
        encryption: core::array::from_fn(|byte| 0xE0 + byte as u8),
        identity: core::array::from_fn(|byte| 0xD0 + byte as u8),
    };
    Host::new(role, layout, keys, CHIP, Kind::Light)
}

pub fn phone(room: u16) -> Host {
    host(Role::Phone { profile: serial::profile(FLIPPER, "Oracle", Some(Color::White)), about: about(), room })
}

/// A key of 8 bytes is enough there.
const KEYS: (&str, &str) = ("key 8 to 16", "key 16 to 16");

#[test]
fn a_phone_is_told_what_momentum_tells() {
    let (mut radio, mut host) = (Radio::default(), phone(1024));
    radio.talk(&mut host, 0);
    radio.talk(&mut host, 60_000);

    // The two sizes: upstream makes the service again for each text. The room is only there once somebody uses it.
    let differences = [
        KEYS,
        ("2A28, always 28", "2A28, up to 39"),
        ("03f6666d-ae5e-47c8-8e1a-5d873eb5a933, always 4", "03f6666d-ae5e-47c8-8e1a-5d873eb5a933, up to 7"),
        ("00 and three bytes of the memory after it", "00000000"),
    ];
    let golden = open("bluetooth/profile");
    let momentum: Vec<String> =
        find(&golden, "serial").all("asked").map(|line| with_ours(line, &differences)).collect();
    let no_room = "value 19ed82ae-ed21-4c9d-4145-228e63fe0000, 00000000";
    radio.asked.retain(|line| line != no_room);
    assert_eq!(radio.asked, momentum);
}

#[test]
fn a_computer_is_told_what_momentum_tells() {
    let identity = BluetoothIdentity::of_remote(FLIPPER, "Oracle", Name::EMPTY);
    let (mut radio, mut host) =
        (Radio::default(), host(Role::Keyboard { profile: identity.profile(), about: about() }));
    radio.talk(&mut host, 0);
    radio.talk(&mut host, 60_000);

    let golden = open("bluetooth/profile");
    let is_hid = |line: &str| line.starts_with("characteristic 2A4") || line.starts_with("value 2A4B");
    let differences = [
        KEYS,
        ("2A28, always 28", "2A28, up to 39"),
        ("03f6666d-ae5e-47c8-8e1a-5d873eb5a933, always 4", "03f6666d-ae5e-47c8-8e1a-5d873eb5a933, up to 7"),
        // The lamps take four places more, at the end.
        ("service 1812, places 21", "service 1812, places 24"),
        ("value 2A4A, an address of 01010003", "value 2A4A, 01010003"),
    ];
    let momentum = find(&golden, "remote").all("asked").filter(|line| !is_hid(line));
    let momentum: Vec<String> = momentum.map(|line| with_ours(line, &differences)).collect();
    // `protocols/hid` proves what is in the service. Here it is that each step comes, and in which order.
    radio.asked.retain(|line| !is_hid(line) && !line.starts_with("descriptor 2908, value 0102"));
    assert_eq!(radio.asked, momentum);
}

#[test]
fn pairing_asks_what_momentum_asks() {
    let golden = open("bluetooth/pairing");
    let ways =
        [("open", Pairing::Open), ("shows a code", Pairing::ShowCode), ("compares codes", Pairing::CompareCodes)];
    for (way, pairing) in ways {
        for (keeps, keeps_devices) in [("keeps", true), ("forgets", false)] {
            let profile = Profile { pairing, keeps_devices, ..serial::profile(FLIPPER, "Oracle", None) };
            let (mut radio, mut host) = (Radio::default(), host(Role::Phone { profile, about: about(), room: 1024 }));
            radio.talk(&mut host, 0);
            radio.asked.retain(|line| line.starts_with("pairing") || line.starts_with("authentication"));
            let name = format!("{way}, {keeps}");
            let momentum: Vec<String> =
                find(&golden, &name).all("asked").map(|line| with_ours(line, &[KEYS])).collect();
            assert_eq!(radio.asked, momentum, "{name}");
        }
    }
}

#[test]
fn a_session_goes_as_with_momentum() {
    for case in open("bluetooth/serial").cases() {
        let mut events = case.get("events").split(' ');
        let size: u16 = events.next().expect("the size is first").parse().expect("it is a number");
        let (mut radio, mut host) = (Radio::default(), phone(size));
        radio.talk(&mut host, 0);
        radio.tell(&mut host, &connected(6), 0);
        // Larger than a real one, so that the longest message fits.
        radio.tell(&mut host, &of_st(0x0C03, &(LONGEST + 3).to_le_bytes()), 0);
        radio.tell(&mut host, &paired(0), 0);
        let receive = radio.place("19ed82ae-ed21-4c9d-4145-228e62fe0000");
        let session = radio.place("19ed82ae-ed21-4c9d-4145-228e64fe0000");
        let is_told = "value 19ed82ae-ed21-4c9d-4145-228e64fe0000, 01000000";
        assert_eq!(radio.asked.pop().as_deref(), Some(is_told));
        let mut lines = vec![radio.asked.pop().expect("the room comes before")];
        radio.asked.clear();

        let mut why = None;
        for event in events {
            match event.split_once(':').unwrap_or((event, "")) {
                ("phone", bytes) => {
                    let count: usize = bytes.parse().expect("it is a number");
                    let packet = written(receive, &vec![0; count]);
                    if let Some(News::Received(bytes)) = radio.tell(&mut host, &packet, 0) {
                        lines.push(format!("received {}", bytes.len()));
                    }
                }
                ("read", _) => {
                    host.emptied();
                    radio.talk(&mut host, 0);
                }
                ("open", _) => lines.push(is_told.to_owned()),
                ("session", bytes) => {
                    radio.tell(&mut host, &written(session, &from_hex(bytes)), 0);
                }
                ("send", bytes) => {
                    let message = vec![0; bytes.parse().expect("it is a number")];
                    if message.len() > usize::from(LONGEST) {
                        assert!(!host.send(&message));
                        lines.push("too long".to_owned());
                    } else {
                        assert!(host.send(&message));
                        radio.talk(&mut host, 0);
                        assert!(!host.is_free(), "until the phone has it");
                        radio.tell(&mut host, &of_st(0x0C17, &[]), 0);
                        assert!(host.is_free());
                    }
                }
                ("close", _) => why = radio.tell(&mut host, &disconnected(), 0).map(|news| format!("{news:?}")),
                _ => panic!("{event}"),
            }
            lines.append(&mut radio.asked);
        }

        // Upstream goes on after an overrun, and starts the whole profile again for a new session. Here the phone is let
        // go in both, which is how a new session begins.
        let leaves = "FC93 010813";
        let expected: Vec<String> = match case.name() {
            "too much" => ["value 19ed82ae-ed21-4c9d-4145-228e63fe0000, 00000040", "received 60", leaves]
                .map(str::to_owned)
                .to_vec(),
            "session" => {
                assert_eq!(why.as_deref(), Some("Closed(Restart)"));
                vec![
                    "value 19ed82ae-ed21-4c9d-4145-228e63fe0000, 00000400".to_owned(),
                    is_told.to_owned(),
                    leaves.to_owned(),
                    "value 19ed82ae-ed21-4c9d-4145-228e63fe0000, 00000000".to_owned(),
                    "value 19ed82ae-ed21-4c9d-4145-228e64fe0000, 00000000".to_owned(),
                ]
            }
            _ => case.all("asked").map(str::to_owned).collect(),
        };
        assert_eq!(lines, expected, "{}", case.name());
    }
}

#[test]
fn a_beacon_asks_what_momentum_asks() {
    for case in open("bluetooth/beacon").cases() {
        let mut words = case.name().split(' ');
        let mut number = || words.next().expect("four words").parse::<u32>().expect("it is a number");
        let (least, most, step) = (number(), number(), number());
        let power = u8::try_from(step).ok().and_then(Power::of_step).expect("the radio has it");
        let says = case.get("asked").strip_prefix("beacon says ").expect("the data is first");
        let address = Address([0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
        let beacon = Beacon::new(address, AddressKind::Public, Pace::between(least, most), power, &from_hex(says));

        let (mut radio, mut host) = (Radio::default(), host(Role::Alone));
        radio.talk(&mut host, 0);
        radio.asked.clear();
        host.beacon(beacon);
        radio.talk(&mut host, 0);
        let momentum: Vec<&str> = case.all("asked").collect();
        assert_eq!(radio.asked, momentum);
        assert_eq!(host.beacon_on(), beacon.as_ref());
    }
}
