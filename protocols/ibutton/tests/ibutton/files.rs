// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault, Header, Writer, parts};
use oxiflipper_ibutton::{
    Cyfral, Dallas, Image, KINDS, Key, KeyReader, LARGEST, Memory, Metakom, Model, Protocol, Rom,
};

use crate::{pattern, rom};

/// From the documentation of upstream.
const DOCUMENTED: &str = "Filetype: Flipper iButton key
Version: 2
Protocol: DS1992
Rom Data: 08 DE AD BE EF FA CE 4E
Sram Data: 4E 65 76 65 72 47 6F 6E 6E 61 47 69 76 65 59 6F 75 55 70 4E 65 76 65 72 47 6F 6E 6E 61 4C 65 74 59 6F 75 44 6F 77 6E 4E 65 76 65 72 47 6F 6E 6E 61 52 75 6E 41 72 6F 75 6E 64 41 6E 64 44 65 73 65 72 74 59 6F 75 4E 65 76 65 72 47 6F 6E 6E 61 4D 61 6B 65 59 6F 75 43 72 79 4E 65 76 65 72 47 6F 6E 6E 61 53 61 79 47 6F 6F 64 62 79 65 4E 65 76 65 72 47 6F 6E 6E 61 54 65 6C 6C 41 4C 69 65
";

fn read(text: &str, memory: &mut Memory) -> Result<Key, Error> {
    let mut header = Header::new(KINDS);
    let mut version = None;
    parts(text.as_bytes(), |part| {
        version = version.or(header.read(&part)?.map(|(_, version)| version));
        Ok::<(), Error>(())
    })?;
    let mut reader = KeyReader::new(version.expect("it has a header"), memory);
    let mut key = None;
    parts(text.as_bytes(), |part| {
        key = key.or(reader.read(&part)?);
        Ok::<(), Error>(())
    })?;
    key.ok_or_else(|| reader.finish().expect("a file without a key has something wrong"))
}

fn save(key: Key, memory: &[u8]) -> String {
    let image = Image::new(key, memory).expect("the memory is large enough");
    let mut writer = Writer::new(image.lines());
    let mut text = String::new();
    let mut piece = [0; 100];
    loop {
        match writer.fill(&mut piece) {
            0 => return text,
            length => text.push_str(str::from_utf8(&piece[..length]).expect("it is ASCII")),
        }
    }
}

#[test]
fn the_documented_file_is_read_and_saved_the_same() {
    let mut memory = [0; LARGEST];
    let key = read(DOCUMENTED, &mut memory).expect("it is a good file");
    assert_eq!(key, Key::Dallas(Dallas::of(Rom([0x08, 0xDE, 0xAD, 0xBE, 0xEF, 0xFA, 0xCE, 0x4E]))));
    assert!(key.is_right());
    assert!(memory.starts_with(b"NeverGonnaGiveYouUp") && memory[..128].ends_with(b"NeverGonnaTellALie"));
    assert_eq!(save(key, &memory), DOCUMENTED);
}

#[test]
fn every_sort_of_key_comes_back_from_its_file() {
    let content = pattern(LARGEST);
    for protocol in Protocol::ALL {
        let bytes = [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0];
        let key = Key::by_hand(protocol, &bytes[..protocol.size()]).expect("it is as long as it has to be");
        let text = save(key, &content);
        let mut memory = [0; LARGEST];
        assert_eq!(read(&text, &mut memory), Ok(key), "{text}");
        let size = protocol.memory().map_or(0, |(_, size)| size);
        assert_eq!(memory[..size], content[..size], "{protocol:?}");
    }
}

/// The names and the fields are those in `ibutton_protocols.c`, `dallas_common.c` and `protocol_group_misc.c`.
#[test]
fn old_files_and_old_names_are_read_and_saved_in_the_new_way() {
    let mut memory = [0; LARGEST];
    let mut converted = |version: u32, rest: &str| {
        let text = format!("Filetype: Flipper iButton key\nVersion: {version}\n{rest}");
        let saved = save(read(&text, &mut memory).expect("it is a good file"), &[]);
        saved.strip_prefix("Filetype: Flipper iButton key\nVersion: 2\n").expect("it is a new one").to_owned()
    };
    assert_eq!(
        converted(1, "Key type: Dallas\nData: 01 02 03 04 05 06 07 08\n"),
        "Protocol: DS1990\nRom Data: 01 02 03 04 05 06 07 08\n"
    );
    assert_eq!(converted(1, "Key type: Cyfral\nData: 12 34 00 00 00 00 00 00\n"), "Protocol: Cyfral\nData: 12 34\n");
    assert_eq!(
        converted(1, "# Which one it is\nKey type: Metakom\n# Of this one\nData: 12 34 56 78 00 00 00 00\n"),
        "Protocol: Metakom\nData: 12 34 56 78\n"
    );
    assert_eq!(
        converted(2, "Protocol: DSGeneric\nRom Data: 01 02 03 04 05 06 07 08\n"),
        "Protocol: (non-specific)\nRom Data: 01 02 03 04 05 06 07 08\n"
    );
}

#[test]
fn a_file_says_where_it_is_wrong() {
    let mut memory = [0; LARGEST];
    let mut fault = |version: u32, rest: &str| {
        read(&format!("Filetype: Flipper iButton key\nVersion: {version}\n{rest}"), &mut memory)
            .map_err(|error| (error.line, error.fault))
    };
    assert_eq!(fault(2, "Protocol: DS2000\nRom Data: 01\n"), Err((3, Fault::Unknown)));
    assert_eq!(fault(2, "Protocol: DS1990\nRom Data: 01 02 03\n"), Err((4, Fault::TooFew)));
    assert_eq!(fault(2, "Protocol: DS1990\nData: 01 02 03 04 05 06 07 08\n"), Err((4, Fault::Missing("Rom Data"))));
    assert_eq!(fault(2, "Protocol: Cyfral\nData: 0X 02\n"), Err((4, Fault::NotHex)));
    let short = "Protocol: DS1971\nRom Data: 14 02 03 04 05 06 07 08\n";
    assert_eq!(fault(2, short), Err((4, Fault::Missing("Eeprom Data"))));
    assert_eq!(fault(2, &format!("{short}Eeprom Data: 01 02\n")), Err((5, Fault::TooFew)));
    assert_eq!(fault(1, "Key type: DS1992\nData: 08 02 03 04 05 06 07 08\n"), Err((3, Fault::OtherVersion(1))));
    assert_eq!(fault(1, "Protocol: DS1990\n"), Err((3, Fault::Missing("Key type"))));
}

/// The documentation gives this as what a generic key is for.
#[test]
fn a_wrong_number_is_kept_as_it_is() {
    let mut memory = [0; LARGEST];
    for key in [
        Key::Dallas(Dallas { model: Model::Generic, rom: Rom([1, 2, 3, 4, 5, 6, 7, 8]) }),
        Key::Dallas(Dallas { model: Model::Ds1990, rom: rom(0x33, [1; 6]) }),
        Key::Cyfral(Cyfral([0xFF, 0])),
        Key::Metakom(Metakom([1, 0, 0, 0])),
    ] {
        assert_eq!(read(&save(key, &[]), &mut memory), Ok(key));
    }
}
