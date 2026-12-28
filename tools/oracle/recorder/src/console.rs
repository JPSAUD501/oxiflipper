// SPDX-License-Identifier: GPL-3.0-only

//! What a terminal and a program type into the command line, and what comes back, letter by letter. The messages are the
//! ones behind `start_rpc_session`.

use std::path::Path;

use oxiflipper_client::{
    pb::{Main, StopSession, main::Content},
    pb_property as property, pb_storage as storage, pb_system as system,
};
use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use prost::Message as _;
use serde::Deserialize;

use crate::{Book, bytes};

const CARDS: &str = "../../../crates/storage/tests/files/cards";

#[derive(Deserialize)]
struct Dialog {
    /// First what comes by itself, then what comes after each thing that was sent.
    said: Vec<String>,
    did: Vec<String>,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let shell = SHELL.iter().map(|(name, sent)| (*name, "fat32", *sent));
    let device = DEVICE.iter().map(|(name, sent)| (*name, "fat32", *sent));
    let areas = AREAS.iter().map(|(name, sent)| (*name, "fat32", *sent));
    let text = |card, sent: &[&str]| {
        let sent: Vec<Vec<u8>> = sent.iter().map(|text| text.as_bytes().to_vec()).collect();
        (card, sent)
    };
    for (file, dialogs) in
        [("shell", shell.collect::<Vec<_>>()), ("device", device.collect()), ("areas", areas.collect())]
    {
        let cases = dialogs.into_iter().filter_map(|(name, card, sent)| {
            let (card, sent) = text(card, sent);
            talk(oracle, name, card, &sent, false)
        });
        let cases = cases.collect();
        book.write(&format!("console/{file}"), cases);
    }

    let mut cases = Vec::new();
    for card in ["fat32", "exfat"] {
        for (name, sent) in FILES {
            let (card, sent) = text(card, sent);
            cases.extend(talk(oracle, &format!("{card}: {name}"), card, &sent, false));
        }
    }
    book.write("console/files", cases);

    let mut cases = Vec::new();
    for (name, sent) in messages() {
        cases.extend(talk(oracle, name, "fat32", &sent, true));
    }
    book.write("console/messages", cases);
}

fn talk(oracle: &mut Oracle, name: &str, card: &str, sent: &[Vec<u8>], is_session: bool) -> Option<Case> {
    let image = Path::new(env!("CARGO_MANIFEST_DIR")).join(CARDS).join(card).with_extension("card");
    let mut question = format!("console @{}", image.display());
    if is_session {
        question += r#" "start_rpc_session\r""#;
    }
    for sent in sent {
        question += " ";
        question += &quote(sent);
    }
    let answer: Dialog = oracle.ask(&question).ok()?;

    let mut case = Case::new(name);
    case.add("card", card);
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    // The greeting, and the echo of the line that starts the session, are the same in all of them.
    let answers = answer.said.iter().skip(1 + usize::from(is_session));
    for (sent, said) in sent.iter().zip(answers) {
        let said = bytes(said);
        let (sent, said) = if is_session { (hex(sent), hex(&said)) } else { (quote(sent), quote(&said)) };
        case.add("send", sent);
        case.add("said", said);
    }
    for did in answer.did {
        case.add("did", did);
    }
    Some(case)
}

type Typed = &'static [(&'static str, &'static [&'static str])];

const SHELL: Typed = &[
    ("nothing typed", &["\r", "   \r", "\r\r"]),
    ("a command that is not there", &["none\r", "none with words\r", "  none\r", "ech\r"]),
    ("spaces around", &["  echo one\r\x03", "echo  one \r\x03"]),
    (
        "the arrows move",
        &["dtae", "\x1b[D\x1b[D", "\x1b[C", "\x1b[D", "\x1b[D\x1b[D\x1b[D\x1b[D", "\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C"],
    ),
    ("a letter in the middle", &["dte", "\x1b[D", "\x1b[D", "a", "\r"]),
    ("letters are taken away", &["datex", "\x7f", "\x08", "\x1b[D", "\x7f", "\x7f\x7f\x7f\x7f"]),
    ("both ends of the line", &["ate", "\x1b[H", "d", "\x1b[F", "x\x7f", "\r"]),
    ("the other codes for both ends", &["date", "\x01", "\x05"]),
    ("keys that a terminal has and Momentum does not know", &["date\x1b[1~", "\x1b[4~", "\x1b[15~"]),
    ("word by word", &["one two  three", "\x1b[1;5D", "\x1b[1;5D", "\x1b[1;5D", "\x1b[1;5C", "\x1b[1;5C", "\x1b[1;5C"]),
    ("a word is taken away", &["one two  three", "\x17", "\x17", "\x17", "\x17"]),
    ("a line is given up", &["some", "\x03", "\x03", "date\r"]),
    ("the screen is cleared", &["dat", "\x0c", "e\r"]),
    ("the end of the text", &["dat", "\x04", "\x04"]),
    (
        "lines from before",
        &["date\r", "info else\r", "\x1b[A", "\x1b[A", "\x1b[A", "\x1b[B", "\x1b[B", "\x1b[A\x1b[A\r", "\x1b[A", "\r"],
    ),
    ("a line from before is changed", &["date\r", "\x1b[A", "x", "\x7f\r", "\x1b[A", "\x1b[A"]),
    ("the same line twice", &["date\r", "date\r", "\x1b[A", "\x1b[A"]),
    ("one name fits", &["dat\t", "\r"]),
    ("several names fit", &["s\t", "\t", "\r", "\r"]),
    (
        "two names fit",
        &["b\t", "\x1b[B", "\x1b[C", "\x1b[D", "\x1b[A", "\x1b", "\t", "u", "\x7f\t", "\t", "\r", "\x03"],
    ),
    ("no name fits", &["x\t", "\r"]),
    ("the names are looked at and left", &["s\t", "\x03", "\r"]),
    ("escape alone", &["dat", "\x1b", "e\r"]),
    ("exit", &["exit\r"]),
    ("a session starts and ends", &["start_rpc_session\r"]),
];

const DEVICE: Typed = &[
    ("what it is", &["device_info\r", "!\r", "info\r", "info device\r", "info else\r", "info device more\r"]),
    ("its power", &["info power\r", "info power_debug\r"]),
    (
        "the clock",
        &[
            "date\r",
            "date 2027-01-02 03:04:05 6\r",
            "date\r",
            "date 2027-13-02 03:04:05 6\r",
            "date 2027-01-02 24:04:05 6\r",
            "date 2027-01-02 03:04:05 8\r",
        ],
    ),
    ("a day that is not in the calendar", &["date 2027-02-31 03:04:05 6\r"]),
    ("how long it is on", &["uptime\r"]),
    ("the lights", &["led\r", "led r 255\r", "led g 1\r", "led b 0\r", "led bl 128\r", "led r 256\r"]),
    ("a light that is not there", &["led x 1\r", "led r\r"]),
    ("the motor", &["vibro 1\r", "vibro 0\r", "vibro 2\r", "vibro\r"]),
    (
        "its settings",
        &[
            "sysctl debug 1\r",
            "sysctl debug 0\r",
            "sysctl debug 2\r",
            "sysctl heap_track none\r",
            "sysctl heap_track main\r",
            "sysctl heap_track x\r",
            "sysctl sleep_mode default\r",
            "sysctl sleep_mode legacy\r",
            "sysctl sleep_mode x\r",
            "sysctl log_level\r",
            "sysctl log_level warn\r",
            "sysctl log_level x\r",
        ],
    ),
    ("what only a debug build tracks", &["sysctl\r", "sysctl heap_track tree\r", "sysctl heap_track all\r"]),
    ("its power is changed", &["power\r", "power x\r", "power 5v 1\r", "power 5v 0\r", "power 3v3 1\r"]),
    ("the pins with a wrong word", &["power 5v 2\r", "power 5v\r"]),
    ("the log", &["log none\r", "\x03", "log x\r"]),
    ("off", &["power off\r"]),
    ("again", &["power reboot\r"]),
    ("again into the update mode", &["power reboot2dfu\r"]),
    (
        "the keys",
        &[
            "input\r",
            "input x\r",
            "input send up press\r",
            "input send ok short\r",
            "input send back long\r",
            "input send up\r",
            "input send x press\r",
            "input send up x\r",
        ],
    ),
    ("the memory", &["free\r"]),
    ("what runs", &["top 0\r"]),
    ("what comes back", &["echo\r", "abc", "\x1b[A", "\r", "\x03"]),
];

/// The commands of the areas, with the made-up world of `console/areas.c` around them.
const AREAS: Typed = &[
    (
        "the pins of a person",
        &[
            "gpio\r",
            "gpio x PA7\r",
            "gpio read PA4\r",
            "gpio read PA7\r",
            "gpio mode PA7 1\r",
            "gpio set PA7 1\r",
            "gpio set PA7 0\r",
            "gpio read PA7\r",
            "gpio mode PA7 0\r",
            "gpio read PA7\r",
            "gpio set PA7 1\r",
        ],
    ),
    (
        "pins that are not there",
        &[
            "gpio read PX9\r",
            "gpio mode PX9 1\r",
            "gpio set PX9 1\r",
            "gpio read\r",
            "gpio set PA7\r",
            "gpio set PA7 2\r",
            "gpio read PB14\r",
        ],
    ),
    ("a pin with a wrong mode", &["gpio mode PA7 2\r", "gpio mode PA7\r"]),
    (
        "pins that can break something",
        &[
            "sysctl debug 1\r",
            "gpio read PX9\r",
            "gpio mode PB14 1\r",
            "n",
            "gpio mode PB14 1\r",
            "y",
            "gpio set PB14 1\r",
            "y",
            "gpio read PB14\r",
        ],
    ),
    ("chips on the bus", &["i2c\r"]),
    (
        "sounds",
        &[
            "buzzer\r",
            "buzzer freq\r",
            "buzzer freq x\r",
            "buzzer freq 440 50\r",
            "buzzer freq 440.5 50ms\r",
            "buzzer note a4 50\r",
            "buzzer note cs5 50\r",
            "buzzer freq 440\r",
            "buzzer x 1\r",
            "buzzer note a4 10s\r",
            "\x03",
        ],
    ),
    ("a note that is not there", &["buzzer note x9 50\r", "buzzer note a4 x\r"]),
    (
        "texts with a key of the chip",
        &[
            "crypto\r",
            "crypto has_key 1\r",
            "crypto has_key 11\r",
            "crypto has_key 99\r",
            "crypto encrypt 11 000102030405060708090a0b0c0d0e0f\r",
            "hello",
            "\x03",
            "crypto decrypt 11 000102030405060708090a0b0c0d0e0f\r",
            "636f6564600e0d0c0302010007060504",
            "\x03",
            "crypto encrypt 1 000102030405060708090a0b0c0d0e0f\r",
            "x",
            "\x03",
        ],
    ),
    (
        "a key of the chip with something wrong",
        &[
            "crypto encrypt 11 00\r",
            "crypto encrypt 99 000102030405060708090a0b0c0d0e0f\r",
            "x",
            "\x03",
            "crypto decrypt 11 000102030405060708090a0b0c0d0e0f\r",
            "6x",
            "\x03",
            "crypto encrypt\r",
            "crypto has_key\r",
        ],
    ),
    (
        "a long text with a key of the chip",
        &[
            "crypto encrypt 11 000102030405060708090a0b0c0d0e0f\r",
            "This one has more than one block, and more than a line of the display, so that all of it is seen: 0123456789",
            "\x03",
        ],
    ),
    (
        "apps are opened and closed",
        &[
            "loader\r",
            "loader x\r",
            "loader list\r",
            "loader info\r",
            "loader close\r",
            "loader open\r",
            "loader open NFC\r",
            "loader info\r",
            "loader open NFC\r",
            "nfc\r",
            "loader signal 5 1a\r",
            "loader close\r",
            "loader info\r",
            "loader open Nothing\r",
            "loader open \"Snake Game\" /ext/a b\r",
            "loader close\r",
            "loader info\r",
        ],
    ),
    (
        "a new firmware",
        &[
            "update\r",
            "update help\r",
            "update x y\r",
            "update backup /ext/a.tar\r",
            "update backup /ext/bad.tar\r",
            "update restore /ext/a.tar\r",
            "update restore /ext/bad.tar\r",
            "update install /ext/bad.fuf\r",
            "update install /ext/update/a.fuf\r",
        ],
    ),
    (
        "the Bluetooth radio",
        &[
            "bt\r",
            "bt hci_info\r",
            "bt x\r",
            "bt tx_carrier 1 1\r",
            "sysctl debug 1\r",
            "bt\r",
            "bt tx_carrier 1 6\r",
            "\x03",
            "bt rx_carrier 39\r",
            "\x03",
            "bt tx_packet 0 5 2\r",
            "\x03",
            "bt rx_packet 7 1\r",
            "\x03",
        ],
    ),
    (
        "a test of the radio with a wrong number",
        &[
            "sysctl debug 1\r",
            "bt tx_packet 0 6 1\r",
            "\x03",
            "bt tx_carrier 40 1\r",
            "\x03",
            "bt rx_packet 7 3\r",
            "\x03",
            "bt tx_carrier\r",
            "\x03",
        ],
    ),
    ("the 1-Wire bus", &["onewire search\r", "onewire\r"]),
    (
        "keys for the contacts",
        &[
            "ikey\r",
            "ikey x\r",
            "ikey read\r",
            "ikey write\r",
            "ikey write Dallas 01\r",
            "ikey write Dallas 0111223344556693\r",
            "ikey write Dallas 01BB223344556693\r",
            "ikey write dallas 01AA223344556693\r",
            "\x03",
            "ikey write Cyfral 1234\r",
            "ikey emulate Cyfral 1234\r",
            "\x03",
            "ikey emulate Metakom 12345678\r",
            "\x03",
            "ikey emulate X 12\r",
        ],
    ),
    (
        "tags are read",
        &[
            "rfid\r",
            "rfid x\r",
            "rfid read\r",
            "rfid read normal\r",
            "rfid read ask\r",
            "rfid read indala\r",
            "\x03",
            "rfid read x\r",
        ],
    ),
    (
        "other names for the same",
        &[
            "rfid read psk\r",
            "\x03",
            "rfid raw_read normal /ext/a.raw\r",
            "\x03",
            "rfid raw_read indala /ext/a.raw\r",
            "\x03",
            "rfid raw_read ask \"/ext/a b.raw\"\r",
            "\x03",
            "ikey emulate Dallas 0111223344556693\r",
            "\x03",
        ],
    ),
    (
        "tags are written",
        &[
            "rfid write\r",
            "rfid write EM4100 123456789A\r",
            "rfid write Viking 12345678\r",
            "rfid write AWID 123456789A123456\r",
            "rfid write AWID 1234567890ABCDEF12\r",
            "\x03",
            "rfid write EM4100 12\r",
            "rfid write None 12\r",
            "rfid emulate EM4100 123456789A\r",
            "\x03",
            "rfid emulate X\r",
        ],
    ),
    (
        "pulses of a tag",
        &[
            "rfid raw_read\r",
            "rfid raw_read ask\r",
            "rfid raw_read x /ext/a.raw\r",
            "rfid raw_read ask /ext/a.raw\r",
            "\x03",
            "rfid raw_read psk /ext/a.raw\r",
            "\x03",
            "rfid raw_read ask /ext/bad.raw\r",
            "rfid raw_read ask /ext/slow.raw\r",
            "\x03",
            "rfid raw_emulate\r",
            "rfid raw_emulate /ext/none.raw\r",
            "rfid raw_emulate /ext/keep.txt\r",
            "\x03",
        ],
    ),
    (
        "pulses of a tag are looked at",
        &[
            "rfid raw_analyze\r",
            "rfid raw_analyze /ext/none.raw\r",
            "rfid raw_analyze /ext/keep.txt\r",
            "storage write_chunk /ext/tag.ask.raw 34\r",
            TAG,
            "rfid raw_analyze /ext/tag.ask.raw\r",
            "storage write_chunk /ext/none.ask.raw 28\r",
            NO_TAG,
            "rfid raw_analyze /ext/none.ask.raw\r",
        ],
    ),
    (
        "light is seen and sent",
        &[
            "ir\r",
            "ir rx\r",
            "\x03",
            "ir rx raw\r",
            "\x03",
            "ir rx x\r",
            "ir tx NEC 04 08\r",
            "ir tx NEC 104 08\r",
            "ir tx None 04 08\r",
            "ir tx RAW F:38000 DC:50 900 450 900\r",
            "ir tx RAW F:5000 DC:0 900 450 900\r",
            "ir tx RAW F:38000\r",
            "ir tx\r",
        ],
    ),
    (
        "remotes for many devices",
        &[
            "storage mkdir /ext/infrared\r",
            "storage mkdir /ext/infrared/assets\r",
            "storage write_chunk /ext/infrared/assets/tv.ir 299\r",
            TV,
            "ir\r",
            "ir universal\r",
            "ir universal list\r",
            "ir universal list none\r",
            "ir universal tv\r",
            "ir universal none Power\r",
            "ir universal tv None\r",
            "ir universal tv Power\r",
            "ir universal tv Mute\r",
        ],
    ),
    (
        "the signals of a remote",
        &[
            "storage mkdir /ext/infrared\r",
            "storage mkdir /ext/infrared/assets\r",
            "storage write_chunk /ext/infrared/assets/tv.ir 299\r",
            TV,
            "ir universal list tv\r",
        ],
    ),
    (
        "signals get a protocol",
        &[
            "ir decode\r",
            "ir decode /ext/none.ir\r",
            "ir decode \"/ext/no one.ir\"\r",
            "ir decode /ext/keep.txt\r",
            "storage write_chunk /ext/a.ir 563\r",
            SIGNALS,
            "ir decode /ext/a.ir\r",
            "ir decode /ext/a.ir /ext/none/b.ir\r",
            "ir decode /ext/a.ir /ext/b.ir\r",
        ],
    ),
    (
        "a library with a repeat and a signal that is none",
        &[
            "storage write_chunk /ext/library.ir 765\r",
            LIBRARY,
            "ir decode /ext/library.ir\r",
            "ir decode /ext/library.ir /ext/found.ir\r",
            "storage read /ext/found.ir\r",
        ],
    ),
    (
        "words that are longer than a command of infrared",
        &["ir rxfoo\r", "\x03", "ir txfoo NEC 04 08\r", "ir decoded /ext/none.ir\r"],
    ),
    ("pulses come faster than they are read", &["subghz rx 434420000 0\r", "\x03"]),
    ("a chat where the radio does not start", &["subghz chat 434420000 0\r"]),
    (
        "a file with a modulation of its own is sent",
        &["storage write_chunk /ext/custom.sub 346\r", CUSTOM, "subghz tx_from_file /ext/custom.sub 3 0\r"],
    ),
    (
        "a file that cannot be sent",
        &[
            "storage write_chunk /ext/version.sub 170\r",
            SUB_VERSION,
            "subghz tx_from_file /ext/version.sub 1 0\r",
            "storage write_chunk /ext/no_frequency.sub 149\r",
            SUB_NO_FREQUENCY,
            "subghz tx_from_file /ext/no_frequency.sub 1 0\r",
            "storage write_chunk /ext/frequency.sub 170\r",
            SUB_FREQUENCY,
            "subghz tx_from_file /ext/frequency.sub 1 0\r",
            "storage write_chunk /ext/no_preset.sub 131\r",
            SUB_NO_PRESET,
            "subghz tx_from_file /ext/no_preset.sub 1 0\r",
            "storage write_chunk /ext/preset.sub 144\r",
            SUB_PRESET,
            "subghz tx_from_file /ext/preset.sub 1 0\r",
            "storage write_chunk /ext/size.sub 343\r",
            SUB_SIZE,
            "subghz tx_from_file /ext/size.sub 1 0\r",
            "storage write_chunk /ext/data.sub 346\r",
            SUB_DATA,
            "subghz tx_from_file /ext/data.sub 1 0\r",
            "storage write_chunk /ext/no_protocol.sub 105\r",
            SUB_NO_PROTOCOL,
            "subghz tx_from_file /ext/no_protocol.sub 1 0\r",
            "storage write_chunk /ext/no_key.sub 141\r",
            SUB_NO_KEY,
            "subghz tx_from_file /ext/no_key.sub 1 0\r",
        ],
    ),
    (
        "a recording of a tag that is read too slowly",
        &["storage write_chunk /ext/slow.raw 34\r", TAG, "rfid raw_emulate /ext/slow.raw\r", "\x03"],
    ),
    (
        "keys of the other types",
        &[
            "ikey emulate DS1992 0811223344556693\r",
            "\x03",
            "ikey emulate DS1996 0C11223344556693\r",
            "\x03",
            "ikey emulate DS1971 1411223344556693\r",
            "\x03",
            "ikey emulate DSGeneric 7711223344556693\r",
            "\x03",
            "ikey emulate DS1992 08\r",
        ],
    ),
    (
        "remotes are heard",
        &[
            "subghz\r",
            "subghz x\r",
            "subghz rx\r",
            "\x03",
            "subghz rx 433920000 0\r",
            "\x03",
            "subghz rx 433920000 1\r",
            "\x03",
            "subghz rx 100000000 0\r",
            "subghz rx 433920000\r",
            "subghz rx_raw 315000000\r",
            "\x03",
        ],
    ),
    ("pulses on a wrong frequency", &["subghz rx_raw 100000000\r"]),
    (
        "a remote is sent",
        &[
            "subghz tx 74BADE 433920000 403 10 0\r",
            "subghz tx 74BADE 433920000 403 10 1\r",
            "subghz tx 74BADE 868350000 403 10 0\r",
            "subghz tx 74BADE 100000000 403 10 0\r",
            "subghz tx X\r",
        ],
    ),
    (
        "a file is sent",
        &[
            "subghz tx_from_file /ext/none.sub\r",
            "subghz tx_from_file /ext/keep.txt\r",
            "storage write_chunk /ext/key.sub 180\r",
            KEY,
            "subghz tx_from_file /ext/key.sub 3 0\r",
            "storage write_chunk /ext/pulses.sub 143\r",
            PULSES,
            "subghz tx_from_file /ext/pulses.sub 1 1\r",
            "storage write_chunk /ext/unknown.sub 177\r",
            UNKNOWN,
            "subghz tx_from_file /ext/unknown.sub 1 0\r",
        ],
    ),
    (
        "a file with pulses is decoded",
        &[
            "subghz decode_raw\r",
            "subghz decode_raw /ext/none.sub\r",
            "subghz decode_raw /ext/keep.txt\r",
            "storage write_chunk /ext/key.sub 180\r",
            KEY,
            "subghz decode_raw /ext/key.sub\r",
            "storage write_chunk /ext/pulses.sub 143\r",
            PULSES,
            "subghz decode_raw /ext/pulses.sub\r",
        ],
    ),
    (
        "only a wave",
        &[
            "subghz tx_carrier 433920000\r",
            "sysctl debug 1\r",
            "subghz\r",
            "subghz tx_carrier 433920000\r",
            "\x03",
            "subghz tx_carrier 868350000\r",
            "subghz tx_carrier 100000000\r",
            "subghz rx_carrier 433920000\r",
            "\x03",
            "subghz rx_carrier 100000000\r",
        ],
    ),
    (
        "keys for the radio are encrypted",
        &[
            "sysctl debug 1\r",
            "subghz encrypt_keeloq /ext/a /ext/b 000102030405060708090a0b0c0d0e0f\r",
            "subghz encrypt_keeloq /ext/bad /ext/b 000102030405060708090a0b0c0d0e0f\r",
            "subghz encrypt_keeloq /ext/a /ext/bad 000102030405060708090a0b0c0d0e0f\r",
            "subghz encrypt_keeloq /ext/a\r",
            "subghz encrypt_raw /ext/a /ext/b 000102030405060708090a0b0c0d0e0f\r",
            "subghz encrypt_raw /ext/bad /ext/b 000102030405060708090a0b0c0d0e0f\r",
            "subghz encrypt_raw\r",
        ],
    ),
    ("others are in the chat", &["subghz chat 433920000 0\r", "hi", "\x7f\x7fhello\r", "\x03"]),
    (
        "a chat where nobody may send",
        &["subghz chat 868350000 0\r", "subghz chat 100000000 0\r", "subghz chat 433920000\r"],
    ),
    ("the line for cards", &["nfc\r", "none\r", "nfc\r", "exit\r", "date\r"]),
    (
        "kinds of cards",
        &[
            "nfc\r",
            "scanner\r",
            "scanner -t\r",
            "scanner --tree\r",
            "scanner -h\r",
            "scanner -x\r",
            "scanner x\r",
            "scanner -t -t\r",
            "field\r",
            "\x03",
        ],
    ),
    (
        "bytes for cards",
        &[
            "nfc\r",
            "raw\r",
            "raw -p 14a -d 3000 -s\r",
            "raw -p 14a -d 3000 -sc\r",
            "raw -skc -p 14a -d 3000 -t 1000\r",
            "raw -p 14a -d 3004\r",
            "raw -p 14b -d 0500 -s\r",
            "raw -p 14b -d 0500\r",
            "raw -p 15 -d 0201 -sc\r",
            "raw -p felica -d 0600FFFF0000 -s\r",
            "raw -p none -d 00\r",
            "raw -p 14a -d 0\r",
            "raw -p\r",
            "raw -sd 00 -p 14a\r",
            "raw --protocol 14a --data 3000\r",
        ],
    ),
    ("a card of another kind after one that is kept", &["nfc\r", "raw -sk -p 14a -d 3000\r", "raw -p 14b -d 0500\r"]),
    (
        "payloads for cards",
        &[
            "nfc\r",
            "apdu\r",
            "apdu -d 00A4040000 01\r",
            "apdu -p 4b -d 00A4040000\r",
            "apdu -p 4b -d 00B0 00B1\r",
            "apdu -p none -d 00\r",
        ],
    ),
    (
        "an Ultralight card",
        &[
            "nfc\r",
            "mfu\r",
            "mfu x\r",
            "mfu rdbl\r",
            "mfu rdbl -b 4\r",
            "mfu rdbl -b 44\r",
            "mfu rdbl -b 99\r",
            "mfu rdbl -b x\r",
            "mfu wrbl -b 5 -d 01020304\r",
            "mfu wrbl -b 44 -d 01020304\r",
            "mfu wrbl -b 5 -d 0102\r",
        ],
    ),
    (
        "all that an Ultralight card says",
        &[
            "storage mkdir /ext/nfc\r",
            "storage mkdir /ext/nfc/assets\r",
            "storage write_chunk /ext/nfc/assets/vendors.nfc 63\r",
            VENDORS,
            "nfc\r",
            "mfu info\r",
        ],
    ),
    (
        "a card is kept",
        &[
            "storage mkdir /ext/nfc\r",
            "nfc\r",
            "dump -h\r",
            "dump -f /ext/nfc/a.nfc\r",
            "dump -f /ext/nfc/a.nfc\r",
            "dump -f /ext/none/a.nfc\r",
            "dump -p mfu -f /ext/nfc/b.nfc\r",
            "dump -p 14_3a -t 100 -f /ext/nfc/c.nfc\r",
            "dump -p x\r",
            "dump -k 01020304 -p mfu -f /ext/nfc/d.nfc\r",
            "dump -p mfu\r",
            "exit\r",
            "storage list /ext/nfc\r",
        ],
    ),
    ("a password of a wrong size", &["nfc\r", "dump -k 00\r"]),
    (
        "a card is emulated",
        &[
            "storage mkdir /ext/nfc\r",
            "nfc\r",
            "dump -p mfu -f /ext/nfc/a.nfc\r",
            "emulate\r",
            "emulate -f /ext/nfc/a.nfc\r",
            "\x03",
            "emulate -f /ext/none.nfc\r",
            "emulate -f /ext/keep.txt\r",
        ],
    ),
    (
        "an archive",
        &[
            "storage extract\r",
            "storage extract /ext/none.tar /ext/x\r",
            "storage extract /ext/keep.txt\r",
            "storage write_chunk /ext/a.tar 23\r",
            ARCHIVE,
            "storage extract /ext/a.tar /ext/x\r",
            "storage write_chunk /ext/b.tar 6\r",
            BROKEN,
            "storage extract /ext/b.tar /ext/x\r",
        ],
    ),
];

const VENDORS: &str = "\
    Filetype: NFC Vendors\n\
    Version: 1\n\
    4: NXP Semiconductors Germany\n";
/// A remote for many devices.
const TV: &str = "\
    Filetype: IR library file\n\
    Version: 1\n\
    #\n\
    name: Power\n\
    type: parsed\n\
    protocol: NEC\n\
    address: 04 00 00 00\n\
    command: 08 00 00 00\n\
    #\n\
    name: Mute\n\
    type: raw\n\
    frequency: 38000\n\
    duty_cycle: 0.330000\n\
    data: 9000 4500 560 1690 560\n\
    #\n\
    name: Power\n\
    type: parsed\n\
    protocol: Samsung32\n\
    address: 07 00 00 00\n\
    command: 02 00 00 00\n";
/// The second one is a Samsung32 that nobody decoded yet.
const SIGNALS: &str = "\
    Filetype: IR signals file\n\
    Version: 1\n\
    #\n\
    name: Known\n\
    type: parsed\n\
    protocol: NEC\n\
    address: 04 00 00 00\n\
    command: 08 00 00 00\n\
    #\n\
    name: Pulses\n\
    type: raw\n\
    frequency: 38000\n\
    duty_cycle: 0.330000\n\
    data: 4500 4500 550 1650 550 1650 550 1650 550 550 550 550 550 550 550 550 550 550 550 1650 550 \
    1650 550 1650 550 550 550 550 550 550 550 550 550 550 550 550 550 1650 550 550 550 550 550 550 550 \
    550 550 550 550 550 550 1650 550 550 550 1650 550 1650 550 1650 550 1650 550 1650 550 1650 550 \
    50000 550\n\
    #\n\
    name: Noise\n\
    type: raw\n\
    frequency: 38000\n\
    duty_cycle: 0.330000\n\
    data: 100 200 100\n";
/// The first one is a NEC with its repeat, the third one has a carrier that nobody sends, and the address of the fourth one
/// is more than a NEC can say.
const LIBRARY: &str = "\
    Filetype: IR library file\n\
    Version: 1\n\
    #\n\
    # Model: Of nobody\n\
    #\n\
    name: Power\n\
    type: raw\n\
    frequency: 38000\n\
    duty_cycle: 0.330000\n\
    data: 9000 4500 560 560 560 560 560 1690 560 560 560 560 560 560 560 560 560 560 560 1690 560 1690 560 560 \
    560 1690 560 1690 560 1690 560 1690 560 1690 560 560 560 560 560 560 560 1690 560 560 560 560 560 560 560 \
    560 560 1690 560 1690 560 1690 560 560 560 1690 560 1690 560 1690 560 1690 560 40000 9000 2250 560\n\
    #\n\
    name: Mute\n\
    type: parsed\n\
    protocol: Samsung32\n\
    address: 07 00 00 00\n\
    command: 02 00 00 00\n\
    #\n\
    name: Slow\n\
    type: raw\n\
    frequency: 5000\n\
    duty_cycle: 0.330000\n\
    data: 100 200 100\n\
    #\n\
    name: Broken\n\
    type: parsed\n\
    protocol: NEC\n\
    address: 04 01 00 00\n\
    command: 08 00 00 00\n\
    #\n\
    name: Later\n\
    type: parsed\n\
    protocol: NEC\n\
    address: 04 00 00 00\n\
    command: 08 00 00 00\n";
/// The registers are those of the example in the documents of the format.
const CUSTOM: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetCustom\n\
    Custom_preset_module: CC1101\n\
    Custom_preset_data: 02 0D 0B 06 08 32 07 04 14 00 13 00 12 30 11 32 10 17 18 18 19 18 1D 91 1C 00 1B 07 20 \
    FB 22 11 21 B6 00 00 00 C0 00 00 00 00 00 00\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n";
const SUB_VERSION: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 2\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n";
const SUB_NO_FREQUENCY: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Preset: FuriHalSubGhzPresetOok650Async\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n";
const SUB_FREQUENCY: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 100000000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n";
const SUB_NO_PRESET: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n";
const SUB_PRESET: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433420000\n\
    Preset: Mine\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n";
const SUB_SIZE: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetCustom\n\
    Custom_preset_module: CC1101\n\
    Custom_preset_data: 02 0D 0B 06 08 32 07 04 14 00 13 00 12 30 11 32 10 17 18 18 19 18 1D 91 1C 00 1B 07 20 \
    FB 22 11 21 B6 00 00 00 C0 00 00 00 00 00\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n";
const SUB_DATA: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetCustom\n\
    Custom_preset_module: CC1101\n\
    Custom_preset_data: 02 0D 0B 06 08 32 07 04 14 00 13 00 12 30 11 32 10 17 18 18 19 18 1D 91 1C 00 1B 07 20 \
    FB 22 11 21 B6 00 00 00 C0 00 00 00 00 00 GG\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n";
const SUB_NO_PROTOCOL: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n";
const SUB_NO_KEY: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    TE: 403\n";
const KEY: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n\
    Protocol: Princeton\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n\
    Repeat: 7\n";
const UNKNOWN: &str = "\
    Filetype: Flipper SubGhz Key File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n\
    Protocol: Nobody\n\
    Bit: 24\n\
    Key: 00 00 00 00 00 74 BA DE\n\
    TE: 403\n\
    Repeat: 7\n";
const PULSES: &str = "\
    Filetype: Flipper SubGhz RAW File\n\
    Version: 1\n\
    Frequency: 433920000\n\
    Preset: FuriHalSubGhzPresetOok650Async\n\
    Protocol: RAW\n\
    RAW_Data: 400 -800 1234\n";
/// See `tar_archive_unpack_to` there.
const ARCHIVE: &str = "\
    dir/\n\
    dir/one\n\
    the other\n";
const BROKEN: &str = "\
    one\n\
    !\n";
/// Pulses of a tag that `protocol_dict_decoders_feed` there knows, and of none. All of the bytes are letters too.
const TAG: &str = "RIFL\x01\0\0\0\0\0\0G\0\0\0?@\0\0\0\x0a\0\0\x002x<}Fddx2d";
const NO_TAG: &str = "RIFL\x01\0\0\0\0\0\0G\0\0\0?@\0\0\0\x04\0\0\x002x<<";

const FILES: Typed = &[
    ("how to use it", &["storage\r", "storage none /ext\r"]),
    ("the space", &["storage info /ext\r", "storage info /int\r"]),
    ("the space of what is not there", &["storage info /any\r", "storage info /else\r"]),
    (
        "what is in a folder",
        &[
            "storage list /\r",
            "storage list /ext/dir\r",
            "storage list /ext/empty\r",
            "storage list /ext/none\r",
            "storage list /ext/keep.txt\r",
            "storage list\r",
            "storage list /else\r",
        ],
    ),
    ("names in other languages", &["storage list /ext\r"]),
    ("all that is below", &["storage tree /ext/dir\r", "storage tree /ext/empty\r", "storage tree /ext/none\r"]),
    (
        "what a path is",
        &[
            "storage stat /\r",
            "storage stat /ext\r",
            "storage stat /ext/dir\r",
            "storage stat /ext/keep.txt\r",
            "storage stat /ext/none\r",
            "storage stat /ext/none/none\r",
            "storage stat\r",
            "storage stat \"/ext/keep.txt\"\r",
        ],
    ),
    (
        "a text",
        &[
            "storage write /ext/new.txt\r",
            "one\rtwo",
            "\x03",
            "storage read /ext/new.txt\r",
            "storage md5 /ext/new.txt\r",
            "storage stat /ext/new.txt\r",
        ],
    ),
    ("a text that is not typed", &["storage write /ext/new.txt\r", "\x03"]),
    ("a text that has no place", &["storage write /ext/none/new.txt\r", "one\x03", "storage stat /ext/none\r"]),
    (
        "a text after a text",
        &[
            "storage write /ext/last.txt\r",
            "more\x03",
            "storage stat /ext/last.txt\r",
            "storage write /ext/dir\r",
            "x\x03",
        ],
    ),
    (
        "bytes",
        &[
            "storage write_chunk /ext/new.bin 6\r",
            "\x03\x00\r\nab",
            "storage read_chunks /ext/new.bin 4\r",
            "y",
            "y",
            "storage write_chunk /ext/new.bin 2\r",
            "cd",
            "storage read_chunks /ext/new.bin 8\r",
            "y",
            "storage write_chunk /ext/none/new.bin 2\r",
            "storage write_chunk /ext/new.bin\r",
            "storage read_chunks /ext/none 4\r",
            "storage read_chunks /ext/new.bin 0\r",
        ],
    ),
    (
        "what is not there",
        &[
            "storage read /ext/none\r",
            "storage md5 /ext/none\r",
            "storage remove /ext/none\r",
            "storage copy /ext/none /ext/two\r",
            "storage rename /ext/none /ext/two\r",
            "storage read /ext/dir\r",
            "storage md5 /ext/dir\r",
        ],
    ),
    (
        "copies and moves",
        &[
            "storage copy /ext/keep.txt /ext/copy.txt\r",
            "storage md5 /ext/copy.txt\r",
            "storage md5 /ext/keep.txt\r",
            "storage copy /ext/keep.txt /ext/copy.txt\r",
            "storage rename /ext/copy.txt /ext/moved.txt\r",
            "storage stat /ext/copy.txt\r",
            "storage stat /ext/moved.txt\r",
            "storage rename /ext/moved.txt /ext/last.txt\r",
            "storage copy /ext/dir /ext/dir2\r",
            "storage list /ext/dir2\r",
            "storage copy /ext/keep.txt\r",
        ],
    ),
    (
        "folders",
        &[
            "storage mkdir /ext/new\r",
            "storage mkdir /ext/new\r",
            "storage mkdir /ext/none/new\r",
            "storage remove /ext/new\r",
            "storage remove /ext/dir\r",
            "storage mkdir\r",
            "storage remove\r",
        ],
    ),
    (
        "folders are put together",
        &[
            "storage migrate /ext/dir /ext/empty\r",
            "storage list /ext/empty\r",
            "storage copy /ext/keep.txt /ext/empty/one.txt\r",
            "storage mkdir /ext/more\r",
            "storage copy /ext/last.txt /ext/more/one.txt\r",
            "storage migrate /ext/more /ext/empty\r",
            "storage tree /ext/empty\r",
            "storage migrate /ext/none /ext/empty\r",
        ],
    ),
    ("the time of a change", &["storage timestamp /ext\r", "storage timestamp /ext/keep.txt\r"]),
    ("a card made new", &["storage format /ext\r", "n", "storage format /int\r"]),
];

fn ask(command_id: u32, content: Content) -> Main {
    Main { command_id, content: Some(content), ..Main::default() }
}

fn write(command_id: u32, path: &str, data: &[u8], has_next: bool) -> Main {
    let file = storage::File { data: data.into(), ..Default::default() };
    let request = storage::WriteRequest { path: path.into(), file: Some(file) };
    Main { has_next, ..ask(command_id, Content::StorageWriteRequest(request)) }
}

fn stat(path: &str) -> Content {
    Content::StorageStatRequest(storage::StatRequest { path: path.into() })
}

fn read(path: &str) -> Content {
    Content::StorageReadRequest(storage::ReadRequest { path: path.into() })
}

fn list(path: &str, include_md5: bool, filter_max_size: u32) -> Content {
    Content::StorageListRequest(storage::ListRequest { path: path.into(), include_md5, filter_max_size })
}

fn md5(path: &str) -> Content {
    Content::StorageMd5sumRequest(storage::Md5sumRequest { path: path.into() })
}

fn make_folder(path: &str) -> Content {
    Content::StorageMkdirRequest(storage::MkdirRequest { path: path.into() })
}

fn delete(path: &str, recursive: bool) -> Content {
    Content::StorageDeleteRequest(storage::DeleteRequest { path: path.into(), recursive })
}

fn rename(old: &str, new: &str) -> Content {
    Content::StorageRenameRequest(storage::RenameRequest { old_path: old.into(), new_path: new.into() })
}

fn info(path: &str) -> Content {
    Content::StorageInfoRequest(storage::InfoRequest { path: path.into() })
}

fn timestamp(path: &str) -> Content {
    Content::StorageTimestampRequest(storage::TimestampRequest { path: path.into() })
}

fn property(key: &str) -> Content {
    Content::PropertyGetRequest(property::GetRequest { key: key.into() })
}

fn set_clock(month: u32) -> Content {
    let at = system::DateTime { hour: 3, minute: 4, second: 5, day: 2, month, year: 2027, weekday: 6 };
    Content::SystemSetDatetimeRequest(system::SetDateTimeRequest { datetime: Some(at) })
}

fn framed(messages: &[Main]) -> Vec<u8> {
    messages.iter().flat_map(Main::encode_length_delimited_to_vec).collect()
}

fn messages() -> Vec<(&'static str, Vec<Vec<u8>>)> {
    let each = |contents: Vec<Content>| -> Vec<Vec<u8>> {
        contents.into_iter().zip(1..).map(|(content, id)| framed(&[ask(id, content)])).collect()
    };
    let get_clock = || Content::SystemGetDatetimeRequest(system::GetDateTimeRequest {});
    let restart = |mode| Content::SystemRebootRequest(system::RebootRequest { mode });
    let ping = |data: &[u8]| Content::SystemPingRequest(system::PingRequest { data: data.into() });
    let stop = || Content::StopSession(StopSession {});
    let part: Vec<u8> = (0..512u32).map(|number| (number % 251) as u8).collect();
    vec![
        ("ping", each(vec![ping(b""), ping(b"\x01\x02\x03"), ping(&[7; 600])])),
        (
            "a ping that says more follows",
            vec![framed(&[Main { has_next: true, ..ask(1, ping(b"one")) }]), framed(&[ask(1, ping(b"two"))])],
        ),
        ("version", each(vec![Content::SystemProtobufVersionRequest(system::ProtobufVersionRequest {})])),
        ("what it is", each(vec![Content::SystemDeviceInfoRequest(system::DeviceInfoRequest {})])),
        ("its power", each(vec![Content::SystemPowerInfoRequest(system::PowerInfoRequest {})])),
        (
            "properties",
            each(vec![
                property("devinfo.hardware"),
                property("devinfo.hardware.uid"),
                property("pwrinfo"),
                property("pwrinfo.battery.voltage"),
                property("else"),
                property("devinfo.none"),
                property("pwrdebug"),
            ]),
        ),
        ("the clock", each(vec![get_clock(), set_clock(1), get_clock()])),
        ("the space", each(vec![info("/ext"), info("/else")])),
        ("the space of the old internal memory", each(vec![info("/int")])),
        (
            "what a path is",
            each(vec![
                stat("/ext/keep.txt"),
                stat("/ext/dir"),
                stat("/ext/none"),
                stat("/ext/none/none"),
                stat("/ext"),
                stat("/"),
            ]),
        ),
        (
            "what is in a folder",
            each(vec![
                list("/", false, 0),
                list("/ext/dir", false, 0),
                list("/ext/dir", true, 0),
                list("/ext/dir", false, 100),
                list("/ext/empty", false, 0),
                list("/ext/none", false, 0),
                list("/ext/keep.txt", false, 0),
            ]),
        ),
        ("names in other languages", each(vec![list("/ext", false, 0)])),
        (
            "a file is read",
            each(vec![
                read("/ext/last.txt"),
                read("/ext/nothing"),
                read("/ext/a remote with a long name.ir"),
                read("/ext/none"),
                read("/ext/dir"),
            ]),
        ),
        (
            "what a file adds up to",
            each(vec![md5("/ext/keep.txt"), md5("/ext/nothing"), md5("/ext/none"), md5("/ext/dir")]),
        ),
        (
            "a file is written",
            vec![
                framed(&[write(1, "/ext/new.bin", b"short", false)]),
                framed(&[ask(2, read("/ext/new.bin"))]),
                framed(&[write(3, "/ext/new.bin", &part, true)]),
                framed(&[write(3, "/ext/new.bin", &part, true), write(3, "/ext/new.bin", b"end", false)]),
                framed(&[ask(4, md5("/ext/new.bin"))]),
                framed(&[ask(5, stat("/ext/new.bin"))]),
                framed(&[write(6, "/ext/new.bin", b"", false)]),
                framed(&[ask(7, stat("/ext/new.bin"))]),
            ],
        ),
        (
            "a file is written where it cannot be",
            vec![
                framed(&[write(1, "/ext/none/new.bin", b"one", false)]),
                framed(&[ask(2, ping(b""))]),
                framed(&[write(3, "/ext/dir", b"one", false)]),
                framed(&[ask(4, stat("/ext/dir"))]),
            ],
        ),
        (
            "the parts after an error",
            vec![
                framed(&[write(1, "/ext/none/new.bin", b"one", true)]),
                framed(&[write(1, "/ext/none/new.bin", b"two", true)]),
                framed(&[write(1, "/ext/none/new.bin", b"three", false)]),
                framed(&[ask(2, ping(b""))]),
            ],
        ),
        (
            "something else is asked while a file is written",
            vec![
                framed(&[write(1, "/ext/new.bin", b"one", true)]),
                framed(&[ask(2, ping(b""))]),
                framed(&[ask(3, ping(b""))]),
            ],
        ),
        (
            "another request for the files ends an upload",
            vec![
                framed(&[write(1, "/ext/new.bin", b"one", true)]),
                framed(&[ask(2, stat("/ext/keep.txt"))]),
                framed(&[write(3, "/ext/new.bin", b"one", true)]),
                framed(&[write(4, "/ext/other.bin", b"two", false)]),
                framed(&[ask(5, read("/ext/other.bin"))]),
            ],
        ),
        (
            "a file with nothing in it",
            vec![
                framed(&[write(1, "/ext/new.bin", b"", false)]),
                framed(&[ask(2, stat("/ext/new.bin")), ask(3, md5("/ext/new.bin"))]),
            ],
        ),
        (
            "folders",
            each(vec![
                make_folder("/ext/new"),
                make_folder("/ext/new"),
                make_folder("/ext/none/new"),
                delete("/ext/new", false),
                delete("/ext/new", false),
                delete("/ext/dir", false),
                delete("/ext/dir", true),
                stat("/ext/dir"),
                delete("/ext/none", true),
                delete("/ext/keep.txt", false),
                stat("/ext/keep.txt"),
            ]),
        ),
        (
            "files are moved",
            each(vec![
                rename("/ext/keep.txt", "/ext/moved.txt"),
                stat("/ext/keep.txt"),
                stat("/ext/moved.txt"),
                rename("/ext/none", "/ext/moved.txt"),
                rename("/ext/moved.txt", "/ext/none/x"),
                rename("/ext/dir", "/ext/dir2"),
                stat("/ext/dir2"),
                rename("/ext/moved.txt", "/ext/last.txt"),
                stat("/ext/last.txt"),
            ]),
        ),
        ("the time of a change", each(vec![timestamp("/ext"), timestamp("/else")])),
        ("a restart that is not one", each(vec![restart(5), ping(b"")])),
        ("it starts again", each(vec![restart(0)])),
        ("it starts again for a computer to write it", each(vec![restart(1)])),
        ("several at once", vec![framed(&[ask(1, ping(b"a")), ask(2, ping(b"b")), ask(3, stat("/ext/keep.txt"))])]),
        ("nothing is asked", vec![framed(&[Main { command_id: 5, ..Main::default() }])]),
        (
            "an answer is sent as a question",
            vec![
                framed(&[ask(1, Content::GuiScreenFrame(Default::default()))]),
                framed(&[ask(2, Content::StorageStatResponse(Default::default()))]),
                framed(&[ask(3, ping(b""))]),
            ],
        ),
        ("the end", vec![framed(&[ask(1, stop())])]),
        ("bytes that are no message", vec![b"\x05\xff\xff\xff\xff\xff".to_vec()]),
    ]
}
