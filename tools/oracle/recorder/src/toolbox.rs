// SPDX-License-Identifier: GPL-3.0-only

//! What an app finds ready: sums, packed bytes, archives, numbers, colors, notes and names. All of it is made up here.

use oxiflipper_bundle::{archive, gzip};
use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{
    Book,
    chance::{Chance, how_many},
    packs::{from_hex, hex},
};

#[derive(Deserialize)]
struct Sums {
    md5: String,
    crc32: u32,
}

#[derive(Deserialize)]
struct Packed {
    file: String,
}

#[derive(Deserialize)]
struct Steps {
    steps: Vec<Stepped>,
}

#[derive(Deserialize)]
struct Stepped {
    done: bool,
    at: usize,
    bytes: Option<String>,
}

#[derive(Deserialize)]
struct Made {
    file: String,
}

#[derive(Deserialize)]
struct Read {
    count: i32,
    done: bool,
    entries: Vec<Entry>,
    files: Vec<Unpacked>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    folder: bool,
}

#[derive(Deserialize)]
struct Unpacked {
    bytes: Option<String>,
    one: Option<String>,
}

#[derive(Deserialize)]
struct Varint {
    plain: Option<String>,
    plain_length: Option<usize>,
    signed: Option<String>,
    signed_length: Option<usize>,
}

#[derive(Deserialize)]
struct Unpacks {
    length: usize,
    plain: u32,
    signed: i32,
}

#[derive(Deserialize)]
struct Without {
    count: usize,
    bytes: String,
}

#[derive(Deserialize)]
struct Color {
    h: u8,
    s: u8,
    v: u8,
    r: u8,
    g: u8,
    b: u8,
}

#[derive(Deserialize)]
struct Note {
    hertz: f64,
}

#[derive(Deserialize)]
struct Duration {
    milliseconds: Option<u32>,
}

#[derive(Deserialize)]
struct Quoted {
    word: Option<String>,
    rest: Option<String>,
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    book.write("toolbox/sums", sums(oracle));
    book.write("toolbox/packed", packed(oracle));
    book.write("toolbox/archives", archives(oracle));
    book.write("toolbox/varints", varints(oracle));
    book.write("toolbox/bits", bits(oracle));
    book.write("toolbox/colors", colors(oracle));
    book.write("toolbox/notes", notes(oracle));
    book.write("toolbox/words", words(oracle));
    book.write("toolbox/names", names(oracle));
}

fn ask<T: for<'a> Deserialize<'a>>(oracle: &mut Oracle, question: &str) -> T {
    oracle.ask(question).expect("it has no troubles")
}

/// Around the size of a block, and of the pieces in which Momentum reads.
fn sums(oracle: &mut Oracle) -> Vec<Case> {
    let mut chance = Chance::new(1);
    let mut cases = Vec::new();
    for size in [0, 1, 3, 55, 56, 63, 64, 65, 119, 120, 512, 513, 1000] {
        let bytes = chance.bytes(size);
        let sums: Sums = ask(oracle, &format!("toolbox sums {}", quote(&bytes)));
        let mut case = Case::new(format!("{size} bytes"));
        case.add("bytes", hex(&bytes));
        case.add("md5", sums.md5);
        case.add("crc32", format!("{:08x}", sums.crc32));
        cases.push(case);
    }
    cases
}

fn plain() -> [(&'static str, Vec<u8>); 4] {
    let mut chance = Chance::new(2);
    let noise = chance.bytes(300);
    let far = [noise.as_slice(), &noise[..60], &[b'x'; 40], &noise[250..]].concat();
    let text: String = (0..40).map(|at| format!("The gate {} opens at {}. ", at % 7, at * 13 % 24)).collect();
    [
        ("zeros first", [vec![0; 90], b"abcabcabcabcabc".to_vec()].concat()),
        ("text", text.into_bytes()),
        ("far", far),
        ("three bytes", b"abc".to_vec()),
    ]
}

/// What the packer made, without what comes before the stream.
fn stream(oracle: &mut Oracle, window: u8, ahead: u8, bytes: &[u8]) -> Option<Vec<u8>> {
    let packed: Packed = ask(oracle, &format!("toolbox squeeze {window} {ahead} {}", quote(bytes)));
    let file = from_hex(&packed.file);
    (file[0] == 1).then(|| file[4..].to_vec())
}

fn packed(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, bytes) in plain() {
        let mut files = Vec::new();
        for (window, ahead) in [(8, 4), (4, 3), (11, 4), (13, 6), (15, 14)] {
            if let Some(stream) = stream(oracle, window, ahead, &bytes) {
                files.push((format!("heatshrink {window} {ahead}"), stream));
            }
        }
        files.push(("gzip".to_owned(), gzip(&bytes)));
        for (packing, file) in files {
            let mut case = Case::new(format!("{name}, {packing}"));
            case.add("packing", &packing);
            case.add("file", hex(&file));
            let whole = bytes.len();
            let question = format!(
                "toolbox stream {packing} {} read {whole} rewind read {} seek {} read {}",
                quote(&file),
                whole / 3,
                whole / 2,
                whole - whole / 2,
            );
            let Steps { steps } = ask(oracle, &question);
            for step in steps {
                assert!(step.done, "{name}, {packing}");
                if let Some(bytes) = step.bytes {
                    case.add("read", format!("{} {bytes}", step.at));
                }
            }
            cases.push(case);
        }
    }
    cases
}

type Entries = Vec<(String, Option<Vec<u8>>)>;

fn entries() -> Entries {
    let long =
        "a-name-that-takes-all-of-the-ninety-nine-letters-that-Momentum-reads-back/".to_owned() + &"n".repeat(25);
    vec![
        ("docs".to_owned(), None),
        ("docs/empty.txt".to_owned(), Some(Vec::new())),
        ("docs/hello.txt".to_owned(), Some(b"Hello, world!\n".to_vec())),
        ("a block".to_owned(), Some(vec![b'#'; 512])),
        (long, Some((0..=255).chain(0..=255).chain(0..=99).collect())),
    ]
}

/// Before the stream of a `.ths`.
fn heatshrink(oracle: &mut Oracle, bytes: &[u8]) -> Vec<u8> {
    let stream = stream(oracle, 13, 6, bytes).expect("it gets shorter");
    [b"HSDS\x01\x0d\x06".to_vec(), stream].concat()
}

fn archives(oracle: &mut Oracle) -> Vec<Case> {
    let entries = entries();
    let mut question = String::from("toolbox tar");
    for (name, bytes) in &entries {
        let name = quote(name.as_bytes());
        question += &match bytes {
            None => format!(" folder {name}"),
            Some(bytes) => format!(" file {name} {}", quote(bytes)),
        };
    }
    let theirs: Made = ask(oracle, &question);
    let theirs = from_hex(&theirs.file);
    let ours = archive(&entries);
    let short = &ours[..ours.len() - 1024];
    let mut cases = vec![
        opened(oracle, "made by Momentum", "it.tar", &theirs, &entries),
        opened(oracle, "made by us", "it.tar", &ours, &entries),
        opened(oracle, "made by us, with gzip", "it.tar.gz", &gzip(&ours), &entries),
        opened(oracle, "the short name of gzip", "it.tgz", &gzip(&ours), &entries),
    ];
    let packed = heatshrink(oracle, &theirs);
    cases.push(opened(oracle, "made by Momentum, with heatshrink", "it.ths", &packed, &entries));
    // The end is missing, a file is not whole, and a byte of the first name is another.
    cases.push(opened(oracle, "without its end", "it.tar", short, &entries));
    cases.push(opened(oracle, "cut in a file", "it.tar", &ours[..ours.len() - 1100], &entries));
    let mut wrong = ours.clone();
    wrong[2] ^= 1;
    cases.push(opened(oracle, "with a wrong byte", "it.tar", &wrong, &entries));
    cases
}

fn opened(oracle: &mut Oracle, name: &str, path: &str, file: &[u8], entries: &Entries) -> Case {
    let mut question = format!("toolbox untar /ext/{path} {}", quote(file));
    let files: Vec<&str> = entries.iter().filter(|(_, bytes)| bytes.is_some()).map(|(name, _)| name.as_str()).collect();
    for name in &files {
        question += &format!(" {}", quote(name.as_bytes()));
    }
    let read: Read = ask(oracle, &question);
    let mut case = Case::new(name);
    case.add("path", path);
    case.add("file", hex(file));
    case.add("whole", read.done);
    if !read.done {
        return case;
    }
    case.add("count", read.count);
    let mut unpacked = files.iter().zip(&read.files);
    for entry in read.entries {
        if entry.folder {
            case.add("folder", quote(entry.name.as_bytes()));
            continue;
        }
        let (name, unpacked) = unpacked.next().expect("each was asked for");
        assert_eq!(*name, entry.name);
        let bytes = unpacked.bytes.as_ref().expect("it is on the card");
        assert_eq!(Some(bytes), unpacked.one.as_ref(), "it comes out the same by itself");
        case.add("name", quote(entry.name.as_bytes()));
        case.add("bytes", quote(&from_hex(bytes)));
    }
    case
}

fn varints(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    // Momentum's own do not go further down than half of the way.
    for number in [0, 1, 63, 64, 127, 128, 300, 16_383, 16_384, i64::from(i32::MAX), 1 << 31, i64::from(u32::MAX)]
        .into_iter()
        .chain([-1, -64, -65, -300, -1_073_741_823])
    {
        // Twice a number from there on is more than its C can count to.
        let is_halved = number.unsigned_abs() < 1 << 30;
        let question = format!("toolbox varint {number}");
        let Ok(answer) = oracle.ask::<Varint>(&question) else { continue };
        let mut case = Case::new(number.to_string());
        for (kind, bytes, length) in [
            ("plain", answer.plain, answer.plain_length),
            ("signed", answer.signed.filter(|_| is_halved), answer.signed_length),
        ] {
            let (Some(bytes), Some(length)) = (bytes, length) else { continue };
            assert_eq!(bytes.len(), 2 * length);
            let read: Unpacks = ask(oracle, &format!("toolbox unvarint {bytes}"));
            assert_eq!(read.length, length);
            assert_eq!(number, if kind == "plain" { i64::from(read.plain) } else { i64::from(read.signed) });
            case.add(kind, bytes);
        }
        cases.push(case);
    }
    cases
}

fn bits(oracle: &mut Oracle) -> Vec<Case> {
    let mut chance = Chance::new(3);
    let mut cases = Vec::new();
    for (length, every) in [(66, 9), (96, 9), (24, 8), (40, 5), (44, 4), (17, 2), (8, 9), (0, 3), (12, 1)] {
        let bytes = chance.bytes(usize::div_ceil(length, 8));
        // It takes no empty word, and does not look at this one.
        let digits = if bytes.is_empty() { "00".to_owned() } else { hex(&bytes) };
        let Without { count, bytes: left } = ask(oracle, &format!("toolbox without {digits} {length} {every}"));
        let mut case = Case::new(format!("{length} bits without every {every}"));
        case.add("bits", digits);
        case.add("length", length);
        case.add("every", every);
        case.add("count", count);
        case.add("left", left);
        cases.push(case);
    }
    cases
}

fn colors(oracle: &mut Oracle) -> Vec<Case> {
    let mut chance = Chance::new(4);
    let edges = [0, 1, 42, 43, 128, 254, 255];
    let edges = (0..edges.len().pow(3)).map(|at| [at / 49, at / 7 % 7, at % 7].map(|at| edges[at]));
    let any = (0..how_many(100)).map(|_| [0; 3].map(|_: u32| chance.below(256) as u32)).collect::<Vec<_>>();
    let mut case = Case::new("three numbers, their hue, strength and level, and the color of three such numbers");
    for [one, two, three] in edges.chain(any) {
        let Color { h, s, v, r, g, b } = ask(oracle, &format!("toolbox color {one} {two} {three}"));
        case.add("color", format!("{one} {two} {three} {h} {s} {v} {r} {g} {b}"));
    }
    vec![case]
}

fn notes(oracle: &mut Oracle) -> Vec<Case> {
    let mut case = Case::new("the hundredths of a hertz of each name");
    let mut names: Vec<String> = Vec::new();
    for octave in 0..=8 {
        names.extend(
            ["C", "Cs", "d", "DS", "E", "f", "fs", "G", "gS", "A", "As", "b"].map(|note| format!("{note}{octave}")),
        );
    }
    // No notes at all.
    names.extend(["", "C", "H4", "C9", "4", "Es4", "C#4", "C-1", "C4x", "Csx4"].map(str::to_owned));
    for name in names {
        let Note { hertz } = ask(oracle, &format!("toolbox note {}", quote(name.as_bytes())));
        case.add("note", format!("{} {}", (hertz * 100.0).round(), quote(name.as_bytes())));
    }
    vec![case]
}

fn words(oracle: &mut Oracle) -> Vec<Case> {
    let mut durations = Case::new("durations, in milliseconds");
    for text in ["100ms", "10s", "3m", "2h", "10", "1500ms", "0s", "10S", "10x", "", "ms", "-1s"] {
        let Duration { milliseconds } = ask(oracle, &format!("toolbox duration {}", quote(text.as_bytes())));
        let milliseconds = milliseconds.map_or("none".to_owned(), |number| number.to_string());
        durations.add("duration", format!("{milliseconds} {}", quote(text.as_bytes())));
    }
    let mut cases = vec![durations];
    for text in ["\"/ext/my file\" rest of it", "/ext/file rest", "\"never closed", "  spaces", "\"\" empty"] {
        let Quoted { word, rest } = ask(oracle, &format!("toolbox quoted {}", quote(text.as_bytes())));
        let mut case = Case::new(format!("a word of {}", quote(text.as_bytes())));
        case.add("text", quote(text.as_bytes()));
        if let (Some(word), Some(rest)) = (word, rest) {
            case.add("word", quote(word.as_bytes()));
            case.add("rest", quote(rest.as_bytes()));
        }
        cases.push(case);
    }
    cases
}

fn names(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    for (prefix, place) in [("gate", "before"), ("gate", "after"), ("RAW", "before")] {
        for time in ["2026 12 25 14 32 5", "2030 1 2 3 4 59"] {
            let Name { name } = ask(oracle, &format!("toolbox name {prefix} {place} {time}"));
            let mut case = Case::new(format!("{prefix} {place} {time}"));
            case.add("name", name);
            cases.push(case);
        }
    }
    cases
}
