// SPDX-License-Identifier: GPL-3.0-only

//! The dialogs that were recorded there.

use oxiflipper_golden::{Case, quote, unquote};

use crate::{
    bench::Bench,
    buzzer::what_sounded,
    contacts,
    infrared::{hears_a_remote, what_went_out},
    nfc, pins, rfid, subghz,
};

/// Where we chose another answer, and why.
const WE_CHOSE: &[(&str, &str, &str, &str)] = &[
    // Those that people look for first come first.
    ("the signals of a remote", "ir universal list tv\r", "\tMute\r\n\tPower\r\n", "\tPower\r\n\tMute\r\n"),
    // The tags of the recording are made up. There is a blank for this one.
    ("tags are written", "rfid write Viking 12345678\r", "This protocol cannot be written.", "Written!"),
    // The bus gives them in the order of their bits, and the recording has made it up.
    (
        "the 1-Wire bus",
        "onewire search\r",
        "Found: 0111223344556693\r\nFound: 28FF641E8216030A\r\n",
        "Found: 28FF641E8216030A\r\nFound: 0111223344556693\r\n",
    ),
    // The key of the recording has a wrong check, which is a bad contact here until it is held better.
    ("keys for the contacts", "ikey read\r", "Dallas 0111223344556693", "Dallas 0111223344556675"),
    // What cannot be saved says why. It is no file of the wrong kind.
    (
        "pulses of a tag",
        "rfid raw_read ask /ext/bad.raw\r",
        "File is not RFID raw file\r\n",
        "\r\nIt did not work: it is not there\r\n",
    ),
    // There it plays nothing, and goes on until it is stopped.
    (
        "pulses of a tag",
        "rfid raw_emulate /ext/keep.txt\r",
        "/ext/keep.txt\r\n",
        "/ext/keep.txt\r\nFile is not RFID raw file\r\n\r\n>: ",
    ),
    // The four waves of the recording are not those of a tag, and the last one has no byte missing that makes it another.
    ("pulses of a tag are looked at", "rfid raw_analyze /ext/tag.ask.raw\r", TAG_THERE, TAG_HERE),
    // A Princeton also says its serial and its button, which the recording left out.
    ("remotes are heard", "subghz rx\r", "Te:403us\r\n", REST),
    ("remotes are heard", "subghz rx 433920000 0\r", "Te:403us\r\n", REST),
    ("remotes are heard", "subghz rx 433920000 1\r", "Te:403us\r\n", REST),
    // Three times of it are over in 153 ms, and three pulses at once.
    ("a file is sent", "subghz tx_from_file /ext/key.sub 3 0\r", "..", "."),
    ("a file is sent", "subghz tx_from_file /ext/pulses.sub 1 1\r", "..", "."),
    // Three pulses are no remote.
    ("a file with pulses is decoded", "subghz decode_raw /ext/pulses.sub\r", FOUND_THERE, FOUND_HERE),
    // It never writes over a file.
    ("keys for the radio are encrypted", ENCRYPT_RAW, "\r\n\r\n>: ", "\r\nFailed to save Keystore\r\n>: "),
    // That is the first thing it looks at.
    ("keys for the radio are encrypted", ENCRYPT_BAD, "load Keystore", "save Keystore"),
    // Ctrl+C came with the last one.
    ("only a wave", "\x03", "RSSI: -63.5dbm\r", ""),
    // The recording ends before the last text is out.
    ("others are in the chat", "\x03", "\r\n", "\r\n\r\nExit chat\r\n\r\n>: "),
    // It names what is wrong, and not what comes after it.
    ("a note that is not there", "buzzer note x9 50\r", "option -- 50", "option -- x9 50"),
    ("a note that is not there", "buzzer note a4 x\r", "option -- ", "option -- x"),
    // There the two values change places.
    ("a pin with a wrong mode", "gpio mode PA7 2\r", IN_OUT_THERE, IN_OUT_HERE),
    ("a pin with a wrong mode", "gpio mode PA7\r", IN_OUT_THERE, IN_OUT_HERE),
    // There it says that all went well, and leaves out what comes from the wrong one on.
    ("a library with a repeat and a signal that is none", "ir decode /ext/library.ir\r", ALL_WELL, INVALID),
    (
        "a library with a repeat and a signal that is none",
        "ir decode /ext/library.ir /ext/found.ir\r",
        ALL_WELL,
        INVALID,
    ),
    ("pulses come faster than they are read", "subghz rx 434420000 0\r", "Te:403us\r\n", REST),
    ("a file with a modulation of its own is sent", "subghz tx_from_file /ext/custom.sub 3 0\r", "..", "."),
    // Nothing is sent with a modulation that nobody knows. There it goes out with whatever the chip had before.
    ("a file that cannot be sent", "subghz tx_from_file /ext/preset.sub 1 0\r", PRESET_THERE, PRESET_HERE),
    // The number is only for whoever has the source.
    ("a file that cannot be sent", "subghz tx_from_file /ext/no_key.sub 1 0\r", " -10\r\n", "\r\n"),
    // Each has a line of its own.
    ("all that an Ultralight card says", "mfu info\r", "grantedAccess write", "granted\r\nAccess write"),
    // This chip does not say it.
    ("all that an Ultralight card says", "mfu info\r", "\r\nTearing [2]: [BD] (ok)", ""),
    // There the first wave comes once more at the end of a file.
    ("pulses of a tag are looked at", "rfid raw_analyze /ext/none.ask.raw\r", NONE_THERE, NONE_HERE),
];

/// The radio of the recording is made up, and is 43 Hz beside each frequency. The chip moves in steps.
const REAL: [(&str, &str); 3] = [("433919957", "433919830"), ("314999957", "314999664"), ("434419957", "434419708")];

const ALL_WELL: &str = "File successfully decoded.\r\n";
const INVALID: &str = "Invalid signal: \"Broken\", number 4 of the file\r\n";
const PRESET_THERE: &str = "unknown presetListening at \x1b[0;33m/ext/preset.sub\x1b[0m. Frequency=433420000, \
    Protocol=Princeton\r\n\r\nPress CTRL+C to stop\r\n\r\n..\r\n";
const PRESET_HERE: &str = "\x1b[0;31munknown preset\x1b[0m\r\n\r\n";
const IN_OUT_THERE: &str = "1 for input or 0 for output";
const IN_OUT_HERE: &str = "1 for output or 0 for input";
const REST: &str = "Sn:74BAD\r\nBtn:E\r\nTe:403us\r\nGT:Te*30\r\n";
const FOUND_THERE: &str = "Princeton 24bit\r\nKey:0x0074BADE\r\nTe:403us\r\n\r\nPackets received \x1b[0;32m1";
const FOUND_HERE: &str = "\r\nPackets received \x1b[0;32m0";
const ENCRYPT_BAD: &str = "subghz encrypt_keeloq /ext/bad /ext/b 000102030405060708090a0b0c0d0e0f\r";
const ENCRYPT_RAW: &str = "subghz encrypt_raw /ext/a /ext/b 000102030405060708090a0b0c0d0e0f\r";

const TAG_THERE: &str = "[100 20]         <FOUND EM4100>\r\n   Frequency: 32768.000000\r\n  Duty Cycle: 0.500000\r\n       \
    Warns: 0\r\n   Pulse sum: 280\r\nDuration sum: 465\r\n     Average: 0.602151\r\n    Protocol: EM4100 [12 34 56 \
    78 9A]\r\nFC: 086 Card: 30874 CL:64\nDEZ 8: 05666970\nDEZ 10: 0878082202\r\n";
const TAG_HERE: &str = "[100 20]        \r\n[50 100]        [50 50]         \r\n   Frequency: 32768.000000\r\n  \
    Duty Cycle: 0.500000\r\n       Warns: 0\r\n   Pulse sum: 330\r\nDuration sum: 565\r\n     Average: 0.584071\r\n    \
    Protocol: not found\r\n";
const NONE_THERE: &str = "\r\n[50 120]        [50 70]         \r\n   Frequency: 32768.000000\r\n  Duty Cycle: \
    0.500000\r\n       Warns: 0\r\n   Pulse sum: 160\r\nDuration sum: 300\r\n     Average: 0.533333\r\n";
const NONE_HERE: &str = "\r\n   Frequency: 32768.000000\r\n  Duty Cycle: 0.500000\r\n       Warns: 0\r\n   \
    Pulse sum: 110\r\nDuration sum: 180\r\n     Average: 0.611111\r\n";

/// What the recording says that was asked for, and that leaves nothing to see here: the files have a test of their own,
/// and the blank that did not take a tag is as it was.
const ONLY_ASKED: &[&str] = &[
    "read pulses Ask /ext/a.raw",
    "read pulses Psk /ext/a.raw",
    "read pulses Ask /ext/bad.raw",
    "read pulses Ask /ext/slow.raw",
    "send pulses /ext/keep.txt",
    "read pulses Ask /ext/a b.raw",
    "FiveVolts true",
    "FiveVolts false",
    "tag 1234567890abcdef12",
    // This one is not written, for this one there is no blank, and this one no reader takes.
    "key 01bb223344556693",
    "key 01aa223344556693",
    "key 12345678",
    "Debug true",
    // The file that comes of it has a test in the area.
    "read keys /ext/a",
    "read keys /ext/bad",
    "write keys /ext/b",
    "write keys /ext/bad",
    "encrypt /ext/a /ext/b",
    "encrypt /ext/bad /ext/b",
    "iv 000102030405060708090a0b0c0d0e0f",
    // It has a test of its own.
    "vibrate once",
    // The one with a modulation that nobody knows.
    "send Inside 433420000 74bade 403 1",
    "send pulses /ext/slow.raw",
];

/// The cases of the areas that have a job here.
const CASES: &[&str] = &[
    "light is seen and sent",
    "remotes for many devices",
    "the signals of a remote",
    "signals get a protocol",
    "other names for the same",
    "the 1-Wire bus",
    "keys for the contacts",
    "remotes are heard",
    "pulses on a wrong frequency",
    "a remote is sent",
    "a file is sent",
    "a file with pulses is decoded",
    "only a wave",
    "keys for the radio are encrypted",
    "others are in the chat",
    "a chat where nobody may send",
    "tags are read",
    "tags are written",
    "pulses of a tag",
    "pulses of a tag are looked at",
    "the pins of a person",
    "pins that are not there",
    "a pin with a wrong mode",
    "pins that can break something",
    "chips on the bus",
    "all that an Ultralight card says",
    "sounds",
    "a note that is not there",
    "a library with a repeat and a signal that is none",
    "words that are longer than a command of infrared",
    "pulses come faster than they are read",
    "a chat where the radio does not start",
    "a file with a modulation of its own is sent",
    "a file that cannot be sent",
    "a recording of a tag that is read too slowly",
    "keys of the other types",
];

fn play(case: &Case, differ: &mut Vec<String>) {
    let mut bench = Bench::new();
    let mut here = Vec::new();
    let mut is_over = true;
    let mut radio_did = (0, 0);
    let mut pins_were = Vec::new();
    let mut dialog = case.all("send").zip(case.all("said"));
    while let Some((sent, said)) = dialog.next() {
        let (sent, mut there) = (unquote(sent), String::from_utf8(unquote(said)).expect("text"));
        let line = String::from_utf8_lossy(&sent).into_owned();
        // The files get on the card without the command line, which has tests of its own.
        if let Some(path) = line.strip_prefix("storage write_chunk /ext/") {
            let (content, _) = dialog.next().expect("the content");
            bench.put(path.split(' ').next().expect("a path"), &unquote(content));
            continue;
        }
        if line == "\x03" && is_over {
            continue;
        }
        if let Some(path) = line.strip_prefix("storage read /ext/") {
            let file = bench.room.device.card.file(path.trim_end()).expect("it was written");
            let head = format!("{line}\nSize: {}\r\n", file.len());
            let seen = head + &String::from_utf8(file).expect("text") + "\r\n\r\n>: ";
            if seen != there {
                differ.push(format!("{}: {line}\n  there {there}\n  here  {seen}", case.name()));
            }
            continue;
        }
        rfid::is_near(&mut bench, &line);
        contacts::is_near(&bench, &line);
        subghz::is_near(&mut bench, &line);
        nfc::is_near(&bench, &line);
        pins::is_near(&mut bench, &line);
        if line.starts_with("storage ") || line.starts_with("sysctl ") {
            continue;
        }
        bench.send(&sent);
        hears_a_remote(&mut bench, &line);
        rfid::goes_on(&mut bench, &line);
        subghz::others_do(&mut bench, &line);
        bench.wait(1_000);
        here.extend(rfid::what_happened(&bench, &line));
        here.extend(contacts::what_happened(&bench, &line));
        here.extend(subghz::what_happened(&bench, &line, &mut radio_did));
        here.extend(pins::what_happened(&bench, &mut pins_were));
        for (old, new) in REAL {
            there = there.replace(old, new);
        }
        for (_, _, old, new) in WE_CHOSE.iter().filter(|choice| (choice.0, choice.1) == (case.name(), &line)) {
            there = there.replace(old, new);
        }
        let seen = bench.says();
        is_over = seen.ends_with(">: ");
        if seen != there {
            let (there, seen) = (quote(there.as_bytes()), quote(seen.as_bytes()));
            differ.push(format!("{}: {line}\n  there {there}\n  here  {seen}", case.name()));
        }
    }
    let mut there: Vec<&str> = Vec::new();
    for did in case.all("did") {
        let is_seen = !ONLY_ASKED.contains(&did);
        if is_seen {
            there.push(did);
        } else if did.starts_with("tag ") || did.starts_with("key ") {
            // What was to be done with it stands before it.
            there.pop();
        }
    }
    here.extend(what_went_out(&bench));
    here.extend(what_sounded(&bench));
    if here != there {
        differ.push(format!("{}\n  there {there:?}\n  here  {here:?}", case.name()));
    }
}

#[test]
fn a_terminal_sees_what_it_saw_there() {
    let mut differ = Vec::new();
    let cases = oxiflipper_golden::open("console/areas").into_cases();
    for name in CASES {
        let case = cases.iter().find(|case| case.name().rsplit(": ").next() == Some(name)).expect("it was recorded");
        play(case, &mut differ);
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
