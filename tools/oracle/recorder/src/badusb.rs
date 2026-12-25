// SPDX-License-Identifier: GPL-3.0-only

use std::fmt::Write;

use oxiflipper_golden::{Case, quote};
use serde::Deserialize;

use crate::oracle::Oracle;
use crate::{Book, bytes, files_in};

const RESOURCES: &str = "applications/main/bad_usb/resources/badusb";

/// When the computer is there, and when the person starts the script. Bluetooth needs some time before the first.
const CONNECTED: u32 = 500;
const STARTED: u32 = 1000;

const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
const SYMBOLS: &str = "0123456789!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
const KEYS: &str = "DOWNARROW DOWN LEFTARROW LEFT RIGHTARROW RIGHT UPARROW UP ENTER BREAK PAUSE CAPSLOCK DELETE \
                    BACKSPACE END ESC ESCAPE HOME INSERT NUMLOCK PAGEUP PAGEDOWN PRINTSCREEN SCROLLLOCK SPACE TAB MENU \
                    APP F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 F13 F14 F15 F16 F17 F18 F19 F20 F21 F22 F23 F24";
const MODIFIERS: &str = "CTRL CONTROL SHIFT ALT GUI WINDOWS";
const MEDIA: &str = "POWER REBOOT SLEEP LOGOFF EXIT HOME BACK FORWARD REFRESH SNAPSHOT PLAY PAUSE PLAY_PAUSE NEXT_TRACK \
                     PREV_TRACK STOP EJECT MUTE VOLUME_UP VOLUME_DOWN FN BRIGHT_UP BRIGHT_DOWN";
const CLICKS: &str = "LEFTCLICK LEFT_CLICK RIGHTCLICK RIGHT_CLICK MIDDLECLICK MIDDLE_CLICK WHEELCLICK WHEEL_CLICK";

#[derive(Deserialize)]
struct Seen {
    interface: String,
    identity: Identity,
    reports: Vec<(u32, String)>,
    state: String,
    line: u32,
    lines: u32,
    error_line: Option<u32>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct Described {
    device: Option<String>,
    configuration: Option<String>,
    report_map: String,
    information: Option<String>,
    appearance: Option<u32>,
    interval_from: Option<u32>,
    interval_to: Option<u32>,
    identity: Identity,
}

#[derive(Deserialize)]
struct Identity {
    vendor: Option<u32>,
    product: Option<u32>,
    manufacturer: Option<String>,
    product_name: Option<String>,
    address: Option<String>,
    name: Option<String>,
}

type Events = [(u32, &'static str)];

/// A script, and what happens while it runs. Times count from its start.
struct Play<'a> {
    link: &'a str,
    layout: Option<&'a str>,
    script: &'a [u8],
    events: &'a Events,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let described = ["usb", "bluetooth"].map(|link| describe(oracle, link));
    book.write("badusb/describe", described.into());
    book.write("badusb/identity", identities(oracle));
    book.write("badusb/layouts", layouts(oracle));

    let mut demos = Vec::new();
    for path in files_in(&oracle.momentum(&format!("{RESOURCES}/Demos"))) {
        let script = std::fs::read(&path).expect("the script can be read");
        let name = path.file_stem().expect("it has a name").to_string_lossy();
        demos.extend(play(oracle, &name, &Play { link: "usb", layout: None, script: &script, events: &[] }));
    }
    book.write("badusb/demos", demos);
    book.write("badusb/commands", commands(oracle));
}

fn describe(oracle: &mut Oracle, link: &str) -> Case {
    let said: Described = oracle.ask(&format!("badusb describe {link}")).expect("it has no troubles");
    let mut case = Case::new(link);
    for (key, value) in [
        ("device", said.device),
        ("configuration", said.configuration),
        ("report_map", Some(said.report_map)),
        ("information", said.information),
        ("appearance", said.appearance.map(|number| number.to_string())),
        ("interval_from", said.interval_from.map(|number| number.to_string())),
        ("interval_to", said.interval_to.map(|number| number.to_string())),
    ] {
        if let Some(value) = value {
            case.add(key, value);
        }
    }
    add_identity(&mut case, &said.identity);
    case
}

fn add_identity(case: &mut Case, identity: &Identity) {
    let quoted = |text: &Option<String>| text.as_ref().map(|text| quote(&bytes(text)));
    for (key, value) in [
        ("vendor", identity.vendor.map(|number| format!("{number:04X}"))),
        ("product", identity.product.map(|number| format!("{number:04X}"))),
        ("manufacturer", quoted(&identity.manufacturer)),
        ("product_name", quoted(&identity.product_name)),
        ("address", identity.address.clone()),
        ("name", quoted(&identity.name)),
    ] {
        if let Some(value) = value {
            case.add(key, value);
        }
    }
}

fn ask(oracle: &mut Oracle, play: &Play) -> Option<Seen> {
    // An empty layout stands for the one that Momentum has built in.
    let layout = play.layout.map_or_else(Vec::new, |name| {
        let path = oracle.momentum(&format!("{RESOURCES}/assets/layouts/{name}.kl"));
        std::fs::read(path).expect("the layout can be read")
    });
    let (layout, script) = (quote(&layout), quote(play.script));
    let mut question = format!("badusb run {} {layout} {script} {CONNECTED}:connect {STARTED}:ok", play.link);
    for (at, event) in play.events {
        write!(question, " {}:{event}", STARTED + at).expect("a text takes all");
    }
    oracle.ask(&question).ok()
}

fn play(oracle: &mut Oracle, name: &str, play: &Play) -> Option<Case> {
    let seen = ask(oracle, play)?;
    let mut case = Case::new(name);
    case.add("link", &seen.interface);
    if let Some(layout) = play.layout {
        case.add("layout", layout);
    }
    for (at, event) in play.events {
        case.add("event", format!("{at} {event}"));
    }
    case.add("script", quote(play.script));
    case.add("typed", typed(&seen.reports));
    case.add("state", &seen.state);
    case.add("line", format!("{} of {}", seen.line, seen.lines));
    if let (Some(line), Some(error)) = (seen.error_line, seen.error) {
        case.add("error", format!("{line} {}", quote(&bytes(&error))));
    }
    Some(case)
}

/// Each report without the zeros at its end, and `+100` where time goes by. A report that says again what the last one of
/// its kind said is left out, because a computer does nothing with it.
fn typed(reports: &[(u32, String)]) -> String {
    let mut words = Vec::new();
    let mut time = STARTED;
    let mut last = ["01", "0200", "03"].map(str::to_owned);
    for (at, report) in reports {
        let mut short = report.as_str();
        while let Some(rest) = short.strip_suffix("00") {
            short = rest;
        }
        let kind = usize::from_str_radix(&report[..2], 16).expect("a report starts with its number") - 1;
        // What a mouse says after its buttons is how far it goes. To go there again is not the same, and to stand still
        // is nothing.
        let (pressed, is_moving) = if kind == 1 { (&report[..4], short.len() > 4) } else { (short, false) };
        let is_news = last[kind] != pressed || is_moving;
        pressed.clone_into(&mut last[kind]);
        if is_news {
            if *at != time {
                words.push(format!("+{}", at - time));
                time = *at;
            }
            words.push(short.to_owned());
        }
    }
    words.join(" ")
}

/// The file of each layout, and what is typed for every character in it.
fn layouts(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for path in files_in(&oracle.momentum(&format!("{RESOURCES}/assets/layouts"))) {
        let file = std::fs::read(&path).expect("the layout can be read");
        let name = path.file_stem().expect("it has a name").to_string_lossy();
        let has = |c: u8| file[usize::from(c) * 2..][..2] != [0, 0];
        let text: Vec<u8> = (1..128).filter(|c| *c != b'\n' && has(*c)).collect();
        let script = [b"STRING ", text.as_slice()].concat();
        let play = Play { link: "usb", layout: Some(&name), script: &script, events: &[] };
        let Some(seen) = ask(oracle, &play) else { continue };
        let mut case = Case::new(&*name);
        case.add("file", file.iter().map(|byte| format!("{byte:02X}")).collect::<String>());
        case.add("text", quote(&text));
        case.add("typed", typed(&seen.reports));
        cases.push(case);
    }
    cases
}

fn identities(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, script) in IDENTITIES {
        let play = Play { link: "usb", layout: None, script, events: &[] };
        let Some(seen) = ask(oracle, &play) else { continue };
        let mut case = Case::new(*name);
        case.add("script", quote(script));
        case.add("link", &seen.interface);
        add_identity(&mut case, &seen.identity);
        cases.push(case);
    }
    cases
}

fn commands(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut add = |name: &str, link, layout, script: &str, events: &Events| {
        cases.extend(play(oracle, name, &Play { link, layout, script: script.as_bytes(), events }));
    };
    let lines = |command: &str, names: &str| -> String {
        names.split_whitespace().map(|name| format!("{command}{name}\n")).collect()
    };
    let each =
        |command: &str, letters: &str| -> String { letters.chars().map(|c| format!("{command}{c}\n")).collect() };

    for link in ["usb", "bluetooth"] {
        add(&format!("every key by {link}"), link, None, &lines("", KEYS), &[]);
        add(&format!("every modifier by {link}"), link, None, &lines("", MODIFIERS), &[]);
        add(&format!("every media key by {link}"), link, None, &lines("MEDIA ", MEDIA), &[]);
        add(&format!("every button of the mouse by {link}"), link, None, &lines("", CLICKS), &[]);
        add(&format!("every number by {link}"), link, None, "ALTCHAR 0123456789", &[]);
        add(&format!("a bit of all by {link}"), link, None, A_BIT_OF_ALL, &[]);
    }
    let french = Some("fr-FR");
    add("every letter with a modifier", "usb", None, &each("CTRL ", LETTERS), &[]);
    add("every letter with a modifier in French", "usb", french, &each("CTRL ", LETTERS), &[]);
    add("every number and symbol with a modifier", "usb", None, &each("CTRL ", SYMBOLS), &[]);
    add("every number and symbol with a modifier in French", "usb", french, &each("CTRL ", SYMBOLS), &[]);
    add("system request in French", "usb", french, "SYSRQ q\nSYSRQ 1", &[]);
    for (name, script) in COMMANDS {
        add(name, "usb", None, script, &[]);
    }
    let long = "x".repeat(200);
    let long_lines: String = LONG_LINES.iter().map(|line| format!("{line} {long}\n")).collect();
    add("commands with a long text after them", "usb", None, &long_lines, &[]);
    add("a key with many spaces after it", "usb", None, &format!("ENTER{}\nTAB", " ".repeat(200)), &[]);
    add("a value after 128 bytes", "usb", None, &format!("DELAY {}5\nTAB", "0".repeat(200)), &[]);
    add("a long identity", "usb", None, LONG_PRODUCT, &[]);
    for (name, script, events) in EVENTS {
        add(name, "usb", None, script, events);
    }
    cases
}

const A_BIT_OF_ALL: &str = "STRING aZ!\nHOLD CTRL\nTAB\nRELEASE CTRL\nGLOBE f\nMEDIA MUTE\nMOUSEMOVE 1 -1\n\
                            MOUSESCROLL 2\nSYSRQ b\nHOLD a";

/// An identity of more than 128 bytes, and a command after it.
const LONG_PRODUCT: &str = "ID 1234:abcd Maker:abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrst\
                            uvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnop\nENTER";

const IDENTITIES: &[(&str, &[u8])] = &[
    ("cable, all of it", b"ID 1234:abcd Flipper Devices:Flipper Zero"),
    ("cable, only numbers", b"ID 1234:abcd"),
    ("cable, no product", b"ID 1234:abcd Maker"),
    ("cable, no maker", b"ID 1234:abcd :Product"),
    ("cable, short numbers", b"ID 1:2 A:B"),
    ("cable, a colon in the product", b"ID 1234:abcd A:B:C"),
    ("cable, zeros", b"ID 0:0 A:B"),
    ("cable, windows line ends", b"ID 1234:abcd Maker:Product\r"),
    ("cable, names of 31", b"ID 1234:abcd aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
    ("cable, a product of 32", b"ID 1234:abcd A:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbB"),
    ("cable, a maker of 32", b"ID 1234:abcd aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaA:B"),
    ("cable, numbers with five digits", b"ID 12345:abcde A:B"),
    ("cable, numbers with 0x", b"ID 0x046D:0XC529 Logitech:Keyboard"),
    ("cable, letters after the numbers", b"ID 1234:abcdh Maker:Product"),
    ("cable, a space between the numbers", b"ID 1234: abcd Maker:Product"),
    ("cable, no colon", b"ID 1234 abcd Maker:Product"),
    ("cable, not numbers", b"ID hello:world A:B"),
    ("cable, no value", b"ID"),
    ("cable, two spaces before the numbers", b"ID  1234:abcd Maker:Product"),
    ("cable, two spaces before the names", b"ID 1234:abcd  Maker:Product"),
    ("cable, a tab before the names", b"ID 1234:abcd\tMaker:Product"),
    ("cable, spaces at the end", b"ID 1234:abcd Maker:Product  "),
    ("cable, a product of 120", LONG_PRODUCT.as_bytes()),
    ("cable, names that are not UTF-8", b"ID 1234:abcd Maker:C\xE2mera"),
    ("cable, spaces before it", b"  ID 1234:abcd Maker:Product"),
    ("cable, after a mark at the start of the file", b"\xEF\xBB\xBFID 1234:abcd Maker:Product"),
    ("cable, on the second line", b"REM first\nID 1234:abcd A:B"),
    ("cable, after a blank line", b"\nID 1234:abcd A:B"),
    ("bluetooth", b"BLE_ID AA:BB:CC:DD:EE:FF Smart Fridge"),
    ("bluetooth, the old name", b"BT_ID aa:bb:cc:dd:ee:ff Smart Fridge"),
    ("bluetooth, dashes", b"BLE_ID AA-BB-CC-DD-EE-FF Smart Fridge"),
    ("bluetooth, spaces", b"BLE_ID AA BB CC DD EE FF Smart Fridge"),
    ("bluetooth, short numbers", b"BLE_ID A: B:CC:DD:EE:FF Smart Fridge"),
    ("bluetooth, no separators", b"BLE_ID AABBCCDDEEFF Smart Fridge"),
    ("bluetooth, two spaces before the address", b"BLE_ID  AA:BB:CC:DD:EE:FF Smart Fridge"),
    ("bluetooth, two spaces before the name", b"BLE_ID AA:BB:CC:DD:EE:FF  Smart Fridge"),
    ("bluetooth, zeros", b"BLE_ID 00:00:00:00:00:00 Smart Fridge"),
    ("bluetooth, the address of the Flipper", b"BLE_ID 80:E1:26:12:34:56 Smart Fridge"),
    ("bluetooth, the address of nobody", b"BLE_ID 72:57:AC:D8:7A:6C Smart Fridge"),
    ("bluetooth, windows line ends", b"BLE_ID AA:BB:CC:DD:EE:FF Smart Fridge\r"),
    ("bluetooth, no name", b"BLE_ID AA:BB:CC:DD:EE:FF"),
    ("bluetooth, not an address", b"BLE_ID hello world, it is me"),
    ("bluetooth, a name of 40", b"BLE_ID AA:BB:CC:DD:EE:FF abcdefghijklmnopqrstuvwxyzabcdefghijklmn"),
];

/// Each command, and what people write by mistake. `MOUSEMOVE 10` and `MOUSESCROLL` are not here, because Momentum reads
/// past the end of the line there.
const COMMANDS: &[(&str, &str)] = &[
    ("an empty file", ""),
    ("a file of blank lines", "\n\n\n"),
    ("text", "STRING Hello, World!"),
    ("text with enter", "STRINGLN Hello, World!"),
    ("text with spaces around it", "STRING  a b  "),
    ("text with a tab", "STRING a\tb"),
    ("text with letters that no layout has", "STRING a\u{e9}\u{20ac}b"),
    ("text of two equal letters", "STRING aa"),
    ("text without text", "STRING"),
    ("text with enter and without text", "STRINGLN"),
    ("lines with spaces and tabs before them", "  STRING a\n\tSTRING b"),
    ("windows line ends", "STRING a\r\nENTER\r\n"),
    ("no line end", "ENTER"),
    ("blank lines", "\n\nSTRING a\n\n\nSTRING b\n\n"),
    ("comments", "REM STRING a\nREM\nSTRING b"),
    ("a mark at the start of the file", "\u{feff}STRING a"),
    ("a chain with spaces", "CTRL ALT DELETE"),
    ("a chain with hyphens", "CTRL-ALT-DELETE"),
    ("a chain with all", "CTRL-SHIFT ALT-GUI F5"),
    ("a chain with two spaces", "CTRL  c"),
    ("a chain that ends with a hyphen", "CTRL -"),
    ("a chain of only modifiers", "CTRL SHIFT"),
    ("a chain with a big letter", "GUI R"),
    ("a chain with a word that nobody knows", "CTRL DEL"),
    ("a chain with a click", "CTRL LEFTCLICK"),
    ("a word that nobody knows", "HELLO"),
    ("a key with text after it", "ENTER now"),
    ("a key in small letters", "enter"),
    ("a letter that the layout does not have", "CTRL \u{e9}"),
    ("delay", "STRING a\nDELAY 250\nSTRING b"),
    ("delay of zero", "STRING a\nDELAY 0\nSTRING b"),
    ("delay with a unit", "STRING a\nDELAY 100ms\nSTRING b"),
    ("delay with two spaces", "STRING a\nDELAY  100\nSTRING b"),
    ("delay without a value", "STRING a\nDELAY\nSTRING b"),
    ("delay with a word", "STRING a\nDELAY x\nSTRING b"),
    ("delay below zero", "STRING a\nDELAY -1\nSTRING b"),
    ("delay that does not fit", "STRING a\nDELAY 4294967296\nSTRING b"),
    ("default delay", "DEFAULT_DELAY 100\nSTRING a\nSTRING b\nDELAY 300\nSTRING c"),
    ("default delay, the other name", "DEFAULTDELAY 100\nSTRING a\nSTRING b"),
    ("default delay and a repeat", "DEFAULT_DELAY 100\nSTRING a\nREPEAT 2\nSTRING b"),
    ("default delay and comments", "DEFAULT_DELAY 100\nSTRING a\nREM one\nREM two\nSTRING b"),
    ("default delay without a value", "DEFAULT_DELAY"),
    ("string delay", "STRING_DELAY 50\nSTRING abc\nSTRING de"),
    ("string delay, the other name", "STRINGDELAY 50\nSTRINGLN abc\nSTRING de"),
    ("string delay for all", "DEFAULT_STRING_DELAY 50\nSTRING ab\nSTRINGLN cd\nENTER"),
    ("string delay for all, the other name", "DEFAULTSTRINGDELAY 50\nSTRING ab\nSTRING cd"),
    ("string delay over the one for all", "DEFAULT_STRING_DELAY 50\nSTRING_DELAY 10\nSTRING ab\nSTRING cd"),
    ("string delay of zero over the one for all", "DEFAULT_STRING_DELAY 50\nSTRING_DELAY 0\nSTRING ab\nSTRING cd"),
    ("string delay and a repeat", "STRING_DELAY 50\nSTRING ab\nREPEAT 1"),
    ("string delay and letters that no layout has", "STRING_DELAY 50\nSTRING a\u{e9}b"),
    ("string delay and default delay", "DEFAULT_DELAY 200\nSTRING_DELAY 50\nSTRING ab\nENTER"),
    ("string delay without a value", "STRING_DELAY"),
    ("string delay for all without a value", "DEFAULT_STRING_DELAY"),
    ("repeat", "STRING ab\nREPEAT 3\nENTER"),
    ("repeat a delay", "DELAY 100\nREPEAT 3\nENTER"),
    ("repeat a click", "LEFTCLICK\nREPEAT 1"),
    ("repeat zero times", "ENTER\nREPEAT 0\nTAB"),
    ("repeat without a value", "ENTER\nREPEAT\nTAB"),
    ("repeat after a comment", "ENTER\nREM hello\nREPEAT 2\nTAB"),
    ("repeat after a blank line", "ENTER\n\nREPEAT 2\nTAB"),
    ("repeat at the start", "REPEAT 2\nTAB"),
    ("hold a modifier", "HOLD SHIFT\nENTER\nRELEASE SHIFT\nENTER"),
    ("hold a modifier while typing", "HOLD SHIFT\nSTRING aBc\nRELEASE SHIFT"),
    ("hold a modifier and tap it", "HOLD CTRL\nCTRL c\nTAB\nRELEASE CTRL"),
    ("hold a letter", "HOLD a\nDELAY 500\nRELEASE a"),
    ("hold a letter and tap it", "HOLD a\nSTRING ab\nRELEASE a"),
    ("hold a chain", "HOLD CTRL SHIFT\nENTER\nRELEASE CTRL SHIFT"),
    ("hold a button of the mouse", "HOLD LEFTCLICK\nMOUSEMOVE 10 10\nRELEASE LEFTCLICK"),
    ("hold until the end", "HOLD SHIFT\nHOLD a\nHOLD RIGHTCLICK\nDELAY 100"),
    ("hold six", "HOLD a\nHOLD b\nHOLD c\nHOLD d\nHOLD e\nHOLD f\nRELEASE c\nHOLD g"),
    ("hold seven", "HOLD a\nHOLD b\nHOLD c\nHOLD d\nHOLD e\nHOLD f\nHOLD g"),
    ("hold six with modifiers", "HOLD CTRL\nHOLD SHIFT\nHOLD ALT\nHOLD GUI\nHOLD a\nHOLD b\nHOLD c"),
    ("hold six and tap", "HOLD a\nHOLD b\nHOLD c\nHOLD d\nHOLD e\nHOLD f\nSTRING g"),
    ("hold the same twice", "HOLD SHIFT\nHOLD SHIFT\nRELEASE SHIFT\nRELEASE SHIFT\nENTER"),
    ("hold nothing", "HOLD"),
    ("hold a word that nobody knows", "HOLD HELLO"),
    ("hold a letter that the layout does not have", "HOLD \u{e9}"),
    ("release with nothing held", "RELEASE a"),
    ("release something else", "HOLD a\nRELEASE b\nDELAY 100\nENTER"),
    ("release without a value", "HOLD a\nRELEASE"),
    ("release a word that nobody knows", "HOLD a\nRELEASE HELLO"),
    ("release a letter that the layout does not have", "HOLD a\nRELEASE \u{e9}"),
    ("system request", "SYSRQ b"),
    ("system request while a key is held", "HOLD CTRL\nSYSRQ b\nENTER"),
    ("system request without a value", "SYSRQ"),
    ("number of a character", "ALTCHAR 65"),
    ("number of a character with a zero", "ALTCHAR 0233"),
    ("number of a character with letters", "ALTCHAR 6x"),
    ("number of a character without a value", "ALTCHAR"),
    ("text by numbers", "ALTSTRING Hi !~"),
    ("text by numbers, the other name", "ALTCODE Hi"),
    ("text by numbers with letters that it does not have", "ALTSTRING a\u{e9}b"),
    ("text by numbers with only a letter that it does not have", "ALTSTRING \u{e9}"),
    ("text by numbers without text", "ALTSTRING"),
    ("media with a word that nobody knows", "MEDIA HELLO"),
    ("media without a value", "MEDIA"),
    ("globe with a letter", "GLOBE f"),
    ("globe with a key", "GLOBE LEFT"),
    ("globe with a modifier", "GLOBE SHIFT f"),
    ("globe without a value", "GLOBE"),
    ("globe with a word that nobody knows", "GLOBE HELLO"),
    ("globe with a letter that the layout does not have", "GLOBE \u{e9}"),
    ("mouse", "MOUSEMOVE 10 -20\nMOUSE_MOVE -127 127\nMOUSESCROLL 5\nMOUSE_SCROLL -5"),
    ("mouse to nowhere", "MOUSEMOVE 0 0\nMOUSESCROLL 0"),
    ("mouse far away", "MOUSEMOVE 300 -200"),
    ("mouse one too far", "MOUSEMOVE 128 -129"),
    ("mouse with two spaces", "MOUSEMOVE  10 20"),
    ("mouse wheel far away", "MOUSESCROLL -300"),
    ("mouse with a word", "MOUSEMOVE x y"),
    ("mouse with a word after the first number", "MOUSEMOVE 10 y"),
    ("mouse wheel with a word", "MOUSESCROLL x"),
    ("a button before going on", "STRING a\nWAIT_FOR_BUTTON_PRESS\nSTRING b"),
];

/// Commands that have all they need long before the end of their line.
const LONG_LINES: &[&str] = &["DELAY 100", "ENTER", "CTRL c", "MOUSEMOVE 1 2", "MEDIA MUTE", "ALTCHAR 65", "REPEAT 1"];

/// What the person and the computer do while a script runs. A pause ends a wait of Momentum at its next tenth of a
/// second, so all these are at one.
const EVENTS: &[(&str, &str, &Events)] = &[
    ("a button lets it go on", "STRING a\nWAIT_FOR_BUTTON_PRESS\nSTRING b", &[(700, "ok")]),
    ("stopped", "HOLD SHIFT\nDELAY 1000\nENTER", &[(300, "ok")]),
    ("stopped between two letters", "DEFAULT_STRING_DELAY 100\nSTRING abcdef", &[(250, "ok")]),
    ("paused and gone on", "STRING a\nDELAY 500\nSTRING b", &[(200, "pause"), (900, "pause")]),
    ("paused between two letters", "DEFAULT_STRING_DELAY 100\nSTRING abc", &[(150, "pause"), (900, "pause")]),
    ("paused with a key held", "HOLD SHIFT\nDELAY 500\nENTER", &[(200, "pause"), (900, "pause")]),
    ("paused and stopped", "HOLD SHIFT\nDELAY 500\nENTER", &[(200, "pause"), (900, "ok")]),
    ("the computer goes away", "HOLD SHIFT\nDELAY 500\nENTER", &[(200, "disconnect")]),
];
