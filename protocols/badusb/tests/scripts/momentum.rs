// SPDX-License-Identifier: GPL-3.0-only

//! The same scripts here and in Momentum's own code, report by report and with the time between them.

use crate::player::{Event, Setup, play};
use oxiflipper_badusb::{BuiltIn, Check, End, Identity, Layout, Place, Settings};
use oxiflipper_files::Writer;
use oxiflipper_golden::{Case, open};
use oxiflipper_hid::{Address, BluetoothIdentity, Link, Name, Pairing, UsbIdentity};

fn layout(name: &str) -> Layout {
    let golden = open("badusb/layouts");
    let case = golden.cases().iter().find(|case| case.name() == name).expect("the layout was recorded");
    Layout::read(&case.hex("file")).expect("it is a layout")
}

/// What Momentum typed. Its Num Lock is key 0x83, *Locking Num Lock*, which its descriptor does not have and which
/// does nothing on a computer. It presses it each time, because it never hears of the lamps.
fn typed_by_momentum(case: &Case) -> String {
    case.get("typed").replace("01000083 01 ", "")
}

/// How it ended, in the words of the golden file. Momentum's text of an error is not ours to repeat.
fn ending(end: Option<End>) -> String {
    match end {
        Some(End::Done) => "done".to_owned(),
        Some(End::Stopped) => "idle".to_owned(),
        Some(End::Disconnected) => "not connected".to_owned(),
        Some(End::Unreadable) => "file error".to_owned(),
        Some(End::Fault(Place { line, .. }, _)) => format!("script error in line {line}"),
        None => "wait for button".to_owned(),
    }
}

fn compare(case: &Case) {
    let link = match case.get("link") {
        "usb" => Link::Usb,
        "bluetooth" => Link::Bluetooth,
        other => panic!("{other} is not a link"),
    };
    let layout = case.find("layout").map_or(Layout::US, layout);
    let events: Vec<(u64, Event)> = case
        .all("event")
        .map(|event| {
            let (at, event) = event.split_once(' ').expect("a time and an event");
            let event = match event {
                "ok" => Event::Ok,
                "pause" => Event::Pause,
                "disconnect" => Event::Disconnect,
                other => panic!("{other} is not an event"),
            };
            (at.parse().expect("a number"), event)
        })
        .collect();
    let mut state = case.get("state").to_owned();
    if let Some((line, _)) = case.find("error").and_then(|error| error.split_once(' ')) {
        state += &format!(" in line {line}");
    }
    let momentum = (typed_by_momentum(case), state);

    let seen = play(&case.quoted("script"), &Setup { link, layout: &layout, events: &events, ..Setup::default() });
    let ours = (seen.typed, ending(seen.end));
    match DIFFERENT.iter().find(|(name, ..)| *name == case.name()) {
        Some((name, typed, end)) => {
            assert_eq!(ours, ((*typed).to_owned(), (*end).to_owned()), "{name}");
            assert_ne!(ours, momentum, "{name} is not different any more");
        }
        None => {
            assert_eq!(ours, momentum, "{}", case.name());
            // Momentum does not count the lines that are empty.
            if !case.get("script").contains("\\n\\n") {
                assert_eq!(Some(seen.line.to_string().as_str()), case.get("line").split(' ').next(), "{}", case.name());
            }
        }
    }
}

#[test]
fn every_demo_types_the_same() {
    let golden = open("badusb/demos");
    assert_eq!(golden.cases().len(), 10);
    golden.cases().iter().for_each(compare);
}

#[test]
fn every_command_types_the_same_or_differs_on_purpose() {
    let golden = open("badusb/commands");
    golden.cases().iter().for_each(compare);
    for (name, ..) in DIFFERENT {
        assert!(golden.cases().iter().any(|case| case.name() == *name), "there is no case {name}");
    }
}

#[test]
fn every_letter_of_every_layout_has_the_same_keys() {
    let golden = open("badusb/layouts");
    assert_eq!(golden.cases().len(), 30);
    for case in golden.cases() {
        let layout = Layout::read(&case.hex("file")).expect("it is a layout");
        assert_eq!(BuiltIn::find(case.name()).map(BuiltIn::layout), Some(layout), "{}", case.name());
        let script = [b"STRING ".to_vec(), case.quoted("text")].concat();
        let seen = play(&script, &Setup { layout: &layout, ..Setup::default() });
        assert_eq!((seen.typed.as_str(), seen.end), (case.get("typed"), Some(End::Done)), "{}", case.name());
        if case.name() == "en-US" {
            assert_eq!(layout, Layout::US);
        }
    }
}

/// As Momentum writes it, by its source.
const SETTINGS: &str = "Filetype: Flipper BadUSB Settings File
Version: 1
layout: /ext/badusb/assets/layouts/pt-BR.kl
interface: 1
ble_bonding: false
ble_pairing: 1
ble_name: Teclado da sala
ble_mac: 01 02 03 04 05 C6
usb_manuf: Acme
usb_product:\x20
usb_vid: 1133
usb_pid: 0
";

#[test]
fn the_settings_of_momentum_are_read_and_written_as_they_were() {
    let settings = Settings::read(SETTINGS.as_bytes()).expect("it is a good file");
    let wanted = Settings {
        layout: Name::new("/ext/badusb/assets/layouts/pt-BR.kl"),
        is_bluetooth: true,
        remembers: false,
        pairing: Pairing::ShowCode,
        name: Name::new("Teclado da sala"),
        address: Some(Address([0xC6, 5, 4, 3, 2, 1])),
        maker: Name::new("Acme"),
        product: Name::EMPTY,
        numbers: [1133, 0],
    };
    assert_eq!(settings, wanted);

    let mut file = [0; 1024];
    let length = settings.with_lines(|lines| Writer::new(lines.iter().copied()).fill(&mut file));
    assert_eq!(String::from_utf8_lossy(&file[..length]), SETTINGS);
    let broken = SETTINGS.replace("ble_mac: 01", "ble_mac: x");
    assert_eq!(Settings::read(broken.as_bytes()), Ok(Settings { address: None, ..wanted }));
}

#[test]
fn the_device_says_it_is_the_same() {
    let checked = |script: &[u8]| {
        let mut check = Check::new(&Layout::US);
        check.read(script, |_| {});
        check.finish(|_| {}).identity
    };
    for case in open("badusb/identity").cases() {
        let ours = checked(&case.quoted("script"));
        let text = |key| String::from_utf8_lossy(&case.quoted(key)).into_owned();
        let momentum = match case.get("link") {
            "usb" => {
                let number = |key| u16::from_str_radix(case.get(key), 16).expect("a number");
                let numbers = (number("vendor"), number("product"));
                (format!("{numbers:X?}"), text("manufacturer"), text("product_name"))
            }
            _ => (case.get("address").to_owned(), String::new(), text("name")),
        };
        let ours = match ours {
            Some(Identity::Bluetooth { address, name }) => {
                // The Flipper of the oracle, in tools/oracle/shim/computer.c.
                let flipper = Address([0x80, 0xE1, 0x26, 0x12, 0x34, 0x56]);
                let BluetoothIdentity { mut address, name } = BluetoothIdentity::of(flipper, "Oracle", address, name);
                address.0.reverse();
                let address: String = address.0.iter().map(|byte| format!("{byte:02X}")).collect();
                (address, String::new(), name.as_str().to_owned())
            }
            usb => {
                let usb = if let Some(Identity::Usb(usb)) = usb { usb } else { UsbIdentity::default() };
                let numbers = (usb.vendor, usb.product);
                (format!("{numbers:X?}"), usb.manufacturer.as_str().to_owned(), usb.name.as_str().to_owned())
            }
        };
        match OTHER_IDENTITIES.iter().find(|(name, ..)| *name == case.name()) {
            Some((name, numbers, manufacturer, product)) => {
                let wanted = ((*numbers).to_owned(), (*manufacturer).to_owned(), (*product).to_owned());
                assert_eq!(ours, wanted, "{name}");
                assert_ne!(ours, momentum, "{name} is not different any more");
            }
            None => assert_eq!(ours, momentum, "{}", case.name()),
        }
    }
}

/// Where we say something else on purpose: the numbers or the address, the manufacturer, and the name.
const OTHER_IDENTITIES: &[(&str, &str, &str, &str)] = &[
    // Momentum looks for the names after the first space of the line, and takes for them what it finds there.
    ("cable, only numbers", "(1234, ABCD)", "", ""),
    ("cable, a space between the numbers", "(1234, ABCD)", "Maker", "Product"),
    ("cable, two spaces before the numbers", "(1234, ABCD)", "Maker", "Product"),
    ("cable, two spaces before the names", "(1234, ABCD)", "Maker", "Product"),
    ("cable, a tab before the names", "(1234, ABCD)", "Maker", "Product"),
    // It takes the first number, and stays with the link that it had. Here half an identity is none.
    ("cable, no colon", "(46D, C529)", "", ""),
    // Spaces at the end of a line are not meant.
    ("cable, spaces at the end", "(1234, ABCD)", "Maker", "Product"),
    // Each byte is a letter there, which is right for this file, and wrong for one in UTF-8. Here a name is UTF-8.
    ("cable, names that are not UTF-8", "(1234, ABCD)", "Maker", "C"),
    // It loses the product when there is no manufacturer, or when that one is too long.
    ("cable, no maker", "(1234, ABCD)", "", "Product"),
    ("cable, a maker of 32", "(1234, ABCD)", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "B"),
    // It cuts the first digit off. A number of five digits is not understood here, and the device stays as it is.
    ("cable, numbers with five digits", "(46D, C529)", "", ""),
    // It only looks at the very start of the file. Here the identity can come after comments and empty lines.
    ("cable, spaces before it", "(1234, ABCD)", "Maker", "Product"),
    ("cable, after a mark at the start of the file", "(1234, ABCD)", "Maker", "Product"),
    ("cable, on the second line", "(1234, ABCD)", "A", "B"),
    ("cable, after a blank line", "(1234, ABCD)", "A", "B"),
    // The end of a line of Windows gets into the name.
    ("bluetooth, windows line ends", "FFEEDDCCBBAA", "", "Smart Fridge"),
    // It ignores the address when there is no name, and when there is a space too many before it.
    ("bluetooth, no name", "FFEEDDCCBBAA", "", "BadKB Oracle"),
    ("bluetooth, two spaces before the address", "FFEEDDCCBBAA", "", "Smart Fridge"),
];

/// Where we do something else on purpose: what is typed, and how it ends.
const DIFFERENT: &[(&str, &str, &str)] = &[
    // There is nothing to do. `Summary::lines` lets a screen say so.
    ("an empty file", "", "done"),
    // Without a heap, only the first 128 bytes of a command are kept.
    ("a value after 128 bytes", "", "script error in line 1"),
    // A command without its value reads its own name from the second letter on.
    ("text without text", "", "done"),
    ("text with enter and without text", "01000028 01", "done"),
    ("text by numbers without text", "", "done"),
    ("hold nothing", "", "script error in line 1"),
    ("release without a value", "01000004 01", "script error in line 2"),
    ("system request without a value", "", "script error in line 1"),
    ("globe without a value", "", "script error in line 1"),
    // A word that nobody knows is typed as its first letter. The error that Momentum writes for it is thrown away.
    ("a word that nobody knows", "", "script error in line 1"),
    ("a key in small letters", "", "script error in line 1"),
    ("a chain with a word that nobody knows", "", "script error in line 1"),
    ("a letter that the layout does not have", "", "script error in line 1"),
    ("hold a word that nobody knows", "", "script error in line 1"),
    ("release a word that nobody knows", "01000004 01", "script error in line 2"),
    ("globe with a word that nobody knows", "", "script error in line 1"),
    // Letters that cannot be typed are left out, also when there are no others.
    ("text by numbers with only a letter that it does not have", "", "done"),
    // It finds out halfway that this is not a number.
    ("number of a character with letters", "", "script error in line 1"),
    ("number of a character without a value", "", "script error in line 1"),
    // Editors on Windows put three bytes before the first line, and it is lost with them.
    ("a mark at the start of the file", "01000004 01", "done"),
    // A space too many is taken for the key.
    ("a chain with two spaces", "01010006 01", "done"),
    ("mouse with two spaces", "02000A14", "done"),
    // Only a line of its own can be a click there, and a globe goes with one key alone.
    ("a chain with a click", "0101 0201 02 01", "done"),
    ("globe with a modifier", "039D02 01020009 01 03", "done"),
    // Zero is a number.
    ("delay of zero", "01000004 01 01000005 01", "done"),
    ("repeat zero times", "01000028 01 0100002B 01", "done"),
    ("string delay of zero over the one for all", "01000004 01 01000005 01 +50 01000006 01 +50 01000007 01", "done"),
    // It waits for each byte of a letter that it does not type.
    ("string delay and letters that no layout has", "+50 01000004 01 +50 01000005 01", "done"),
    // Nobody means to repeat a comment.
    ("repeat after a comment", "01000028 01 01000028 01 01000028 01 0100002B 01", "done"),
    // To let go of what is not held does no harm. Momentum stops when nothing is held at all.
    ("release with nothing held", "", "done"),
    // What is held stays held until it is let go of, whatever is pressed in between.
    ("hold a modifier while typing", "0102 01020004 0102 01020005 0102 01020006 0102 01", "done"),
    ("hold a modifier and tap it", "0101 01010006 0101 0101002B 0101 01", "done"),
    ("system request while a key is held", "0101 01050046 0105004605 0101 01010028 0101 01", "done"),
    ("paused with a key held", "0102 +200 01 +700 0102 +300 01020028 0102 01", "done"),
    ("paused and stopped", "0102 +200 01", "idle"),
    // By cable it never lets go of a button of the mouse by itself.
    ("hold until the end", "0102 01020004 0202 +100 01 02", "done"),
    // It holds only the first of a chain, and lets go of only that.
    ("hold a chain", "0103 01030028 0103 01", "done"),
    // It presses a second key with the same number, which no computer sees.
    ("hold a letter and tap it", "01000004 01 01000004 0100000405 01000004 01", "done"),
    // It counts what is held together, up to six. Only keys take one of the six places, and a key that finds none is
    // lost there without a word.
    ("hold six with modifiers", "0101 0103 0107 010F 010F0004 010F000405 010F00040506 01", "done"),
    (
        "hold six and tap",
        "01000004 0100000405 010000040506 01000004050607 0100000405060708 010000040506070809 01",
        "script error in line 7",
    ),
    // A report says up to 127, and Momentum sends what is left of a longer way: 300 becomes 44.
    ("mouse far away", "020064BE 020064BD 020064BD", "done"),
    ("mouse one too far", "020040C0 020040BF", "done"),
    ("mouse wheel far away", "020000009C 020000009C 020000009C", "done"),
    // The default delay goes before every command. Momentum has it after every one but this.
    ("a button and then the default delay", "+800 01000028 01", "done"),
    // After a pause Momentum starts the wait between two letters again.
    ("paused between two letters", "+100 01000004 01 +850 01000005 01 +100 01000006 01", "done"),
    // A symbol is on its key only together with Shift or AltGr. Letters and digits name the key itself, as in Momentum.
    (
        "every number and symbol with a modifier",
        "01010027 01 0101001E 01 0101001F 01 01010020 01 01010021 01 01010022 01 01010023 01 01010024 01 01010025 01 \
         01010026 01 0103001E 01 01030034 01 01030020 01 01030021 01 01030022 01 01030024 01 01010034 01 01030026 01 \
         01030027 01 01030025 01 0103002E 01 01010036 01 0101002D 01 01010037 01 01010038 01 01030033 01 01010033 01 \
         01030036 01 0101002E 01 01030037 01 01030038 01 0103001F 01 0101002F 01 01010031 01 01010030 01 01030023 01 \
         0103002D 01 01010035 01 0103002F 01 01030031 01 01030030 01 01030035 01",
        "done",
    ),
    (
        "every number and symbol with a modifier in French",
        "01010027 01 0101001E 01 0101001F 01 01010020 01 01010021 01 01010022 01 01010023 01 01010024 01 01010025 01 \
         01010026 01 01010038 01 01010020 01 01410020 01 01010030 01 01030034 01 0101001E 01 01010021 01 01010022 01 \
         0101002D 01 01010031 01 0103002E 01 01010010 01 01010023 01 01030036 01 01030037 01 01010037 01 01010036 01 \
         01010064 01 0101002E 01 01030064 01 01030010 01 01410027 01 01410022 01 01410025 01 0141002D 01 0101002F 01 \
         01010025 01 01410024 01 01410021 01 01410023 01 0141002E 01 0141001F 01",
        "done",
    ),
    // Linux knows these keys by their place, whatever the layout.
    ("system request in French", "01040046 0104004614 01 01040046 010400461E 01", "done"),
];
