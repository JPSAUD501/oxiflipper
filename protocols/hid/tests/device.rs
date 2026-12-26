// SPDX-License-Identifier: GPL-3.0-only

//! The device that a computer sees, against the one that it sees from Momentum. The reports are compared in
//! `protocols/badusb`, which has scripts that send them.

use oxiflipper_bluetooth::Uuid;
use oxiflipper_files::Writer;
use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_hid::{
    Address, AppAddress, BluetoothIdentity, Buttons, Key, Keyboard, Lamps, Link, Media, Mouse, Name, RemoteSettings,
    Report, Slots, UsbIdentity, bluetooth, usb,
};

fn described<'a>(golden: &'a Golden, link: &str) -> &'a Case {
    golden.cases().iter().find(|case| case.name() == link).expect("both are there")
}

/// Momentum's, with room for the keys above 101.
fn with_all_keys(report_map: &str) -> String {
    let (short, wide) = ("15002565050719002965", "150026FF000507190029FF");
    assert_eq!(report_map.matches(short).count(), 1);
    report_map.replace(short, wide)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

#[test]
fn the_cable_describes_what_momentum_does() {
    let golden = open("badusb/describe");
    let momentum = described(&golden, "usb");
    assert_eq!(hex(&usb::REPORT_MAP), with_all_keys(momentum.get("report_map")));

    let device = momentum.hex("device");
    let identity = UsbIdentity::default();
    assert_eq!(device[7], usb::MAX_CONTROL_PACKET_SIZE);
    assert_eq!(device[8..10], identity.vendor.to_le_bytes());
    assert_eq!(device[10..12], identity.product.to_le_bytes());
    assert_eq!(device[12..14], usb::RELEASE.to_le_bytes());
    assert_eq!((identity.manufacturer.as_str(), identity.name.as_str()), ("", ""));

    let configuration = momentum.hex("configuration");
    let (head, rest) = configuration.split_at(9);
    let (interface, rest) = rest.split_at(9);
    let (hid, endpoint) = rest.split_at(9);
    assert_eq!(head[7], usb::ATTRIBUTES);
    assert_eq!(u16::from(head[8]) * 2, usb::MAX_POWER_MA);
    assert_eq!(interface[6..8], [usb::SUBCLASS_BOOT, usb::PROTOCOL_KEYBOARD]);
    assert_eq!(hid[2..4], usb::HID_VERSION.to_le_bytes());
    assert_eq!(endpoint[4..6], usb::PACKET_SIZE.to_le_bytes());
    assert_eq!(endpoint[6], usb::INTERVAL_MS);
}

#[test]
fn bluetooth_describes_what_momentum_does() {
    let golden = open("badusb/describe");
    let momentum = described(&golden, "bluetooth");
    assert_eq!(hex(&bluetooth::REPORT_MAP), with_all_keys(momentum.get("report_map")));
    assert_eq!(bluetooth::INFORMATION.to_vec(), momentum.hex("information"));
    assert_eq!(bluetooth::APPEARANCE.to_string(), momentum.get("appearance"));
    assert_eq!(bluetooth::INTERVAL.start().to_string(), momentum.get("interval_from"));
    assert_eq!(bluetooth::INTERVAL.end().to_string(), momentum.get("interval_to"));

    // The Flipper of the oracle, in tools/oracle/shim/computer.c.
    let identity = BluetoothIdentity::of(Address([0x80, 0xE1, 0x26, 0x12, 0x34, 0x56]), "Oracle", None, Name::EMPTY);
    let mut address = identity.address.0;
    address.reverse();
    assert_eq!(address.to_vec(), momentum.hex("address"));
    assert_eq!(identity.name.as_str().as_bytes(), momentum.quoted("name"));
}

/// The remote of upstream, whose service has what the keyboard of a script has.
#[test]
fn a_computer_finds_the_services_of_momentum() {
    let golden = open("bluetooth/profile");
    let remote = described(&golden, "remote");
    let service: Vec<&str> = remote.all("asked").skip_while(|line| !line.starts_with("service 1812")).collect();
    assert_eq!(service[0], format!("service 1812, places {}", bluetooth::SERVICE.places() - 3));

    // What each has: its number, what can be done with it, and which report it is.
    let mut momentum: Vec<(String, String, Option<String>)> = Vec::new();
    for line in service {
        let word =
            |after: &str| line.split_once(after).map(|(_, rest)| rest.split(',').next().unwrap_or(rest).to_owned());
        if let (Some(number), Some(properties)) = (word("characteristic "), word("properties ")) {
            momentum.push((number, properties, None));
        } else if let (Some(report), Some(last)) = (word("descriptor 2908, value "), momentum.last_mut()) {
            last.2 = Some(report);
        }
    }
    let mut ours: Vec<_> = bluetooth::SERVICE
        .parts
        .iter()
        .map(|(_, part)| {
            let Uuid::Short(number) = part.uuid else { panic!("the service is Bluetooth's own") };
            let report = part.report.map(|report| hex(&report.bytes()));
            (format!("{number:04X}"), hex(&[part.properties.bits()]), report)
        })
        .collect();
    // The lamps take three places more, after all others.
    assert_eq!(ours.pop(), Some(("2A4D".into(), "0E".into(), Some("0102".into()))));
    assert_eq!(ours, momentum);
}

#[test]
fn the_remote_is_called_as_in_momentum() {
    let golden = open("bluetooth/profile");
    let flipper = Address([0x80, 0xE1, 0x26, 0x12, 0x34, 0x56]);
    for (case, name) in [("remote", ""), ("remote with a long name", "Sofa remote with a long name")] {
        let profile = BluetoothIdentity::of_remote(flipper, "Oracle", Name::new(name)).profile();
        let asked = |start: &str| described(&golden, case).all("asked").find_map(|line| line.strip_prefix(start));
        assert_eq!(asked("public address "), Some(hex(&profile.address.reversed()).as_str()), "{case}");
        assert_eq!(asked("name "), Some(profile.name.as_str()), "{case}");
        let service = hex(&profile.service.to_le_bytes());
        let seen = format!("128 to 160, services 02{service}, name {}", profile.name.as_str());
        assert_eq!(asked("seen every "), Some(seen.as_str()), "{case}");
    }
}

/// A computer knows a device by its address, so two that share one would take each other's pairing.
#[test]
fn an_app_is_nobody_else_by_bluetooth() {
    let flipper = Address([0x80, 0xE1, 0x26, 0xFF, 0x34, 0x56]);
    let app = |folder, address| BluetoothIdentity::of_app(flipper, "Oracle", folder, "Air Mouse", address, Name::EMPTY);
    let own = |folder| app(folder, AppAddress::Own).address;
    let script = BluetoothIdentity::of(flipper, "Oracle", None, Name::EMPTY).address;
    let remote = BluetoothIdentity::of_remote(flipper, "Oracle", Name::EMPTY).address;
    let all = [flipper, script, remote, own("air_mouse"), own("pc_monitor"), own("totp"), own("")];
    assert!(all.iter().enumerate().all(|(at, one)| !all[..at].contains(one)), "{all:?}");
    assert_eq!(app("air_mouse", AppAddress::Chosen(flipper)).address, own("air_mouse"));

    // `mac_xor` in upstream, which gives its scripts 2.
    assert_eq!(app("air_mouse", AppAddress::Numbered(2)).address, script);
    assert_eq!(app("air_mouse", AppAddress::Numbered(0x0100)).address.0[4], 0x35);
    assert_eq!(app("air_mouse", AppAddress::Own).name.as_str(), "Air Mouse Oracle");
}

/// As upstream writes it, in lib/momentum and in the app of the remote: `bt_hid_save_cfg`.
#[test]
fn the_name_of_the_remote_goes_from_one_firmware_to_the_other() {
    const FILE: &str = "Filetype: Flipper BT Remote Settings File\nVersion: 1\nname: Sofa remote\n";
    let settings = RemoteSettings::read(FILE.as_bytes()).expect("it is of this kind");
    assert_eq!(settings.name.as_str(), "Sofa remote");
    let mut text = [0; 128];
    let length = Writer::new(settings.lines()).fill(&mut text);
    assert_eq!(str::from_utf8(&text[..length]), Ok(FILE));

    let nameless = RemoteSettings::read(FILE.replace("name: Sofa remote", "name: ").as_bytes());
    assert_eq!(nameless.map(|settings| settings.name.is_empty()), Ok(true));
    assert!(RemoteSettings::read(FILE.replace("Remote", "Other").as_bytes()).is_err());
}

/// The boot protocol is in appendix B of USB's Device Class Definition for HID, 1.11: no number, and only keys.
#[test]
fn each_link_has_bytes_of_its_own() {
    let mut keyboard = Keyboard::default();
    assert!(keyboard.keys.press(Key::A));
    let keyboard = Report::Keyboard(keyboard);
    let mouse = Report::Mouse(Mouse { buttons: Buttons::RIGHT, x: 1, y: -1, wheel: 2 });
    let mut keys = Slots::default();
    assert!(keys.press(Media::MUTE) && keys.press(Media::GLOBE) && !keys.press(Media::PLAY));
    let media = Report::Media(keys);

    let said = |report: Report, link| report.bytes(link).map(|bytes| hex(&bytes));
    assert_eq!(said(keyboard, Link::Usb).as_deref(), Some("010000040000000000"));
    assert_eq!(said(keyboard, Link::UsbBoot).as_deref(), Some("0000040000000000"));
    assert_eq!(said(keyboard, Link::Bluetooth).as_deref(), Some("0000040000000000"));
    assert_eq!(said(mouse, Link::Usb).as_deref(), Some("020201FF02"));
    assert_eq!(said(mouse, Link::UsbBoot), None);
    assert_eq!(said(mouse, Link::Bluetooth).as_deref(), Some("0201FF02"));
    assert_eq!(said(media, Link::Usb).as_deref(), Some("03E2009D02"));
    assert_eq!(said(media, Link::UsbBoot), None);
    assert_eq!(said(media, Link::Bluetooth).as_deref(), Some("E200"));
}

#[test]
fn the_lamps_come_with_a_number_only_by_cable() {
    let caps = Lamps { caps_lock: true, ..Lamps::default() };
    assert_eq!(Lamps::read(Link::Usb, &[1, 2]), Some(caps));
    assert_eq!(Lamps::read(Link::UsbBoot, &[2]), Some(caps));
    assert_eq!(Lamps::read(Link::Bluetooth, &[2]), Some(caps));
    assert_eq!(Lamps::read(Link::Usb, &[2, 2]), None);
    assert_eq!(Lamps::read(Link::Usb, &[1]), None);
}
