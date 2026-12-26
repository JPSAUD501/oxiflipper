// SPDX-License-Identifier: GPL-3.0-only

//! The files of recorded cases, opened by the crate of their family.

use oxiflipper_golden::Case;
use oxiflipper_known_cards::{Known, Memory};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::blocks;
use oxiflipper_nfc::file::load;

/// A case has a whole file, or the lines that are different from the last one that has.
#[derive(Default)]
pub struct Files {
    whole: String,
}

impl Files {
    pub fn next(&mut self, case: &Case) -> String {
        if case.find("file").is_some() {
            self.whole = String::from_utf8(case.quoted("file")).expect("it is text");
        }
        let mut file = self.whole.clone();
        for line in case.all("with") {
            let (key, _) = line.split_once(": ").expect("a line has a key");
            let start = file.find(&format!("\n{key}: ")).expect("the line is there") + 1;
            let end = start + file[start..].find('\n').expect("a line ends");
            file.replace_range(start..end, line);
        }
        file
    }
}

/// Shows who knows the card of an `.nfc` file.
pub fn look<T>(file: &str, see: impl FnOnce(Option<Known<'_>>) -> T) -> T {
    let kind = file.lines().find_map(|line| line.strip_prefix("Device type: ")).expect("a file has a kind");
    let kind = Protocol::named(kind).expect("the kind is known");
    let text = file.as_bytes();
    match kind {
        Protocol::Ultralight => {
            let mut card = oxiflipper_ultralight::Card::new();
            load(text, kind, &mut oxiflipper_ultralight::Loading::new(&mut card)).expect("it opens");
            see(Known::new(Memory::Ultralight(&card)))
        }
        Protocol::Desfire => {
            let mut room = [0; 8192];
            let mut loading = oxiflipper_desfire::Loading::new(oxiflipper_desfire::Memory::new(&mut room));
            load(text, kind, &mut loading).expect("it opens");
            see(Known::new(Memory::Desfire(loading.memory())))
        }
        Protocol::Felica => {
            let mut card: oxiflipper_felica::Card<[u8; 4096]> = oxiflipper_felica::Card::new();
            load(text, kind, &mut oxiflipper_felica::Loading::new(&mut card)).expect("it opens");
            see(Known::new(Memory::Felica(&card)))
        }
        Protocol::St25tb => {
            let mut loading = oxiflipper_st25tb::Loading::default();
            load(text, kind, &mut loading).expect("it opens");
            see(Known::new(Memory::St25tb(&loading.into_memory())))
        }
        Protocol::Iso14443_4a => {
            let mut loading = blocks::Loading::default();
            load(text, kind, &mut loading).expect("it opens");
            see(Known::new(Memory::Type4(&loading.card().expect("it is whole").ats)))
        }
        other => panic!("there is no {other:?} here"),
    }
}

/// The bytes of a text such as `A0 00` or `A000`.
pub fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.chars().filter_map(|digit| digit.to_digit(16)).map(|digit| digit as u8).collect();
    digits.as_chunks::<2>().0.iter().map(|pair| pair[0] << 4 | pair[1]).collect()
}
