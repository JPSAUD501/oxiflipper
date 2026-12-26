// SPDX-License-Identifier: GPL-3.0-only

//! The file of settings here and in Momentum's own code: what is read of it, and what is written then.

use oxiflipper_badusb::{Settings, SettingsReading};
use oxiflipper_files::{Error, Fault, Writer};
use oxiflipper_golden::open;
use oxiflipper_hid::{Address, Name, Pairing};

type Said = Vec<(String, Fault)>;

fn read(file: &[u8], piece: usize) -> (Result<Settings, Error>, Said) {
    let mut said = Vec::new();
    let mut say = |key: &str, fault| said.push((key.to_owned(), fault));
    let mut reading = SettingsReading::default();
    file.chunks(piece).for_each(|piece| reading.read(piece, &mut say));
    let settings = reading.finish(&mut say);
    (settings, said)
}

fn written(settings: &Settings) -> String {
    let mut file = [0; 1024];
    let length = settings.with_lines(|lines| Writer::new(lines.iter().copied()).fill(&mut file));
    String::from_utf8_lossy(&file[..length]).into_owned()
}

#[test]
fn the_file_is_read_and_written_as_momentum_does() {
    let golden = open("old-settings/badusb");
    let file = |name: &str| golden.cases().iter().find(|case| case.name() == name).map(|case| case.quoted("file"));
    let changed = Settings {
        layout: Name::new("/ext/badusb/assets/layouts/pt-BR.kl"),
        is_bluetooth: true,
        remembers: false,
        pairing: Pairing::ShowCode,
        name: Name::new("Teclado da sala"),
        address: Some(Address([0xC6, 5, 4, 3, 2, 1])),
        maker: Name::new("Acme"),
        product: Name::new("Keyboard 104"),
        numbers: [1133, 50475],
    };
    assert_eq!(read(&file("all is changed").expect("it was recorded"), 512), (Ok(changed), Vec::new()));

    for case in golden.cases() {
        let content = case.find("file").map(|_| case.quoted("file")).unwrap_or_default();
        let (settings, said) = read(&content, 512);
        assert_eq!(read(&content, 1), (settings, said.clone()), "{}, byte by byte", case.name());
        let saved = String::from_utf8(case.quoted("saved")).expect("it is a text");
        let ours = written(&settings.unwrap_or_default());
        if case.name() == "another order" {
            // Momentum looks for an option from where the last one was, and misses each one that is before it.
            assert_eq!((settings, said), (Ok(changed), Vec::new()));
            assert_ne!(ours, saved, "it is not different any more");
            continue;
        }
        assert_eq!(ours, saved, "{}", case.name());

        let named: &[(&str, Fault)] = match case.name() {
            "too high" => &[("interface", Fault::OutOfRange), ("ble_pairing", Fault::OutOfRange)],
            "no value of its kind" => &[("ble_mac", Fault::NotHex), ("usb_vid", Fault::NotNumber)],
            "an address with more bytes" => &[("ble_mac", Fault::TooMany)],
            "names that are too long" => &[("ble_name", Fault::TooLong), ("usb_manuf", Fault::TooLong)],
            "the same option twice" => &[("ble_name", Fault::TooMany)],
            "an option that is not there" => &[("color", Fault::Unknown)],
            _ => &[],
        };
        let named: Said = named.iter().map(|(key, fault)| ((*key).to_owned(), *fault)).collect();
        assert_eq!(said, named, "{}", case.name());
        let refused = match case.name() {
            "no file" => Some(Fault::Missing("Filetype")),
            "another kind" => Some(Fault::OtherKind),
            "a newer version" => Some(Fault::OtherVersion(2)),
            _ => None,
        };
        assert_eq!(settings.err().map(|error| error.fault), refused, "{}", case.name());
    }
}
