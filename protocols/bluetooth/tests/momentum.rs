// SPDX-License-Identifier: GPL-3.0-only

//! What the device says to the radio, against what Momentum's own code says to it. The recordings are lines of text, and
//! each test writes ours in the same way. What is not the same on purpose stands in the test.

use oxiflipper_bluetooth::serial::{self, LONGEST, Room, session, wants_restart};
use oxiflipper_bluetooth::{
    Address, AddressKind, Beacon, FAST, Pace, Pairing, Pairings, PairingsFault, Power, Profile, RootKeys, SLOW,
    Security, Service, Size, Uuid, battery, information, read_switch, switch,
};
use oxiflipper_files::SavedFault;
use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_parts::identity::Case as Color;

/// The Flipper of the oracle, in tools/oracle/shim/computer.c.
const FLIPPER: Address = Address::of_chip(0x123456);
const REVISION: [&str; 4] = ["e1784e7a", "dev", "6912", "25-12-2026"];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn find<'a>(golden: &'a Golden, name: &str) -> &'a Case {
    golden.cases().iter().find(|case| case.name() == name).unwrap_or_else(|| panic!("{name} was recorded"))
}

/// The same line with ours in place of Momentum's, where the two are not the same on purpose.
fn with_ours(line: &str, differences: &[(&str, &str)]) -> String {
    differences.iter().fold(line.to_owned(), |line, (theirs, ours)| line.replace(theirs, ours))
}

fn uuid(uuid: Uuid) -> String {
    match uuid {
        Uuid::Short(number) => format!("{number:04X}"),
        Uuid::Long(number) => {
            let digits = format!("{number:032x}");
            let parts = [&digits[..8], &digits[8..12], &digits[12..16], &digits[16..20], &digits[20..]];
            parts.join("-")
        }
    }
}

fn authentication(profile: &Profile) -> [String; 2] {
    let (shows, asks) = match profile.pairing {
        Pairing::ShowCode => ("only", 0),
        Pairing::Open | Pairing::CompareCodes => ("and yes or no", 1),
    };
    let (needs_code, fixed) = if profile.pairing == Pairing::Open { (0, "allowed") } else { (1, "forbidden") };
    let keeps = u8::from(profile.keeps_devices);
    [
        format!("pairing with display {shows}"),
        format!(
            "authentication: bonding {keeps}, mitm {needs_code}, secure connections 1, keypress {asks}, key 8 to 16, \
             fixed pin {fixed}, identity 0"
        ),
    ]
}

fn seen(profile: &Profile, pace: Pace) -> String {
    let Uuid::Short(service) = profile.service else { panic!("upstream's are short") };
    let (service, name) = (hex(&service.to_le_bytes()), profile.name.as_str());
    format!("seen every {} to {}, services 02{service}, name {name}", pace.least, pace.most)
}

fn service<P>(service: &Service<P>, value: impl Fn(&P) -> Option<Vec<u8>>, lines: &mut Vec<String>) {
    lines.push(format!("service {}, places {}", uuid(service.uuid), service.places()));
    for (part, characteristic) in service.parts {
        // Read and write each need a code.
        assert_eq!(characteristic.security, Security::Authenticated);
        let can_be_written = characteristic.properties.can_be_written();
        let size = match characteristic.size {
            Size::Always(size) => format!("always {size}"),
            Size::UpTo(size) => format!("up to {size}"),
        };
        let number = uuid(characteristic.uuid);
        lines.push(format!(
            "characteristic {number}, {size}, properties {:02X}, permissions {}, events {}, key 10",
            characteristic.properties.bits(),
            if can_be_written { "09" } else { "01" },
            if can_be_written { "01" } else { "00" },
        ));
        if let Some(value) = value(part) {
            lines.push(format!("value {number}, {}", hex(&value)));
        }
    }
}

#[test]
fn a_phone_finds_what_it_finds_in_momentum() {
    let profile = serial::profile(FLIPPER, "Oracle", Some(Color::White));
    let [pairing, authentication] = authentication(&profile);
    let mut lines = vec![
        format!("public address {}", hex(&profile.address.reversed())),
        format!("name {}", profile.name.as_str()),
        format!("appearance {}", hex(&profile.appearance.to_le_bytes())),
        pairing,
        authentication,
    ];
    let [commit, branch, count, date] = REVISION;
    let about = |part: &information::Part| {
        Some(match part {
            information::Part::Manufacturer => information::MANUFACTURER.into(),
            information::Part::SerialNumber => information::SERIAL_NUMBER.into(),
            information::Part::FirmwareRevision => information::FIRMWARE_REVISION.into(),
            information::Part::SoftwareRevision => {
                information::software_revision(commit, branch, count, date).as_str().into()
            }
            information::Part::ProtocolVersion => b"0.25".into(),
        })
    };
    service(&information::SERVICE, about, &mut lines);
    service(&battery::SERVICE, |_| None, &mut lines);
    let start = |part: &serial::Part| (*part == serial::Part::Session).then(|| session(false).into());
    service(&serial::SERVICE, start, &mut lines);
    lines.extend([seen(&profile, FAST), "not seen".into(), seen(&profile, SLOW)]);

    // Upstream makes the service again with the size of each text. Here the size does not depend on the text.
    let differences = [
        ("2A28, always 28", "2A28, up to 39"),
        ("03f6666d-ae5e-47c8-8e1a-5d873eb5a933, always 4", "03f6666d-ae5e-47c8-8e1a-5d873eb5a933, up to 7"),
        ("00 and three bytes of the memory after it", "00000000"),
    ];
    // The radio decides these, and not who the device is.
    let of_the_radio = ["random address", "identity key", "encryption key", "power", "speeds"];
    let golden = open("bluetooth/profile");
    let momentum =
        find(&golden, "serial").all("asked").filter(|line| !of_the_radio.iter().any(|it| line.starts_with(it)));
    let momentum: Vec<String> = momentum.map(|line| with_ours(line, &differences)).collect();
    assert_eq!(lines, momentum);
}

#[test]
fn the_apps_tell_the_color_of_the_case() {
    let golden = open("bluetooth/profile");
    let cases =
        [("unknown case", None), ("black case", Some(Color::Black)), ("transparent case", Some(Color::Transparent))];
    for (name, color) in cases {
        let profile = serial::profile(FLIPPER, "Oracle", color);
        let momentum: Vec<&str> = find(&golden, name).all("asked").collect();
        assert_eq!(momentum, [seen(&profile, FAST), seen(&profile, SLOW)], "{name}");
    }
}

#[test]
fn pairing_asks_what_momentum_asks() {
    let golden = open("bluetooth/pairing");
    let ways =
        [("open", Pairing::Open), ("shows a code", Pairing::ShowCode), ("compares codes", Pairing::CompareCodes)];
    for (way, pairing) in ways {
        for (keeps, keeps_devices) in [("keeps", true), ("forgets", false)] {
            let profile = Profile { pairing, keeps_devices, ..serial::profile(FLIPPER, "Oracle", None) };
            let name = format!("{way}, {keeps}");
            let momentum: Vec<&str> = find(&golden, &name).all("asked").collect();
            assert_eq!(momentum, authentication(&profile), "{name}");
        }
    }
}

/// The apps take the text apart at the spaces: which commit, which branch, and when it was built.
#[test]
fn a_long_branch_leaves_the_date() {
    let golden = open("bluetooth/profile");
    let [commit, _, count, date] = REVISION;
    let branch = "a-branch-with-a-long-name";
    let ours = information::software_revision(commit, branch, count, date);
    let ours: Vec<&str> = ours.as_str().split(' ').collect();
    assert_eq!(ours, ["e1784e7a", "a-branch-with-", "6912", "25-12-2026"]);

    let momentum = find(&golden, "long branch").get("asked").to_owned();
    assert_eq!(momentum, format!("value 2A28, {}", hex(format!("{commit} {branch} {count}").as_bytes())));
}

#[test]
fn a_session_goes_as_with_momentum() {
    const ROOM: &str = "value 19ed82ae-ed21-4c9d-4145-228e63fe0000,";
    const SESSION: &str = "value 19ed82ae-ed21-4c9d-4145-228e64fe0000,";
    const ANSWER: &str = "value 19ed82ae-ed21-4c9d-4145-228e61fe0000,";
    for case in open("bluetooth/serial").cases() {
        let mut events = case.get("events").split(' ');
        let mut room = Room::new(events.next().expect("the size is first").parse().expect("it is a number"));
        let mut lines = vec![format!("{ROOM} {}", hex(&room.value()))];
        let mut overruns = 0;
        for event in events {
            match event.split_once(':').unwrap_or((event, "")) {
                ("phone", bytes) => {
                    overruns += u8::from(room.receive(bytes.parse().expect("it is a number")).is_err());
                    lines.push(format!("received {bytes}"));
                }
                ("read", _) => lines.extend(room.emptied().map(|value| format!("{ROOM} {}", hex(&value)))),
                ("open" | "close", _) => lines.push(format!("{SESSION} {}", hex(&session(event == "open")))),
                ("session", "00" | "00000000") => {
                    assert!(wants_restart(&[0]) && wants_restart(&[0; 4]));
                    lines.push("start over".to_owned());
                }
                ("session", _) => assert!(!wants_restart(&[1]) && !wants_restart(&[1, 0, 0, 0])),
                ("send", bytes) => {
                    if bytes.parse::<u16>().expect("it is a number") > LONGEST {
                        lines.push("too long".to_owned());
                    }
                }
                _ => panic!("{event}"),
            }
        }
        let differences = [(" and three bytes of the memory after it", "000000")];
        let momentum: Vec<String> = case
            .all("asked")
            .filter(|line| !line.starts_with(ANSWER))
            .map(|line| with_ours(line, &differences))
            .collect();
        assert_eq!(lines, momentum, "{}", case.name());
        // There, it is only in the log.
        assert_eq!(overruns, if case.name() == "too much" { 2 } else { 0 }, "{}", case.name());
    }
}

#[test]
fn the_battery_says_what_momentum_says_and_when_it_is_almost_empty() {
    for case in open("bluetooth/battery").cases() {
        let is_charging = case.name().ends_with(" 1");
        let lines: Vec<&str> = case.all("asked").collect();
        let (percent, _) = case.name().split_once(' ').expect("two numbers");
        let percent: u8 = percent.parse().expect("it is a number");
        assert_eq!(lines[0], format!("value 2A19, {percent:02X}"));
        let state =
            u8::from_str_radix(lines[1].strip_prefix("value 2A1A, ").expect("it is the state"), 16).expect("hex");
        // The two bits at the top are the level. Momentum says 1, that it cannot tell.
        assert_eq!(state >> 6, 1);
        assert_eq!(battery::state(is_charging, false), state & 0x3F | 2 << 6, "{}", case.name());
        assert_eq!(battery::state(is_charging, true), state & 0x3F | 3 << 6, "{}", case.name());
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
        let data: Vec<u8> = says
            .as_bytes()
            .chunks(2)
            .map(|pair| u8::from_str_radix(str::from_utf8(pair).expect("digits"), 16).expect("hex"))
            .collect();
        let address = Address([0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
        let ours =
            Beacon::new(address, AddressKind::Public, Pace::between(least, most), power, &data).expect("it fits");
        let line = format!(
            "beacon every {} to {}, channels 7, address {} of type 0, power {:02X}",
            ours.pace.least,
            ours.pace.most,
            hex(&ours.address.reversed()),
            ours.power.step()
        );
        assert_eq!(case.all("asked").nth(1), Some(line.as_str()));
        assert_eq!(hex(ours.data()), says);
    }
}

#[test]
fn the_devices_that_one_firmware_knows_the_other_knows() {
    for case in open("bluetooth/keys").cases() {
        let name = case.name();
        if case.find("read").is_none() {
            let keys: Vec<u8> = (1..=32).collect();
            let (encryption, identity) = (keys[..16].try_into().expect("16"), keys[16..].try_into().expect("16"));
            let devices = case.hex("devices");
            let ours = Pairings { keys: RootKeys { encryption, identity }, devices: &devices };
            assert_eq!([&ours.start()[..], ours.devices].concat(), case.hex("file"), "{name}");
            continue;
        }
        let file = case.hex("read");
        let read = Pairings::read(&file);
        if case.get("loaded") == "false" {
            let fault = match name {
                "damaged" => PairingsFault::File(SavedFault::Damaged),
                "half of the keys" | "too much" => PairingsFault::Size,
                "newer" => PairingsFault::Newer(2),
                "another kind" => PairingsFault::File(SavedFault::OtherKind),
                _ => PairingsFault::File(SavedFault::TooShort),
            };
            assert_eq!(read, Err(fault), "{name}");
            continue;
        }
        let ours = read.unwrap_or_else(|fault| panic!("{name}: {fault:?}"));
        assert_eq!(ours.keys.encryption.to_vec(), case.hex("encryption"), "{name}");
        assert_eq!(ours.keys.identity.to_vec(), case.hex("identity"), "{name}");
        assert_eq!(ours.devices, case.hex("devices"), "{name}");
        // Nothing has ever put a date in the header, so ours writes zeros there.
        let mut momentum = case.hex("file");
        momentum[3..8].fill(0);
        assert_eq!([&ours.start()[..], ours.devices].concat(), momentum, "{name}");
    }
}

#[test]
fn bluetooth_is_on_in_both_firmwares() {
    assert_eq!(hex(&switch(true)), find(&open("bluetooth/switch"), "made on").get("file"));
    assert_eq!(hex(&switch(false)), find(&open("bluetooth/switch"), "made off").get("file"));
    for case in open("bluetooth/switch").cases().iter().filter(|case| case.find("read").is_some()) {
        let is_on = read_switch(&case.hex("read"));
        // A file that is not read is off there.
        assert_eq!(is_on.unwrap_or(false).to_string(), case.get("on"), "{}", case.name());
        assert_eq!(is_on.is_some(), matches!(case.name(), "on" | "off"), "{}", case.name());
    }
}
