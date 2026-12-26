// SPDX-License-Identifier: GPL-3.0-only

//! The files that upstream reads and writes, against what it answered when it read them.

use oxiflipper_bluetooth::{Address, AddressKind, Name};
use oxiflipper_files::Writer;
use oxiflipper_findmy::{
    Battery, Contents, KeyFault, KeyFileFault, Network, Pair, PrivateKey, PublicKey, Signal, SignalFault, State, Tag,
    TagFault,
};
use oxiflipper_golden::{Case, open};

/// Made by upstream's generate_keys.py, for nobody.
const KEY_FILE: &str = include_str!("keys/test_ef1dc2bdb12c.keys");

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn written(state: &State) -> String {
    let mut text = [0; 512];
    let length = state.lines(|lines| Writer::new(lines).fill(&mut text));
    str::from_utf8(&text[..length]).expect("it is text").to_owned()
}

fn number(case: &Case, key: &str) -> u32 {
    case.get(key).parse().expect("it is a number")
}

fn network(case: &Case, key: &str) -> Network {
    Network::ALL[number(case, key) as usize]
}

#[test]
fn what_one_firmware_keeps_the_other_goes_on_with() {
    for case in open("findmy/state").cases() {
        let name = case.name();
        let read = State::read(&case.quoted("read"));
        // Nobody asked for it to be on, so there is none of a file that upstream does not read.
        if case.get("on") == "false" {
            // One line of these is wrong. Upstream starts over with everything, and here only the tag is gone.
            let has_no_tag = matches!(name, "without an address" | "a digit too few");
            assert_eq!(read.is_ok(), has_no_tag, "{name}");
            let ours = read.unwrap_or_default();
            assert_eq!((ours.tag, ours.beacon(Battery::Full)), (None, None), "{name}");
            if !has_no_tag {
                assert_eq!(written(&ours).as_bytes(), case.quoted("file"), "{name}");
            }
            continue;
        }

        let ours = read.unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let tag = ours.tag.unwrap_or_else(|| panic!("{name} has a tag"));
        assert_eq!(u32::from(ours.every.get()), number(case, "every"), "{name}");
        assert_eq!(u32::from(ours.strength.get()), number(case, "power"), "{name}");
        assert_eq!(ours.shows_address.to_string(), case.get("shows_address"), "{name}");
        assert_eq!(tag.network(), network(case, "network"), "{name}");
        assert_eq!(hex(&tag.address().reversed()), case.get("address"), "{name}");
        assert_eq!(hex(tag.data()), case.get("data"), "{name}");
        let percent = u8::try_from(number(case, "percent")).expect("it is up to 100");
        // Upstream also keeps how full the battery was, and never looks at that again.
        if percent == 100 {
            assert_eq!(written(&ours).as_bytes(), case.quoted("file"), "{name}");
        }

        let beacon = ours.beacon(Battery::of_percent(percent)).unwrap_or_else(|| panic!("{name} is on"));
        let ours = [
            format!("beacon says {}", hex(beacon.data())),
            format!(
                "beacon every {} to {}, channels 7, address {} of type 0, power {:02X}",
                beacon.pace.least,
                beacon.pace.most,
                hex(&beacon.address.reversed()),
                beacon.power.step()
            ),
        ];
        assert_eq!(ours.to_vec(), case.all("asked").collect::<Vec<_>>(), "{name}");
        // Upstream says "of type 0", which is public, of every one of them.
        let kind = if tag.network() == Network::Apple { AddressKind::RandomStatic } else { AddressKind::Public };
        assert_eq!(beacon.kind, kind, "{name}");
    }
}

#[test]
fn a_file_with_a_number_that_nobody_can_choose_keeps_its_tag() {
    let golden = open("findmy/state");
    let text = golden.cases()[0].quoted("read");
    let text = String::from_utf8(text).expect("it is text");
    let text = text.replace("broadcast_interval: 3", "broadcast_interval: 0").replace("power: 4", "power: 900");
    let state = State::read(text.as_bytes()).expect("it is of this kind");
    assert_eq!((state.every.get(), state.strength.get()), (5, 6));
    assert!(state.is_on && state.tag.is_some());
}

/// Upstream has no such line, and leaves out what it does not know.
#[test]
fn the_file_with_several_keys_is_not_forgotten() {
    let state = State { tag: Some(Tag::of_key(&key_of_the_script().1)), ..State::default() };
    let path = "/ext/apps_data/findmy/bag_ef1dc2bdb12c.keys";
    let with_keys = State { keys: Some(Name::new(path)), ..state };
    let text = written(&with_keys);
    assert_eq!(text, format!("{}Keys file: {path}\n", written(&state)));
    assert_eq!(State::read(text.as_bytes()).expect("it is of this kind").keys, with_keys.keys);
}

#[test]
fn a_tag_that_another_program_wrote_down_comes_in() {
    for case in open("findmy/import").cases() {
        let (from, name) = case.name().split_once(": ").expect("where it is from");
        let text = case.quoted("text");
        let tag = match from {
            "nrf" => import_signal(case, name, &text),
            _ => match PublicKey::in_file(&text) {
                Ok(key) => Some(Tag::of_key(&key)),
                Err(fault) => {
                    assert_eq!((name, fault), ("no key", KeyFileFault::NoKey));
                    None
                }
            },
        };
        let Some(tag) = tag else {
            assert!(case.find("error").is_some(), "{name}");
            continue;
        };
        assert_eq!(tag.network(), network(case, "network"), "{name}");
        assert_eq!(hex(&tag.address().reversed()), case.get("address"), "{name}");
        assert_eq!(hex(tag.data()), case.get("data"), "{name}");
    }
}

fn import_signal(case: &Case, name: &str, text: &[u8]) -> Option<Tag> {
    let signal = match Signal::in_file(case.get("name"), text) {
        Ok(signal) => signal,
        Err(fault) => {
            let expected = match name {
                "another text" => SignalFault::NoSignal,
                "a digit is missing" | "not a digit" => SignalFault::NotHex,
                _ => SignalFault::Name,
            };
            assert_eq!(fault, expected, "{name}");
            return None;
        }
    };
    let chosen = network(case, "chosen");
    if name == "another network" {
        // Upstream has the person choose first. The signal itself says whose it is.
        assert_eq!(signal.network(), Some(Network::Tile));
        assert_eq!(signal.tag(chosen), Err(TagFault::Length { expected: 31, found: 21 }));
        return None;
    }
    assert_eq!(signal.network(), Some(chosen), "{name}");
    Some(signal.tag(chosen).unwrap_or_else(|fault| panic!("{name}: {fault:?}")))
}

/// Two digits that are gone leave the parts of the data wrong, and a tag with them would never be found.
#[test]
fn a_tag_whose_parts_do_not_fit_is_refused() {
    let address = Address([0xC1, 0x5E, 0x09, 0x77, 0xAB, 0x20]);
    let mut data = [0; 21];
    data[..8].copy_from_slice(&[2, 1, 6, 3, 3, 0xED, 0xFE, 0x0E]);
    assert_eq!(Tag::new(Network::Tile, address, &data), Err(TagFault::Parts));
    data[7] = 0x0D;
    assert!(Tag::new(Network::Tile, address, &data).is_ok());
}

fn key_of_the_script() -> (PrivateKey, PublicKey) {
    let digits = KEY_FILE.lines().find_map(|line| line.strip_prefix("Private key (Hex): ")).expect("it is there");
    let mut private = [0; 28];
    for (byte, at) in private.iter_mut().zip((0..).step_by(2)) {
        *byte = u8::from_str_radix(&digits[at..at + 2], 16).expect("it is hex");
    }
    let private = PrivateKey::new(private).expect("it is a key");
    (private, PublicKey::in_file(KEY_FILE.as_bytes()).expect("it has a key"))
}

#[test]
fn a_new_key_goes_in_the_file_that_the_script_makes() {
    let (private, public) = key_of_the_script();
    let pair = Pair::new(private, public).expect("its name has no slash");
    let mut whole = String::new();
    pair.write(Contents::Whole, &mut whole).expect("there is room");
    assert_eq!(whole, KEY_FILE);
    assert_eq!(pair.file_name("test").as_str(), "test_ef1dc2bdb12c.keys");
    assert_eq!(pair.file_name("").as_str(), "ef1dc2bdb12c.keys");

    let mut public = String::new();
    pair.write(Contents::Public, &mut public).expect("there is room");
    let without: Vec<&str> = KEY_FILE.lines().filter(|line| !line.starts_with("Private")).collect();
    assert_eq!(public.lines().collect::<Vec<_>>(), without);
}

/// The programs on the computer name a file after the first seven letters of the hash, and refuse one with a slash.
#[test]
fn a_key_whose_name_would_have_a_slash_is_none() {
    let (private, _) = key_of_the_script();
    let mut refused = 0;
    for number in 0..200 {
        let public = PublicKey([number; 28]);
        let mut text = String::new();
        let has_slash = match Pair::new(private.clone(), public) {
            Some(pair) => {
                pair.write(Contents::Public, &mut text).expect("there is room");
                let hash = text.lines().find_map(|line| line.strip_prefix("Hashed adv key: ")).expect("it is there");
                hash[..7].contains('/')
            }
            None => {
                refused += 1;
                false
            }
        };
        assert!(!has_slash, "{text}");
    }
    // About one in ten.
    assert!((5..50).contains(&refused), "{refused}");
}

#[test]
fn text_that_is_no_key_says_why() {
    assert_eq!(PublicKey::read("AAAA"), Err(KeyFault::Length(3)));
    assert_eq!(PublicKey::read("+/v7Pz8AESIzRFVmd4iZqrvM3e7_ECAwQFBgcA=="), Err(KeyFault::NotBase64));
    let short = KeyFileFault::Key { line: 2, fault: KeyFault::Length(3) };
    assert_eq!(PublicKey::in_file(b"Private key: AAAA\nPublic key: AAAA\n"), Err(short));
}
