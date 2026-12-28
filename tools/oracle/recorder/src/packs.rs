// SPDX-License-Identifier: GPL-3.0-only

//! Packs that change how the device looks. The pictures, the letters and the animations are all made up here: those of
//! Momentum belong to the people who drew them.

use std::fmt::Write;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::Book;

#[derive(Deserialize)]
struct Packed {
    file: String,
}

#[derive(Deserialize)]
struct Drawn {
    size: usize,
    rows: String,
}

#[derive(Deserialize)]
struct Letters {
    loaded: bool,
    line: u8,
    above: u8,
    below: i8,
    width: i32,
    rows: String,
}

#[derive(Deserialize)]
struct Slides {
    loaded: bool,
    width: Option<u8>,
    height: Option<u8>,
    #[serde(default)]
    pictures: Vec<Rows>,
}

#[derive(Deserialize)]
struct Rows {
    rows: String,
}

#[derive(Deserialize)]
struct Icons {
    still: Option<Icon>,
    moving: Option<Icon>,
}

#[derive(Deserialize)]
struct Icon {
    width: u32,
    height: u32,
    rate: u32,
    pictures: u32,
}

#[derive(Deserialize)]
struct Home {
    shown: Vec<Shown>,
}

#[derive(Deserialize)]
struct Shown {
    at: u32,
    name: String,
    y: u8,
    picture: u8,
    bubble: Option<Bubble>,
}

#[derive(Deserialize)]
struct Bubble {
    x: u8,
    y: u8,
    text: String,
    across: String,
    along: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    book.write("packs/pictures", pictures(oracle));
    book.write("packs/letters", letters(oracle));
    book.write("packs/icons", icons(oracle));
    book.write("packs/slides", slides(oracle));
    book.write("packs/home", home(oracle));
}

fn pictures(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut picture = |name: &str, width: usize, height: usize, is_dark: fn(usize, usize) -> bool| {
        let rows = draw(width, height, is_dark);
        let plain = [&[0], rows.as_slice()].concat();
        let packed: Packed = oracle.ask(&format!("packs squeeze {}", quote(&rows))).expect("it can be packed");
        for (kind, file) in [("plain", hex(&plain)), ("packed", packed.file)] {
            let question = format!("packs picture {width} {height} {}", quote(&from_hex(&file)));
            let drawn: Drawn = oracle.ask(&question).expect("it is a good one");
            let mut case = Case::new(format!("{name}, {kind}"));
            case.add("width", width);
            case.add("height", height);
            case.add("file", file);
            case.add("size", drawn.size);
            case.add("rows", drawn.rows);
            cases.push(case);
        }
    };
    picture("one dot", 1, 1, |_, _| true);
    picture("a clear display", 128, 64, |_, _| false);
    picture("a ring", 128, 64, |x, y| (400..900).contains(&((x as i32 - 64).pow(2) + (y as i32 - 32).pow(2))));
    picture("a net", 10, 10, |x, y| (x + y) % 3 == 0);
    // What comes again is far back, and nothing comes again.
    picture("tiles", 128, 64, |x, y| (x * 7 + y % 15 * 13) % 11 < 4);
    picture("noise", 33, 21, |x, y| {
        (((x as u32 + 1) * 0x9E37) ^ ((y as u32 + 1) * 0x79B9)).count_ones().is_multiple_of(2)
    });
    cases
}

fn draw(width: usize, height: usize, is_dark: impl Fn(usize, usize) -> bool) -> Vec<u8> {
    let stride = width.div_ceil(8);
    let mut rows = vec![0; stride * height];
    for y in 0..height {
        for x in (0..width).filter(|x| is_dark(*x, y)) {
            rows[y * stride + x / 8] |= 1 << (x % 8);
        }
    }
    rows
}

fn letters(oracle: &mut Oracle) -> Vec<Case> {
    let font = font();
    let mut cases = Vec::new();
    for (name, file, text) in [
        ("capitals", "Primary", "ABBA"),
        ("small letters and a digit", "Secondary", "a1 ba"),
        ("below the line and far to the left", "Keyboard", "jaj"),
        ("letters after the first 256", "BigNumbers", "A\u{439}\u{20AC}a"),
        ("one that is not there", "BatteryPercent", "AZa"),
        ("beyond the edge", "Primary", "ABABABABABABABABABABABABAB"),
    ] {
        let question = format!("packs letters {file} {} {}", quote(&font), quote(text.as_bytes()));
        let letters: Letters = oracle.ask(&question).expect("it is a good one");
        assert!(letters.loaded);
        let mut case = Case::new(name);
        case.add("path", format!("/ext/asset_packs/made/Fonts/{file}.u8f"));
        case.add("font", hex(&font));
        case.add("text", quote(text.as_bytes()));
        case.add("line", letters.line);
        case.add("above", letters.above);
        case.add("below", letters.below);
        case.add("width", letters.width);
        case.add("rows", letters.rows);
        cases.push(case);
    }
    cases
}

/// A letter of the made-up font: its code, its rows, how far its lowest row is above the line, and how far the next one is.
type Drawing = (u16, &'static [&'static str], i8, i8, i8);

const DRAWINGS: &[Drawing] = &[
    (0x20, &[], 0, 0, 3),
    (0x31, &[".#", "##", ".#", ".#", ".#"], 0, 0, 3),
    (0x41, &[".##.", "#..#", "#..#", "####", "#..#", "#..#"], 0, 0, 5),
    (0x42, &["###.", "#..#", "###.", "#..#", "#..#", "###."], 0, 1, 6),
    (0x61, &[".###", "#..#", ".###"], 0, 0, 5),
    (0x62, &["#...", "###.", "#..#", "###."], 0, 0, 5),
    (0x6A, &["..#", "...", "..#", "..#", "#.#", ".#."], -2, -1, 3),
    (0x439, &["#..#", "....", "#..#", "#.##", "##.#", "#..#"], 0, 0, 5),
    (0x20AC, &[".###", "###.", ".#..", "###.", ".###"], 0, 0, 6),
];

/// In the format of u8g2, with the lowest bit of each byte first.
fn font() -> Vec<u8> {
    const CLEAR_BITS: u8 = 3;
    const DARK_BITS: u8 = 2;
    const NUMBERS: [u8; 5] = [3, 3, 3, 3, 5];

    let mut short = Vec::new();
    let mut long = Vec::new();
    let (mut capitals, mut small) = (None, None);
    for (code, rows, bottom, left, advance) in DRAWINGS {
        let mut bits: Vec<bool> = Vec::new();
        let mut put = |number: u8, count: u8| bits.extend((0..count).map(|at| number >> at & 1 == 1));
        let width = rows.first().map_or(0, |row| row.len());
        put(width as u8, NUMBERS[0]);
        put(rows.len() as u8, NUMBERS[1]);
        for (number, count) in [left, bottom, advance].into_iter().zip(&NUMBERS[2..]) {
            put((number + (1 << (count - 1))) as u8, *count);
        }
        let dots: Vec<bool> = rows.iter().flat_map(|row| row.chars().map(|dot| dot == '#')).collect();
        let mut at = 0;
        while at < dots.len() {
            let mut run = |is_dark: bool, most: usize| {
                let length = dots[at..].iter().take_while(|dot| **dot == is_dark).count().min(most);
                at += length;
                length as u8
            };
            let (clear, dark) = (run(false, 7), run(true, 3));
            put(clear, CLEAR_BITS);
            put(dark, DARK_BITS);
            put(0, 1);
        }
        let dots = bits.chunks(8).map(|bits| bits.iter().rev().fold(0, |byte, bit| byte << 1 | u8::from(*bit)));
        let list = if *code < 0x100 { &mut short } else { &mut long };
        if *code >= 0x61 {
            small.get_or_insert(list.len());
        } else if *code >= 0x41 {
            capitals.get_or_insert(list.len());
        }
        let start = list.len();
        if *code >= 0x100 {
            list.push((code >> 8) as u8);
        }
        list.extend([*code as u8, 0]);
        let length_at = list.len() - 1;
        list.extend(dots);
        list[length_at] = (list.len() - start) as u8;
    }
    short.extend([0, 0]);
    long.extend([0, 0]);
    // One jump for all of them: over the table itself.
    long.splice(0..0, [0, 4, 0xFF, 0xFF]);

    let mut font = vec![DRAWINGS.len() as u8, 0, CLEAR_BITS, DARK_BITS];
    font.extend(NUMBERS);
    let [box_width, line, box_x, box_y] = [6, 9, 0, -2_i8 as u8];
    font.extend([box_width, line, box_x, box_y, 6, -2_i8 as u8, 7, -2_i8 as u8]);
    for start in [capitals.expect("there are"), small.expect("there are"), short.len()] {
        font.extend((start as u16).to_be_bytes());
    }
    [font, short, long].concat()
}

fn icons(oracle: &mut Oracle) -> Vec<Case> {
    const FOLDER: &str = "/ext/asset_packs/made/Icons/";
    let numbers = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
    let picture = [&[0], draw(10, 10, |x, y| x > y).as_slice()].concat();
    let still = [numbers(&[10, 10]), picture.clone()].concat();
    let meta = numbers(&[10, 10, 4, 2]);

    let mut cases = Vec::new();
    for (name, files) in [
        (
            "both",
            vec![
                ("still.bmx", &still),
                ("moving/meta", &meta),
                ("moving/frame_00.bm", &picture),
                ("moving/frame_01.bm", &picture),
            ],
        ),
        ("one picture is missing", vec![("moving/meta", &meta), ("moving/frame_00.bm", &picture)]),
    ] {
        let mut question = String::from("packs icons");
        let mut case = Case::new(name);
        for (path, file) in files {
            write!(question, " file {FOLDER}{path} {}", quote(file)).expect("a text can grow");
            case.add("file", format!("{path} {}", hex(file)));
        }
        let icons: Icons = oracle.ask(&question).expect("it is a good one");
        for (key, icon) in [("still", icons.still), ("moving", icons.moving)] {
            if let Some(Icon { width, height, rate, pictures }) = icon {
                case.add(key, format!("{width} {height} {rate} {pictures}"));
            }
        }
        cases.push(case);
    }
    cases
}

fn slides(oracle: &mut Oracle) -> Vec<Case> {
    let pictures = [draw(20, 6, |x, y| x % 6 == y), draw(20, 6, |x, y| x % 6 > y)];
    let file = |start: [u8; 8]| {
        let mut file = start.to_vec();
        for rows in &pictures {
            file.extend((rows.len() as u16 + 1).to_le_bytes());
            file.push(0);
            file.extend(rows);
        }
        file
    };
    let good = file(*b"hdgr\x01\x14\x06\x02");
    let mut cases = Vec::new();
    for (name, file) in [
        ("two pictures", good.clone()),
        ("the first version", file(*b"hdgr\x00\x14\x06\x02")),
        ("a version that is not there", file(*b"hdgr\x02\x14\x06\x02")),
        ("another kind", file(*b"hdgx\x01\x14\x06\x02")),
        ("a picture is cut", good[..good.len() - 1].to_vec()),
    ] {
        let slides: Slides = oracle.ask(&format!("packs slides {}", quote(&file))).expect("it is a good one");
        let mut case = Case::new(name);
        case.add("file", hex(&file));
        if let (true, Some(width), Some(height)) = (slides.loaded, slides.width, slides.height) {
            case.add("size", format!("{width} {height}"));
            for picture in slides.pictures {
                case.add("rows", picture.rows);
            }
        }
        cases.push(case);
    }
    cases
}

/// An animation, as its `meta.txt` and how many pictures it has.
struct Made {
    meta: String,
    pictures: u8,
}

/// Four steps by itself, three more when a key is pressed, twice, and something to say in both.
fn walk() -> Made {
    let mut meta = meta(4, 3, "0 1 0 2 3 4 5", 2, 2, 60, 3);
    meta += "Bubble slots: 4\n";
    meta += &bubble(0, 1, 40, "Hello", "Left", "Bottom", 1, 2);
    meta += &bubble(1, 2, 3, "Two\\nlines", "Right", "Top", 0, 1);
    meta += &bubble(2, 5, 6, "Look", "Center", "Bottom", 4, 6);
    meta += &bubble(2, 7, 8, "Bye", "Left", "Center", 7, 8);
    meta += &bubble(3, 9, 10, "Late", "Center", "Center", 5, 9);
    Made { meta, pictures: 6 }
}

fn still(seconds: u16) -> Made {
    Made { meta: meta(1, 0, "0", 1, 1, seconds, 0) + "Bubble slots: 0\n", pictures: 1 }
}

fn meta(passive: u8, active: u8, order: &str, cycles: u8, rate: u8, seconds: u16, rest: u16) -> String {
    format!(
        "Filetype: Flipper Animation\nVersion: 1\n\nWidth: 128\nHeight: 48\nPassive frames: {passive}\n\
         Active frames: {active}\nFrames order: {order}\nActive cycles: {cycles}\nFrame rate: {rate}\n\
         Duration: {seconds}\nActive cooldown: {rest}\n\n"
    )
}

#[allow(clippy::too_many_arguments, reason = "they are the lines of the file, in their order")]
fn bubble(slot: u8, x: u8, y: u8, text: &str, across: &str, along: &str, first: u8, last: u8) -> String {
    format!(
        "\nSlot: {slot}\nX: {x}\nY: {y}\nText: {text}\nAlignH: {across}\nAlignV: {along}\nStartFrame: {first}\n\
         EndFrame: {last}\n"
    )
}

/// The name, the moods, the levels and the weight.
fn manifest(entries: &[(&str, [u8; 5])]) -> String {
    let mut text = String::from("Filetype: Flipper Animation Manifest\nVersion: 1\n");
    for (name, [least_butthurt, most_butthurt, least_level, most_level, weight]) in entries {
        write!(
            text,
            "\nName: {name}\nMin butthurt: {least_butthurt}\nMax butthurt: {most_butthurt}\nMin level: {least_level}\n\
             Max level: {most_level}\nWeight: {weight}\n"
        )
        .expect("a text can grow");
    }
    text
}

const FIRMWARE: &str = "/ext/dolphin";
const PACK: &str = "/ext/asset_packs/made/Anims";
const FOR_ALL: [u8; 5] = [0, 14, 1, 30, 3];

/// The home screen takes a card with this for one that has the files of the firmware.
const FILES_ARE_HERE: &str = "/ext/Manifest";

fn home(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut play =
        |name: &str, own: &[&str], folder: &str, manifest: String, animations: &[(&str, Made)], script: &str| {
            let mut question = String::from("packs home");
            let mut case = Case::new(name);
            let mut file = |path: String, bytes: &[u8]| {
                write!(question, " file {path} {}", quote(bytes)).expect("a text can grow");
            };
            for path in own {
                file((*path).to_owned(), &[]);
                case.add("file", format!("{path} {}", quote(&[])));
            }
            file(format!("{folder}/manifest.txt"), manifest.as_bytes());
            case.add("file", format!("{folder}/manifest.txt {}", quote(manifest.as_bytes())));
            for (name, Made { meta, pictures }) in animations {
                file(format!("{folder}/{name}/meta.txt"), meta.as_bytes());
                case.add("file", format!("{folder}/{name}/meta.txt {}", quote(meta.as_bytes())));
                // A picture is only its number.
                (0..*pictures).for_each(|number| file(format!("{folder}/{name}/frame_{number}.bm"), &[0, number]));
                case.add("pictures", format!("{folder}/{name} {pictures}"));
            }
            case.add("script", script);
            // One that Momentum does not survive stays, and the test says what ours does.
            if let Ok(Home { shown }) = oracle.ask(&format!("{question} {script}")) {
                for Shown { at, name, y, picture, bubble } in shown {
                    let mut line = format!("{at} {name} {y} {picture}");
                    if let Some(Bubble { x, y, text, across, along }) = bubble {
                        write!(line, " {x} {y} {across} {along} {}", quote(text.as_bytes())).expect("a text can grow");
                    }
                    case.add("shown", line);
                }
            }
            cases.push(case);
        };
    let mut home = |name: &str, folder: &str, manifest: String, animations: &[(&str, Made)], script: &str| {
        play(name, &[FILES_ARE_HERE], folder, manifest, animations, script);
    };

    let only = || manifest(&[("Walk", FOR_ALL)]);
    let four = || {
        manifest(&[
            ("Happy", [0, 4, 1, 30, 2]),
            ("Any", [0, 14, 1, 30, 5]),
            ("Wise", [0, 14, 10, 30, 7]),
            ("Angry", [8, 14, 1, 30, 200]),
        ])
    };
    let stills = || [("Happy", still(5)), ("Any", still(7)), ("Wise", still(9)), ("Angry", still(3))];

    home(
        "a key while it walks",
        FIRMWARE,
        only(),
        &[("Walk", walk())],
        "chance 2 start wait 3300 key wait 6000 key wait 9000 key wait 9000",
    );
    home(
        "the other bubbles",
        FIRMWARE,
        only(),
        &[("Walk", walk())],
        "chance 1 start wait 1200 key key wait 9000 chance 0 key wait 9000",
    );
    home("another speed", FIRMWARE, only(), &[("Walk", walk())], "chance 2 speed 150 start wait 1000 key wait 3000");
    home("the slowest", FIRMWARE, only(), &[("Walk", walk())], "speed 1 start wait 5000");
    home(
        "one after the other",
        FIRMWARE,
        four(),
        &stills(),
        "chance 0 level 12 start wait 15000 chance 1000003 wait 30000",
    );
    home("a time of the person", FIRMWARE, four(), &stills(), "chance 3 stay 2 start wait 9000");
    home("a day", FIRMWARE, four(), &stills(), "chance 3 stay 86400 start wait 86399000 wait 2000");
    home("for ever", FIRMWARE, four(), &stills(), "chance 3 stay -1 start wait 90000");
    home(
        "moods and levels",
        FIRMWARE,
        four(),
        &stills(),
        "chance 6 start butthurt 9 check next next level 11 chance 210 next chance 9 next butthurt 0 check level 1 check \
         check butthurt 14 all 1 chance 1 next next next",
    );
    home("a tired battery", FIRMWARE, four(), &stills(), "chance 8 start tired 1 chance 7 next tired 0 check check");
    home(
        "nobody fits",
        FIRMWARE,
        manifest(&[("Angry", [8, 14, 1, 30, 3])]),
        &[("Angry", still(3))],
        "start check wait 5000 butthurt 8 next wait 4000",
    );
    home("an animation without its files", FIRMWARE, four(), &[("Any", still(7))], "chance 0 start chance 2 next next");
    home("a pack", PACK, only(), &[("Walk", walk())], "pack made start wait 600");
    home("a pack without a list", FIRMWARE, only(), &[("Walk", walk())], "pack made start wait 600");
    home(
        "a card that comes and goes",
        FIRMWARE,
        four(),
        &stills(),
        "chance 1 start card missing check check wait 60000 card broken check check right card missing check card fine check \
         right letter 1 check key",
    );
    home(
        "coming back",
        FIRMWARE,
        only(),
        &[("Walk", walk())],
        "chance 2 start wait 1600 leave wait 9000 return wait 4000",
    );

    let mixed = "Filetype: Flipper Animation\nVersion: 1\nHeight: 48\nWidth: 128\nFrame rate: 2\nFrames order: 0 1\n\
                 Active frames: 0\nPassive frames: 2\nDuration: 60\nActive cooldown: 0\nActive cycles: 1\nBubble slots: 0\n";
    let mixed = || Made { meta: mixed.to_owned(), pictures: 2 };
    home("keys in another order", FIRMWARE, only(), &[("Walk", mixed())], "start wait 600");
    let broken = only()
        + "\nName: Half\nMin butthurt: 0\n"
        + "\nName: Any\nMin butthurt: 0\nMax butthurt: 14\nMin level: 1\nMax level: 30\nWeight: 3\n";
    home("a wrong one in the list", FIRMWARE, broken, &[("Walk", walk()), ("Any", still(3))], "start next next");
    let mut one_wrong = walk();
    one_wrong.meta = one_wrong.meta.replace("AlignH: Center\nAlignV: Bottom", "AlignH: Middle\nAlignV: Bottom");
    home("a wrong bubble", FIRMWARE, only(), &[("Walk", one_wrong)], "chance 2 start key wait 4000");
    let talk = |sets: u8, text: &str| {
        let mut meta = meta(1, 0, "0", 1, 1, 60, 0) + &format!("Bubble slots: {sets}\n");
        (0..sets).for_each(|slot| meta += &bubble(slot, slot, 1, text, "Left", "Top", 0, 0));
        Made { meta, pictures: 1 }
    };
    // 100 bytes in the file, and one less for a person: the end of the line has two there.
    let longest = format!("{}\\n{}", "a".repeat(60), "b".repeat(38));
    home("the longest text", FIRMWARE, only(), &[("Walk", talk(1, &longest))], "start");
    home("a text that is too long", FIRMWARE, only(), &[("Walk", talk(1, &(longest + "b")))], "start");
    home("all the bubbles that fit", FIRMWARE, only(), &[("Walk", talk(20, "Hi"))], "chance 19 start chance 20 next");
    home("a bubble too many", FIRMWARE, only(), &[("Walk", talk(21, "Hi"))], "chance 19 start chance 20 next");
    home(
        "no weights",
        FIRMWARE,
        manifest(&[("Walk", [0, 14, 1, 30, 0]), ("Any", [0, 14, 1, 30, 0])]),
        &[("Walk", walk()), ("Any", still(3))],
        "chance 2 start next",
    );
    play(
        "a card without our files",
        &[],
        FIRMWARE,
        four(),
        &stills(),
        "chance 1 start check wait 60000 right right check card missing check wait 1000 card fine check right right right check",
    );
    cases
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

pub fn from_hex(digits: &str) -> Vec<u8> {
    let digit = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).expect("the oracle writes hex");
    (0..digits.len()).step_by(2).map(digit).collect()
}
