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
    let text = |card, sent: &[&str]| {
        let sent: Vec<Vec<u8>> = sent.iter().map(|text| text.as_bytes().to_vec()).collect();
        (card, sent)
    };
    for (file, dialogs) in [("shell", shell.collect::<Vec<_>>()), ("device", device.collect())] {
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
        &["l\t", "\x1b[B", "\x1b[C", "\x1b[D", "\x1b[A", "\x1b", "\t", "o", "\x7f\t", "\t", "\r", "\x03"],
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
