// SPDX-License-Identifier: GPL-3.0-only

//! The same bytes of a board here and in the apps of Momentum, and the same grey here and in another program.

use oxiflipper_dither::bitmap::{self, HEIGHT, Moment};
use oxiflipper_dither::{ALARM, BYTES, Dither, Orientation, Picture, Rows, Said, Settings, Text, WIDTH, Way};
use oxiflipper_files::Writer;
use oxiflipper_golden::{Case, Golden, open};

const MOMENT: Moment = Moment { year: 2026, month: 3, day: 9, hour: 7, minute: 5, second: 41 };

fn receive<const ROWS: usize>(line: &[u8]) -> Picture<ROWS> {
    let mut rows = Rows::new();
    let mut picture = Picture::new();
    for row in line.iter().filter_map(|byte| rows.feed(*byte)) {
        picture.put(&row);
    }
    picture
}

/// The display as its rows of bytes, from the top.
fn screen(is_dark: impl Fn(usize, usize) -> bool) -> Vec<u8> {
    let byte = |at: usize| (0..8).fold(0, |byte, x| byte << 1 | u8::from(is_dark(at % BYTES * 8 + x, at / BYTES)));
    (0..HEIGHT * BYTES).map(byte).collect()
}

fn photo(is_dark: impl Fn(usize, usize) -> bool) -> Vec<u8> {
    let rows = (0..HEIGHT).flat_map(|at| bitmap::row(at, &is_dark));
    bitmap::HEADER.into_iter().chain(rows).collect()
}

fn find<'a>(file: &'a Golden, name: &str) -> &'a Case {
    file.cases().iter().find(|case| case.name() == name).expect("it is recorded")
}

#[test]
fn camera_suite_shows_the_same_picture_each_way_round() {
    let file = open("apps/cameras");
    let case = find(&file, "suite");
    let picture = receive::<WIDTH>(&case.hex("line"));
    let shown: Vec<_> = case.all("shown").map(str::to_owned).collect();
    for (orientation, theirs) in Orientation::ALL.into_iter().zip(shown) {
        let ours = screen(|x, y| picture.is_shown_dark(orientation, x, y));
        let ours: String = ours.iter().map(|byte| format!("{byte:02X}")).collect();
        assert_eq!(ours, theirs, "{orientation:?}");
    }
}

/// Its own file is upside down. A viewer shows ours as the display did.
#[test]
fn camera_suite_saves_the_same_rows_the_other_way_up() {
    let file = open("apps/cameras");
    let case = find(&file, "suite");
    let picture = receive::<WIDTH>(&case.hex("line"));
    let ours = photo(|x, y| picture.is_shown_dark(Orientation::Upright, x, y));
    let theirs = case.hex("file");
    let (header, rows) = theirs.split_at(bitmap::HEADER.len());
    let turned = rows.chunks(BYTES).rev().flatten();
    assert_eq!(ours, header.iter().chain(turned).copied().collect::<Vec<_>>());
    assert_eq!(ours.len(), bitmap::LENGTH);
    assert_eq!(bitmap::name(&MOMENT), *case.quoted("name"));
}

/// Its own file is a negative.
#[test]
fn mayhem_shows_the_same_picture_and_saves_it_light_for_dark() {
    let file = open("apps/cameras");
    let case = find(&file, "mayhem");
    let picture = receive::<HEIGHT>(&case.hex("line"));
    assert_eq!(screen(|x, y| picture.is_dark(x, y)), case.hex("shown"));
    let ours = photo(|x, y| picture.is_dark(x, y));
    let theirs = case.hex("file");
    let (header, rows) = theirs.split_at(bitmap::HEADER.len());
    assert_eq!(ours, header.iter().copied().chain(rows.iter().map(|byte| !byte)).collect::<Vec<_>>());
}

#[test]
fn the_text_of_a_board_is_the_same_lines() {
    const COLUMNS: usize = 21;
    for case in open("apps/cameras").cases().iter().filter(|case| case.name().starts_with("text")) {
        let line = case.hex("line");
        let mut text = Text::new();
        let mut rows = vec![String::new()];
        for said in line.iter().filter_map(|byte| text.feed(*byte)) {
            if said == Said::End || rows.last().is_some_and(|row| row.len() == COLUMNS) {
                rows.push(String::new());
            }
            if let (Said::Letter(letter), Some(row)) = (said, rows.last_mut()) {
                row.push(letter.into());
            }
        }
        let theirs: Vec<_> = case.all("row").map(|row| row.trim_matches('"').to_owned()).collect();
        assert_eq!(rows, theirs, "{}", case.name());
        let alarms = line.iter().filter(|byte| **byte == ALARM).count();
        assert_eq!(alarms.to_string(), case.get("alarms"));
    }
}

#[test]
fn the_settings_of_camera_suite_are_the_same_file() {
    let theirs = find(&open("apps/cameras"), "suite settings").quoted("text");
    let settings = Settings::read(&theirs).expect("it is a file of theirs");
    let expected = Settings {
        orientation: Orientation::Half,
        way: Way::Stucki,
        flash: false,
        jpeg: true,
        haptic: true,
        speaker: false,
        led: true,
    };
    assert_eq!(settings, expected);
    let mut ours = [0; 256];
    let length = Writer::new(settings.lines()).fill(&mut ours);
    assert_eq!(ours[..length], theirs);
}

#[test]
fn grey_becomes_the_same_dots() {
    const WIDTH: usize = 64;
    for case in open("apps/dither").cases() {
        let grey = case.hex("grey");
        for (way, key) in [
            (Way::FloydSteinberg, "floyd-steinberg"),
            (Way::Stucki, "stucki"),
            (Way::JarvisJudiceNinke, "jarvis-judice-ninke"),
        ] {
            let mut dither = Dither::<WIDTH>::new(Some(way));
            let rows = grey.chunks(WIDTH).map(|row| dither.row(row.try_into().expect("it is whole")));
            let ours: Vec<_> = rows.flatten().collect();
            let theirs = case.hex(key);
            let differing =
                ours.iter().enumerate().filter(|(at, dot)| **dot != (theirs[at / 8] & 0x80 >> (at % 8) != 0));
            assert_eq!(differing.count(), 0, "{} {way:?}", case.name());
        }
    }
}
