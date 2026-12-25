// SPDX-License-Identifier: GPL-3.0-only

//! No file stops the device, whatever is in it. Each of these starts from a good one, or nothing of it would be read.

mod support;

use oxiflipper_golden::{Case, open, unquote};
use oxiflipper_packs::{Font, Moving, Size};
use proptest::prelude::*;
use support::{Files, picture, play, slides, write};

/// What happens to a file: some bytes become others, and then it ends somewhere.
#[derive(Clone, Debug)]
struct Damage {
    changes: Vec<(prop::sample::Index, u8)>,
    end: Option<prop::sample::Index>,
}

fn damage() -> impl Strategy<Value = Damage> {
    let changes = prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..6);
    (changes, any::<Option<prop::sample::Index>>()).prop_map(|(changes, end)| Damage { changes, end })
}

impl Damage {
    fn to(&self, file: &mut Vec<u8>) {
        if file.is_empty() {
            return;
        }
        for (at, byte) in &self.changes {
            let at = at.index(file.len());
            file[at] = *byte;
        }
        if let Some(end) = self.end {
            file.truncate(end.index(file.len()));
        }
    }
}

fn case(name: &'static str) -> impl Strategy<Value = Case> {
    let golden = open(name);
    let count = golden.cases().len();
    (0..count).prop_map(move |at| {
        let old = &golden.cases()[at];
        let mut case = Case::new(old.name());
        old.fields().for_each(|(key, value)| case.add(key, value));
        case
    })
}

proptest! {
    #[test]
    fn a_picture(case in case("packs/pictures"), damage in damage(), width in 0_u32..200, height in 0_u32..100) {
        let mut file = case.hex("file");
        damage.to(&mut file);
        if let Ok(size) = Size::new(width, height) {
            let _ = picture(size, &file);
        }
        let _ = Size::of_icon(&file);
        let _ = Moving::read(&file);
    }

    #[test]
    fn several_pictures(case in case("packs/slides"), damage in damage()) {
        let mut file = case.hex("file");
        damage.to(&mut file);
        let _ = slides(&file);
    }

    #[test]
    fn letters(case in case("packs/letters"), damage in damage(), text in ".*") {
        let mut file = case.hex("font");
        damage.to(&mut file);
        if let Ok(font) = Font::new(&file) {
            let all: String = ('\0'..'\u{200}').chain('\u{2000}'..'\u{2100}').collect();
            write(&font, &all);
            write(&font, &text);
            font.width(&text);
        }
    }

    #[test]
    fn a_home_screen(case in case("packs/home"), damages in prop::collection::vec(damage(), 2)) {
        let mut files = Files::new();
        for (file, damage) in case.all("file").zip(damages.iter().cycle()) {
            let (path, text) = file.split_once(' ').expect("a path and a file");
            let mut text = unquote(text);
            damage.to(&mut text);
            files.insert(path.to_owned(), text);
        }
        for pictures in case.all("pictures") {
            let (folder, _) = pictures.split_once(' ').expect("a folder and how many");
            files.extend((0..=255).map(|number| (format!("{folder}/frame_{number}.bm"), Vec::new())));
        }
        play(&files, case.get("script"));
    }
}
