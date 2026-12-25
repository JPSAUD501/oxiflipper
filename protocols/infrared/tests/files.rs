// SPDX-License-Identifier: GPL-3.0-only

//! The `.ir` files, against what Momentum read in them and saved.

use oxiflipper_files::{Error, Fault, Header, Line, Piece, Writer, header, parts};
use oxiflipper_golden::{Case, pack_pulses, quote};
use oxiflipper_infrared::{Edit, Editor, File, KINDS, Message, Protocol, Signal, SignalReader, name};
use oxiflipper_signal::{Level, Pulse};

fn write<'a>(text: &mut String, lines: impl IntoIterator<Item = Line<'a>>) {
    let mut writer = Writer::new(lines);
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return,
            length => text.push_str(str::from_utf8(&piece[..length]).expect("it is ASCII or a whole name")),
        }
    }
}

#[derive(Default, PartialEq, Debug)]
struct Contents {
    /// As the golden files have them: what it is, and the pulses of a recording.
    signals: Vec<String>,
    errors: Vec<Error>,
    /// The same signals in a new file.
    saved: String,
}

fn read(text: &[u8]) -> Contents {
    let mut contents = Contents::default();
    let mut header = Header::new(KINDS);
    let mut lengths = [0; 2000];
    let mut reader = SignalReader::new(&mut lengths);
    let mut now = String::new();
    let done: Result<(), Error> = parts(text, |part| {
        if let Some((file, version)) = header.read(&part)? {
            let name = KINDS.iter().find(|kind| kind.kind == file).expect("it is one of them").name;
            write(&mut contents.saved, oxiflipper_files::header(name, version));
        }
        match reader.read(&part) {
            Ok(Some(signal)) => {
                contents.signals.extend(describe(&now, &signal));
                write(&mut contents.saved, signal.lines(&now));
            }
            Ok(None) => {}
            Err(error) => contents.errors.push(error),
        }
        if let Some(name) = name(&part) {
            now = name.to_owned();
        }
        Ok(())
    });
    contents.errors.extend(done.err());
    contents.errors.extend(reader.finish());
    contents
}

fn describe(name: &str, signal: &Signal<'_>) -> Vec<String> {
    let name = quote(name.as_bytes());
    match signal {
        Signal::Known(message) => {
            let protocol = message.protocol().name();
            vec![format!("{name} {protocol} 0x{:X} 0x{:X}", message.address(), message.command())]
        }
        Signal::Raw(raw) => {
            let mut pulses: Vec<i32> = Vec::new();
            for (at, length) in raw.lengths().iter().enumerate() {
                let level = if at.is_multiple_of(2) { Level::High } else { Level::Low };
                add(&mut pulses, Pulse::new(level, *length));
            }
            let duty = raw.carrier().duty as f32 / 1e6;
            vec![format!("{name} {} {duty}", raw.carrier().frequency), pack_pulses(&pulses)]
        }
    }
}

fn add(pulses: &mut Vec<i32>, pulse: Pulse) {
    let length = pulse.length() as i32;
    let signed = if pulse.level() == Level::High { length } else { -length };
    match pulses.last_mut() {
        _ if signed == 0 => {}
        Some(last) if last.signum() == signed.signum() => *last += signed,
        _ => pulses.push(signed),
    }
}

/// What Momentum reads in another way than we do, on purpose: it reads halfway, takes fields from the next signal, or
/// gives up on a file at the first signal that is wrong.
fn ours(case: &Case) -> Option<(&'static [&'static str], Error)> {
    const A: &str = "\"A\" NEC 0x4 0x8";
    const B: &str = "\"B\" RC5 0x1 0x2";
    let (signals, line, fault): (&[&str], _, _) = match case.name() {
        "empty file" => (&[], 1, Fault::Missing("type")),
        "a type that nobody knows" => (&[B], 5, Fault::Unknown),
        "a protocol that nobody knows" | "a protocol in lower case" => (&[B], 6, Fault::Unknown),
        "an address too large for NEC" | "a command too large for RC5" => (&[B], 8, Fault::OutOfRange),
        "an address of three bytes" => (&[B], 7, Fault::TooFew),
        "an address of five bytes" => (&[B], 7, Fault::TooMany),
        "no command" => (&[B], 7, Fault::Missing("command")),
        "a duty cycle that is not a number" => (&[B], 7, Fault::NotNumber),
        "a duty cycle that is nan" => (&["\"A\" 38000 0.33", "100 -200 300", B], 0, Fault::Unknown),
        "a negative timing" => (&[B], 8, Fault::NotNumber),
        "a timing larger than 32 bits" => (&[B], 8, Fault::OutOfRange),
        "no timings" => (&[B], 8, Fault::TooFew),
        "one timing too many" => (&[B], 8, Fault::TooMany),
        "the fields in another order" => (&[A], 0, Fault::Unknown),
        "a name that is empty" => (&["\"\" NEC 0x4 0x8", B], 0, Fault::Unknown),
        _ => return None,
    };
    Some((signals, Error { line, fault }))
}

#[test]
fn a_file_is_read_and_saved_as_upstream_does_it() {
    for case in oxiflipper_golden::open("infrared/files").cases() {
        let contents = read(&case.quoted("file"));
        match ours(case) {
            _ if case.name() == "empty file" => assert_eq!(contents, Contents::default()),
            Some((signals, error)) => {
                assert_eq!(contents.signals, signals, "{}", case.name());
                let errors = if error.line == 0 { vec![] } else { vec![error] };
                assert_eq!(contents.errors, errors, "{}", case.name());
            }
            None => {
                let signals: Vec<&str> = case
                    .fields()
                    .filter(|(key, _)| matches!(*key, "parsed" | "raw" | "pulses"))
                    .map(|(_, value)| value)
                    .collect();
                assert_eq!(contents.signals, signals, "{}", case.name());
                assert_eq!(contents.errors, [], "{}", case.name());
                assert_eq!(contents.saved.as_bytes(), case.quoted("saved"), "{}", case.name());
            }
        }
    }
}

#[test]
fn a_file_of_another_kind_is_not_read_as_a_remote() {
    let mut text = String::new();
    write(&mut text, header("IR tests file", 1));
    assert_eq!(read(text.as_bytes()).errors, [Error { line: 1, fault: Fault::OtherKind }]);
    let text = text.replace("tests", "library").replace('1', "2");
    assert_eq!(read(text.as_bytes()).errors, [Error { line: 2, fault: Fault::OtherVersion(2) }]);
    assert_eq!(KINDS[1].kind, File::Library);
}

/// A remote that a person wrote on by hand.
const OLD: &str = "Filetype: IR signals file\nVersion: 1\n# My TV\n#\nname: A\ntype: parsed\ncolor: red\n\
    protocol: NEC\naddress: 01 00 00 00\ncommand: 01 00 00 00\n# Sound\n# \nname: B\ntype: raw\n\
    frequency: 38000\nduty_cycle: 0.33\ndata: 1 2 3\nname: C\ntype: parsed\nprotocol: NEC\naddress: 01 00 00 00\n\
    command: 03 00 00 00";

fn edit(old: &str, edit: Edit<'_>) -> Option<String> {
    let mut editor = Editor::new(edit);
    let _: Result<(), Error> = parts(old.as_bytes(), |part| {
        editor.scan(&part);
        Ok(())
    });
    let mut new = String::new();
    for piece in editor.pieces()? {
        match piece {
            Piece::Old(range) => new.push_str(&old[range.start as usize..range.end as usize]),
            Piece::New(line) => write(&mut new, [line]),
        }
    }
    Some(new)
}

fn names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let _: Result<(), Error> = parts(text.as_bytes(), |part| {
        names.extend(name(&part).map(str::to_owned));
        Ok(())
    });
    names
}

#[test]
fn a_change_to_one_signal_leaves_the_rest_as_it_was() {
    let signal = Signal::Known(Message::new(Protocol::Rc6, 5, 0x1C).expect("it fits"));
    let new = "# \nname: New\ntype: parsed\nprotocol: RC6\naddress: 05 00 00 00\ncommand: 1C 00 00 00\n";
    let b = "# \nname: B\ntype: raw\nfrequency: 38000\nduty_cycle: 0.33\ndata: 1 2 3\n";
    let c = "name: C\n";

    let insert = |at| edit(OLD, Edit::Insert { at, name: "New", signal });
    assert_eq!(insert(1), Some(OLD.replace(b, &format!("{new}{b}"))));
    assert_eq!(insert(2), Some(OLD.replace(c, &format!("{new}{c}"))));
    assert_eq!(insert(9), Some(format!("{OLD}\n{new}")));

    assert_eq!(edit(OLD, Edit::Rename { at: 1, name: "Mute" }), Some(OLD.replace("name: B", "name: Mute")));
    assert_eq!(edit(OLD, Edit::Delete { at: 1 }), Some(OLD.replace(b, "")));
    assert_eq!(edit(OLD, Edit::Delete { at: 3 }), None);
}

#[test]
fn a_signal_moves_to_where_it_is_wanted() {
    for (from, to, expected) in [
        (0, 2, ["B", "C", "A"]),
        (0, 1, ["B", "A", "C"]),
        (1, 1, ["A", "B", "C"]),
        (2, 0, ["C", "A", "B"]),
        (1, 9, ["A", "C", "B"]),
    ] {
        let new = edit(OLD, Edit::Move { from, to }).expect("the signal is there");
        assert_eq!(names(&new), expected);
        let contents = read(new.as_bytes());
        assert_eq!((contents.signals.len(), contents.errors), (4, vec![]));

        // No line is lost, and none is new.
        let sorted = |text: &str| {
            let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
            lines.sort();
            lines
        };
        assert_eq!(sorted(&new), sorted(OLD));
    }
}
