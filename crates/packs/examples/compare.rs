// SPDX-License-Identifier: GPL-3.0-only

//! Asks Momentum's own code (`tools/oracle`) and ours about whole packs, as they are and damaged, and says where the two
//! differ. The pictures of others stay on the machine that this runs on.
//!
//! ```sh
//! cargo run --release --package oxiflipper-packs --example compare CARD MORE SEED ROUNDS
//! ```
//!
//! `CARD` is a folder with what a card has and `MORE` one with other files, such as the letters of the firmware, which have the
//! names that they have in a pack. Each file is damaged `ROUNDS` times. How to make both is in the README of the oracle.

#[path = "../../../tools/oracle/recorder/src/oracle.rs"]
#[expect(dead_code, reason = "the recorder uses the rest")]
mod oracle;
#[path = "../tests/support/mod.rs"]
mod support;
#[path = "../tests/support/theirs.rs"]
mod theirs;

use std::collections::BTreeMap;
use std::fmt::{Debug, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use oracle::Oracle;
use oxiflipper_golden::quote;
use oxiflipper_packs::{Entry, Font, Moving, Size};
use serde_json::Value;
use support::{Files, animation, picture, play, slides, write};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [card, more, seed, rounds] = &arguments[..] else {
        eprintln!("CARD MORE SEED ROUNDS");
        return ExitCode::FAILURE;
    };
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle");
    let mut check = Check {
        oracle: Oracle::start(&target),
        chance: Chance(seed.parse().expect("a number")),
        rounds: rounds.parse().expect("a number"),
        counts: BTreeMap::new(),
        differences: Vec::new(),
    };
    let mut files = Vec::new();
    walk(Path::new(card), &mut files);
    walk(Path::new(more), &mut files);
    for path in &files {
        check.file(path);
    }
    check.notices();
    for (what, count) in &check.counts {
        println!("{count:>8} {what}");
    }
    println!("{} differences", check.differences.len());
    check.differences.iter().take(20).for_each(|difference| println!("- {difference}"));
    if check.differences.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

struct Check {
    oracle: Oracle,
    chance: Chance,
    rounds: u32,
    counts: BTreeMap<String, u32>,
    differences: Vec<String>,
}

/// A file, as it is or damaged.
struct Sample {
    file: Vec<u8>,
    is_damaged: bool,
    /// Where it comes from, and what happened to it.
    of: String,
}

impl Sample {
    fn kind(&self) -> &'static str {
        if self.is_damaged { "damaged" } else { "good" }
    }
}

impl Check {
    fn file(&mut self, path: &Path) {
        let name = path.file_name().and_then(|name| name.to_str()).expect("a name");
        let folder = path.parent().expect("it is in a folder");
        let file = std::fs::read(path).expect("the file can be read");
        if name == "meta.txt" && folder.join("frame_0.bm").exists() {
            self.animation(folder, &file);
        } else if name == "manifest.txt" {
            self.manifest(path, &file);
        } else if name == "meta" {
            let moving = Moving::read(&file).expect("it is a good one");
            for number in 0..moving.pictures {
                let path = folder.join(format!("frame_{number:02}.bm"));
                self.picture(&path, moving.size, &std::fs::read(&path).expect("it has all of them"));
            }
        } else if name.ends_with(".bmx") {
            let size = Size::of_icon(&file).expect("it is a good one");
            self.picture(path, size, &file[Size::OF_ICON..]);
        } else if name.ends_with(".u8f") {
            self.font(path, &file);
        } else if file.starts_with(b"hdgr") {
            self.slides(path, &file);
        }
    }

    fn picture(&mut self, path: &Path, size: Size, file: &[u8]) {
        for sample in self.samples(path, file) {
            let kind = sample.kind();
            let ours = picture(size, &sample.file).ok();
            let question = format!("packs picture {} {} {}", size.width(), size.height(), quote(&sample.file));
            let Some(answer) = self.ask(&question, &sample, "pictures") else { continue };
            // What is left in the memory from the picture before it is not a picture.
            let is_whole = answer["size"].as_u64() >= Some(size.bytes() as u64);
            let theirs = is_whole.then(|| from_hex(answer["rows"].as_str().expect("it is a text")));
            let outcome = if ours.is_some() { "are read" } else { "are cut short" };
            self.compare(&format!("{kind} pictures {outcome}"), &sample, &ours, &theirs);
        }
    }

    fn font(&mut self, path: &Path, file: &[u8]) {
        let name = path.file_stem().and_then(|name| name.to_str()).expect("a name");
        for sample in self.samples(path, file) {
            let (kind, file) = (sample.kind(), quote(&sample.file));
            let Ok(font) = Font::new(&sample.file) else {
                self.count(&format!("{kind} fonts are refused"));
                continue;
            };
            // Twelve at a time, so that they are on the display.
            let letters: Vec<char> = ('!'..='\u{FF}').chain('\u{400}'..='\u{45F}').collect();
            for letters in letters.chunks(12) {
                let text: String = letters.iter().collect();
                let question = format!("packs letters {name} {file} {}", quote(text.as_bytes()));
                let Some(answer) = self.ask(&question, &sample, "texts") else { continue };
                let theirs = from_hex(answer["rows"].as_str().unwrap_or_default());
                let ours = write(&font, &text);
                let has_more = ours != theirs && ours.iter().zip(&theirs).all(|(ours, theirs)| ours & !theirs == 0);
                if sample.is_damaged && has_more {
                    self.count("damaged texts of 12 letters, where Momentum also draws below one");
                    continue;
                }
                self.compare(&format!("{kind} texts of 12 letters"), &sample, &ours, &theirs);
            }
            for letter in letters.into_iter().filter(|letter| font.glyph(*letter).is_some()) {
                let text = format!("{letter}{letter}");
                let question = format!("packs letters {name} {file} {}", quote(text.as_bytes()));
                let Some(answer) = self.ask(&question, &sample, "widths") else { continue };
                let ours = Some(i64::from(font.width(&text)));
                self.compare(&format!("{kind} widths"), &sample, &ours, &answer["width"].as_i64());
            }
        }
    }

    /// What the dolphin tells about cards that come and go, with and without the files of the firmware.
    fn notices(&mut self) {
        const EVENTS: [&str; 8] =
            ["check", "check", "right", "right", "card missing check", "card broken check", "card fine check", "key"];
        for _ in 0..1000 {
            let has_files = self.chance.below(2) == 0;
            let files: Files = has_files.then(|| ("/ext/Manifest".to_owned(), Vec::new())).into_iter().collect();
            let mut script = String::from("start");
            for _ in 0..20 {
                write!(script, " {}", EVENTS[self.chance.below(8) as usize]).expect("a text can grow");
            }
            // Only at the end, because Right would open it, and that is another screen.
            script += " letter 1 check";
            let sample = Sample { file: Vec::new(), is_damaged: false, of: format!("files: {has_files}, {script}") };
            self.home("cards that come and go", &sample, &files, &script);
        }
    }

    fn slides(&mut self, path: &Path, file: &[u8]) {
        for sample in self.samples(path, file) {
            let kind = sample.kind();
            let Ok((size, pictures)) = slides(&sample.file) else {
                self.count(&format!("{kind} slides are refused"));
                continue;
            };
            let Some(answer) = self.ask(&format!("packs slides {}", quote(&sample.file)), &sample, "slides") else {
                continue;
            };
            let rows = |picture: &Value| from_hex(picture["rows"].as_str().expect("it is a text"));
            let theirs: Vec<Vec<u8>> = answer["pictures"].as_array().into_iter().flatten().map(rows).collect();
            let theirs = (answer["width"].as_u64(), answer["height"].as_u64(), theirs);
            let ours = (Some(size.width().into()), Some(size.height().into()), pictures);
            self.compare(&format!("{kind} slides"), &sample, &ours, &theirs);
        }
    }

    /// Who may play, for each mood and level, a good and a tired battery, and one after the other.
    fn manifest(&mut self, path: &Path, manifest: &[u8]) {
        const META: &str = "Filetype: Flipper Animation\nVersion: 1\nWidth: 8\nHeight: 8\nPassive frames: 1\n\
                            Active frames: 0\nFrames order: 0\nActive cycles: 1\nFrame rate: 1\nDuration: 9\n\
                            Active cooldown: 0\nBubble slots: 0\n";
        for sample in self.samples(path, manifest) {
            let text = String::from_utf8_lossy(&sample.file);
            if sample.is_damaged && !is_in_order(&sample.file, &[], &ENTRY) {
                self.count("damaged lists with a line that is wrong or out of place");
                continue;
            }
            let mut files = Files::from([
                ("/ext/Manifest".to_owned(), Vec::new()),
                ("/ext/dolphin/manifest.txt".to_owned(), sample.file.clone()),
            ]);
            for name in text.lines().filter_map(|line| line.strip_prefix("Name: ")) {
                let is_path = !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_graphic());
                if is_path && name.len() <= Entry::LONGEST_NAME {
                    files.insert(format!("/ext/dolphin/{name}/meta.txt"), META.into());
                    files.insert(format!("/ext/dolphin/{name}/frame_0.bm"), vec![0, 0]);
                }
            }
            for butthurt in 0..=14 {
                for level in (1..=30).filter(|level| !sample.is_damaged || level % 10 == 1) {
                    let mut script = format!("butthurt {butthurt} level {level} tired {}", self.chance.below(2));
                    for step in 0..12 {
                        let chance = self.chance.next() as u32;
                        let event = if step == 0 { "start" } else { "next" };
                        write!(script, " chance {chance} {event}").expect("a text can grow");
                    }
                    self.home("lists, 12 choices each", &sample, &files, &script);
                }
            }
        }
    }

    fn animation(&mut self, folder: &Path, meta: &[u8]) {
        let name = folder.file_name().and_then(|name| name.to_str()).expect("a name");
        let size = animation(meta).expect("it is a good one").size;
        let picture = |number: &u8| folder.join(format!("frame_{number}.bm"));
        let pictures: Vec<u8> = (0..=255).filter(|number| picture(number).exists()).collect();
        for path in pictures.iter().map(picture) {
            self.picture(&path, size, &std::fs::read(&path).expect("the file can be read"));
        }
        let manifest = format!(
            "Filetype: Flipper Animation Manifest\nVersion: 1\nName: {name}\nMin butthurt: 0\nMax butthurt: 14\n\
             Min level: 1\nMax level: 30\nWeight: 1\n"
        );
        for sample in self.samples(folder, meta) {
            if sample.is_damaged
                && !(is_in_order(&sample.file, &ANIMATION, &BUBBLE) && has_the_same_meaning(&sample.file))
            {
                self.count("damaged animations with a line that is wrong or out of place");
                continue;
            }
            let mut files = Files::from([
                ("/ext/Manifest".to_owned(), Vec::new()),
                ("/ext/dolphin/manifest.txt".to_owned(), manifest.clone().into_bytes()),
                (format!("/ext/dolphin/{name}/meta.txt"), sample.file.clone()),
            ]);
            // Only their numbers: the pictures themselves were compared before.
            for number in &pictures {
                files.insert(format!("/ext/dolphin/{name}/frame_{number}.bm"), vec![0, *number]);
            }
            for _ in 0..if sample.is_damaged { 1 } else { 12 } {
                let speed = [100, 100, 50, 200, 33][self.chance.below(5) as usize];
                let mut script = format!("speed {speed} chance {} start", self.chance.below(256));
                for _ in 0..6 {
                    let (wait, chance) = (self.chance.below(40_000), self.chance.below(256));
                    write!(script, " wait {wait} chance {chance} key").expect("a text can grow");
                }
                self.home("animations", &sample, &files, &script);
            }
        }
    }

    fn home(&mut self, what: &str, sample: &Sample, files: &Files, script: &str) {
        let mut question = String::from("packs home");
        for (path, file) in files {
            write!(question, " file {path} {}", quote(file)).expect("a text can grow");
        }
        let kind = sample.kind();
        let Some(answer) = self.ask(&format!("{question} {script}"), sample, what) else { return };
        let theirs: Vec<String> = answer["shown"].as_array().expect("a list").iter().map(line).collect();
        let ours = play(files, script);
        let is_broken = |shown: &[String]| shown.iter().any(|line| line.contains(Entry::BROKEN));
        if sample.is_damaged && is_broken(&theirs) && !is_broken(&ours) {
            return self.count(&format!("{kind} {what}, that only ours can play"));
        }
        self.compare(&format!("{kind} {what}"), sample, &ours, &theirs);
    }

    fn compare<T: PartialEq + Debug>(&mut self, what: &str, sample: &Sample, ours: &T, theirs: &T) {
        self.count(what);
        if ours == theirs {
            return;
        }
        let (ours, theirs) = (format!("{ours:?}"), format!("{theirs:?}"));
        let same = ours.bytes().zip(theirs.bytes()).take_while(|(one, other)| one == other).count();
        let from = |text: &str| text.chars().skip(same.saturating_sub(40)).take(120).collect::<String>();
        let (ours, theirs) = (from(&ours), from(&theirs));
        self.differences.push(format!("{what}: {}\n  ours   {ours}\n  theirs {theirs}", sample.of));
    }

    fn count(&mut self, what: &str) {
        *self.counts.entry(what.to_owned()).or_default() += 1;
    }

    /// None when Momentum has no answer, which is no difference for a damaged file.
    fn ask(&mut self, question: &str, sample: &Sample, what: &str) -> Option<Value> {
        let answer = self.oracle.ask(question);
        if let Err(trouble) = &answer {
            self.count(&format!("{} {what}, that stop Momentum", sample.kind()));
            if !sample.is_damaged {
                self.differences.push(format!("{what}: {}: {trouble}", sample.of));
            }
        }
        answer.ok()
    }

    /// The file, and then the same with a byte or a number changed, a line gone, a line twice, or without its end.
    fn samples(&mut self, path: &Path, file: &[u8]) -> Vec<Sample> {
        let path = path.display();
        let mut samples = vec![Sample { file: file.to_vec(), is_damaged: false, of: path.to_string() }];
        for _ in 0..self.rounds {
            let mut file = file.to_vec();
            let at = self.chance.below(file.len() as u32) as usize;
            let start = file[..at].iter().rposition(|byte| *byte == b'\n').map_or(0, |end| end + 1);
            let end = file[at..].iter().position(|byte| *byte == b'\n').map_or(file.len(), |end| at + end + 1);
            let line = file[start..end].to_vec();
            let what = match self.chance.below(5) {
                0 => {
                    file.truncate(at);
                    format!("ends at {at}")
                }
                1 => {
                    file[at] = self.chance.next() as u8;
                    format!("has {:02X} at {}", file[at], at - start)
                }
                2 => {
                    file.drain(start..end);
                    "is gone".to_owned()
                }
                3 => {
                    // A number is another one.
                    let digits: Vec<usize> = (0..file.len()).filter(|at| file[*at].is_ascii_digit()).collect();
                    let Some(at) = digits.get(self.chance.below(digits.len().max(1) as u32) as usize) else { continue };
                    file[*at] = b'0' + self.chance.below(10) as u8;
                    format!("goes on and {} is at {at}", char::from(file[*at]))
                }
                _ => {
                    file.splice(start..start, line.iter().copied());
                    "is there twice".to_owned()
                }
            };
            let line = String::from_utf8_lossy(&line[..line.len().min(40)]).into_owned();
            samples.push(Sample { file, is_damaged: true, of: format!("{path}, where {line:?} {what}") });
        }
        samples
    }
}

/// The key of a line, and what has to be there.
type Line = (&'static str, Fits);

#[derive(Clone, Copy)]
enum Fits {
    Text,
    /// One of the five words for a side.
    Side,
    /// Numbers that are at most this.
    UpTo(u32),
}

const HEADER: [Line; 2] = [("Filetype", Fits::Text), ("Version", Fits::UpTo(u32::MAX))];
const ENTRY: [Line; 6] = [
    ("Name", Fits::Text),
    ("Min butthurt", Fits::UpTo(255)),
    ("Max butthurt", Fits::UpTo(255)),
    ("Min level", Fits::UpTo(255)),
    ("Max level", Fits::UpTo(255)),
    ("Weight", Fits::UpTo(255)),
];
const ANIMATION: [Line; 10] = [
    ("Width", Fits::UpTo(128)),
    ("Height", Fits::UpTo(64)),
    ("Passive frames", Fits::UpTo(255)),
    ("Active frames", Fits::UpTo(255)),
    ("Frames order", Fits::UpTo(255)),
    ("Active cycles", Fits::UpTo(255)),
    ("Frame rate", Fits::UpTo(127)),
    ("Duration", Fits::UpTo(65_535)),
    ("Active cooldown", Fits::UpTo(65_535)),
    ("Bubble slots", Fits::UpTo(20)),
];
const BUBBLE: [Line; 8] = [
    ("Slot", Fits::UpTo(255)),
    ("X", Fits::UpTo(255)),
    ("Y", Fits::UpTo(255)),
    ("Text", Fits::Text),
    ("AlignH", Fits::Side),
    ("AlignV", Fits::Side),
    ("StartFrame", Fits::UpTo(255)),
    ("EndFrame", Fits::UpTo(255)),
];

/// Whether the lines are those of the header, those of `start` and then those of `each` again and again, and every number is one
/// that fits.
///
/// From the first line that is not so, Momentum reads no more, or takes what it can of the number, and keeps half a bubble.
/// Ours leaves out what is wrong and reads the rest. So there is nothing to compare.
fn is_in_order(file: &[u8], start: &[Line], each: &[Line]) -> bool {
    let Ok(text) = std::str::from_utf8(file) else { return false };
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
    let is_good = |(line, (key, fits)): (&&str, &Line)| {
        let Some(value) = line.strip_prefix(key).and_then(|rest| rest.strip_prefix(": ")) else { return false };
        match fits {
            Fits::Text => !value.contains(|letter: char| letter.is_control()),
            Fits::Side => ["Left", "Right", "Top", "Bottom", "Center"].contains(&value),
            Fits::UpTo(most) => value.split(' ').all(|word| word.parse::<u32>().is_ok_and(|number| number <= *most)),
        }
    };
    let start = HEADER.iter().chain(start);
    let is_whole = lines.len().checked_sub(start.clone().count()).is_some_and(|rest| rest % each.len() == 0);
    is_whole && lines.iter().zip(start.chain(each.iter().cycle())).all(is_good)
}

/// Two things that ours reads in its own way. After a slot that is not the next one Momentum forgets the rest, and for ours
/// it is one more slot. An active part that plays 0 times ends after a step there, and plays once here.
fn has_the_same_meaning(meta: &[u8]) -> bool {
    let text = String::from_utf8_lossy(meta);
    let mut next = 0;
    text.lines().filter_map(|line| line.strip_prefix("Slot: ")?.parse::<u32>().ok()).all(|slot| {
        let is_good = slot == next || slot + 1 == next;
        next = slot + 1;
        is_good
    }) && !text.contains("Active cycles: 0\n")
}

fn line(shown: &Value) -> String {
    let word = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    let mut line = ["at", "name", "y", "picture"].map(|key| word(&shown[key])).join(" ");
    if let Some(bubble) = shown.get("bubble") {
        for key in ["x", "y", "across", "along"] {
            write!(line, " {}", word(&bubble[key])).expect("a text can grow");
        }
        write!(line, " {:?}", bubble["text"].as_str().expect("a text")).expect("a text can grow");
    }
    theirs::as_ours(&line)
}

fn walk(folder: &Path, files: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(folder).expect("the folder is there").flatten();
    let mut entries: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn from_hex(digits: &str) -> Vec<u8> {
    let digit = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).expect("the oracle writes hex");
    (0..digits.len()).step_by(2).map(digit).collect()
}

/// The same numbers for the same seed.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut number = self.0;
        number = (number ^ number >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        number = (number ^ number >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        number ^ number >> 31
    }

    fn below(&mut self, end: u32) -> u32 {
        (self.next() % u64::from(end)) as u32
    }
}
