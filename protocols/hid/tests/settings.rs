// SPDX-License-Identifier: GPL-3.0-only

//! The file with the name of the remote here and in Momentum's own code: what is read of it, and what is written then.

use oxiflipper_files::{Error, Fault, Writer};
use oxiflipper_golden::open;
use oxiflipper_hid::{Name, RemoteSettings, RemoteSettingsReading};

type Said = Vec<(String, Fault)>;

fn read(file: &[u8], piece: usize) -> (Result<RemoteSettings, Error>, Said) {
    let mut said = Vec::new();
    let mut say = |key: &str, fault| said.push((key.to_owned(), fault));
    let mut reading = RemoteSettingsReading::default();
    file.chunks(piece).for_each(|piece| reading.read(piece, &mut say));
    let settings = reading.finish(&mut say);
    (settings, said)
}

#[test]
fn the_name_of_the_remote_goes_from_one_firmware_to_the_other() {
    for case in open("old-settings/remote").cases() {
        let content = case.find("file").map(|_| case.quoted("file")).unwrap_or_default();
        let (settings, said) = read(&content, 512);
        assert_eq!(read(&content, 1), (settings, said.clone()), "{}, byte by byte", case.name());

        let refused = match case.name() {
            "no file" => Some(Fault::Missing("Filetype")),
            "another kind" => Some(Fault::OtherKind),
            "a newer version" => Some(Fault::OtherVersion(2)),
            _ => None,
        };
        assert_eq!(settings.err().map(|error| error.fault), refused, "{}", case.name());
        let is_cut = ["too long", "cut in the middle of a letter"].contains(&case.name());
        let named = if is_cut { vec![("name".to_owned(), Fault::TooLong)] } else { Vec::new() };
        assert_eq!(said, named, "{}", case.name());

        let settings = settings.unwrap_or(RemoteSettings { name: Name::EMPTY });
        let mut file = [0; 128];
        let length = Writer::new(settings.lines()).fill(&mut file);
        let mut saved = case.quoted("saved");
        if case.name() == "cut in the middle of a letter" {
            // Momentum keeps the first of the two bytes of the letter, which is then no text.
            assert_eq!(saved.len(), length + 1);
            saved.remove(length - 1);
        }
        assert_eq!(file[..length].escape_ascii().to_string(), saved.escape_ascii().to_string(), "{}", case.name());
    }
}
