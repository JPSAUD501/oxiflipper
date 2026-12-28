// SPDX-License-Identifier: GPL-3.0-only

//! What is drawn, saved, typed and opened, beside what Momentum's IconEdit does.

use std::{io::Cursor, sync::LazyLock};

use oxiflipper_design::{Key, Touch};
use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_iconedit::{
    album::{Album, Bitmap, Dot, Size},
    pen::{Pen, Tool},
    png::{Color, is_dark},
    read::{Opened, open as read},
    store::{Format, Frames, Own, Part, Target},
};
use oxiflipper_kit::{Card, Files};
use oxiflipper_stage::Slot;

fn cases(start: &str) -> Vec<&'static Case> {
    static GOLDEN: LazyLock<Golden> = LazyLock::new(|| open("apps/iconedit"));
    let cases: Vec<&Case> = GOLDEN.cases().iter().filter(|case| case.name().starts_with(start)).collect();
    assert!(!cases.is_empty(), "nothing was recorded for {start}");
    cases
}

fn dot(case: &Case, field: &str) -> Dot {
    let (x, y) = case.get(field).split_once(' ').expect("two numbers");
    (x.parse().expect("a number"), y.parse().expect("a number"))
}

fn size(case: &Case) -> Size {
    let (width, height) = dot(case, "size");
    Size { width: width as u16, height: height as u16 }
}

/// As the recorder writes them.
fn rows(bitmap: Bitmap<'_>) -> String {
    let Size { width, height } = bitmap.size;
    let row = |y: i32| (0..width.into()).filter(|x| bitmap.is_dark((*x, y))).fold(0_u128, |row, x| row | 1 << x);
    (0..height.into()).map(|y| format!("{:x}", row(y))).collect::<Vec<_>>().join(" ")
}

/// The frames of this case, with the open one.
fn album(case: &Case) -> Album {
    let mut album = Album::NEW;
    album.clear(size(case));
    for (at, frame) in case.all("frame").enumerate() {
        if at > 0 {
            album.add(false);
        }
        for (y, row) in (0..).zip(frame.split(' ')) {
            let row = u128::from_str_radix(row, 16).expect("a row");
            (0..128).filter(|x| row & 1 << x != 0).for_each(|x| album.set((x, y), true));
        }
    }
    album.rate = case.get("rate").parse().expect("a speed");
    album.go_to(case.find("current").map_or(0, |at| at.parse().expect("a frame")));
    album
}

fn tool(name: &str) -> Tool {
    match name {
        "pixel" => Tool::Dots,
        "line" => Tool::Line,
        "circle" => Tool::Circle,
        "rectangle" => Tool::Box,
        other => panic!("no tool is called {other}"),
    }
}

#[test]
fn a_shape_has_the_same_dots() {
    for (start, tool, first) in [("line ", Tool::Line, "first"), ("circle ", Tool::Circle, "center")] {
        for case in cases(start) {
            let mut album = Album::NEW;
            album.clear(size(case));
            tool.draw(dot(case, first), dot(case, "second"), &mut |dot| album.set(dot, true));
            assert_eq!(rows(album.current()), case.get("rows"), "{}", case.name());
        }
    }
}

#[test]
fn the_same_keys_draw_the_same() {
    for case in cases("keys ") {
        let mut album = Album::NEW;
        album.clear(size(case));
        let mut pen = Pen::new(tool(case.get("tool")), album.size());
        for letter in case.get("keys").chars() {
            let key = match letter {
                'U' => Key::Up,
                'D' => Key::Down,
                'L' => Key::Left,
                'R' => Key::Right,
                _ => Key::Ok,
            };
            pen.touch(Touch::Press(key), &mut album);
            pen.touch(Touch::Release(key), &mut album);
        }
        assert_eq!(rows(album.current()), case.get("rows"), "{}", case.name());
    }
}

/// Every dot as red, green, blue and how solid it is, by a reader that is not ours.
fn pixels(png: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut decoder = png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().expect("a PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("a small one")];
    let info = reader.next_frame(&mut pixels).expect("a whole PNG");
    reader.finish().expect("its end is right");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (info.width, info.height, pixels)
}

fn bytes(slot: &mut Slot, name: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let mut piece = [0; 100];
        let from = bytes.len() as u32;
        let count = slot.read(name, from, &mut piece).unwrap_or_else(|trouble| panic!("{name}: {trouble:?}"));
        if count == 0 {
            return bytes;
        }
        bytes.extend_from_slice(&piece[..count]);
    }
}

fn target<'a>(album: &'a Album, name: &'a str, format: Format, frames: Frames) -> Target<'a> {
    Target { album, place: "", name, format, frames }
}

fn format(name: &str) -> Format {
    let ending = name.split(' ').nth(1).expect("a format");
    Format::ALL.into_iter().find(|format| format.ending()[1..] == *ending).expect("a format that we know")
}

#[test]
fn a_file_has_the_same_in_it() {
    for case in cases("save ") {
        let mut slot = Slot::new(Card::In(&[]));
        let album = album(case);
        let frames = if case.name().contains("animation") { Frames::All } else { Frames::One(album.open()) };
        let format = format(case.name());
        let mut own = Own::NONE;
        let saved = target(&album, case.get("name"), format, frames).save(&mut slot, &mut own, false);
        saved.unwrap_or_else(|trouble| panic!("{}: {trouble:?}", case.name()));

        let file = String::from_utf8(case.quoted("file")).expect("a name");
        // With ten frames theirs are not in order by name, so ours have a digit more.
        let file = if case.all("frame").count() > 9 { file.replace("_0.png", "_00.png") } else { file };
        let ours = bytes(&mut slot, &file);
        match (case.find("text"), format) {
            (Some(_), _) => assert_eq!(ours, case.quoted("text"), "{}", case.name()),
            (None, Format::Png) => assert_eq!(pixels(&ours), pixels(&case.hex("bytes")), "{}", case.name()),
            _ => assert_eq!(ours, case.hex("bytes"), "{}", case.name()),
        }
    }
}

fn unhex(text: &str) -> Vec<u8> {
    let digits: String = text.lines().collect();
    (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16).expect("a byte")).collect()
}

#[test]
fn a_computer_gets_the_same_letters() {
    for case in cases("type ") {
        let mut album = album(case);
        if case.name().contains("second frame") {
            album.go_to(1);
        }
        let frames = if case.name().contains("animation") { Frames::All } else { Frames::One(album.open()) };
        let format = format(case.name());
        let has_name = matches!(format, Format::Png | Format::Bmx) && !case.name().contains("without its name");
        let target = target(&album, case.get("name"), format, frames);
        let mut ours = String::new();
        for part in [Part::Name, Part::Picture].into_iter().skip(usize::from(!has_name)) {
            target.type_out(part, &mut |letter| {
                ours.push(letter);
                true
            });
        }
        let theirs = String::from_utf8(case.quoted("text")).expect("a text");
        if format != Format::Png {
            assert_eq!(ours, theirs, "{}", case.name());
            continue;
        }
        // Ours has fewer bytes for the same dots, in lines that are as long.
        let (ours, theirs) = (ours.split("\n\n"), theirs.split("\n\n"));
        assert_eq!(ours.clone().count(), theirs.clone().count(), "{}", case.name());
        for (ours, theirs) in ours.zip(theirs) {
            if theirs.starts_with("89504e47") {
                assert_eq!(pixels(&unhex(ours)), pixels(&unhex(theirs)), "{}", case.name());
                let mut lines = ours.lines().rev();
                assert!(lines.next().is_some_and(|last| last.len() <= 128), "{}", case.name());
                assert!(lines.all(|line| line.len() == 128), "{}", case.name());
            } else {
                assert_eq!(ours, theirs, "{}", case.name());
            }
        }
    }
}

/// Momentum's IconEdit does not look at what is clear.
fn is_black(color: Color) -> bool {
    matches!(color, Color { red: 0, green: 0, blue: 0, .. })
}

fn open_bytes(name: &str, bytes: &[u8], rule: fn(Color) -> bool) -> (Album, Opened) {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(name, bytes);
    let mut album = Album::NEW;
    let opened = read(&mut slot, name, &mut album, rule).unwrap_or_else(|fault| panic!("{name}: {fault:?}"));
    (album, opened)
}

#[test]
fn a_file_of_any_kind_opens_with_the_same_dots() {
    for case in cases("open ") {
        let (album, opened) = open_bytes("some file", &case.hex("bytes"), is_black);
        assert_eq!(album.size(), size(case), "{}", case.name());
        assert_eq!(rows(album.current()), case.get("rows"), "{}", case.name());
        assert_eq!(opened.is_whole, !case.name().contains("cut short"), "{}", case.name());
    }
}

/// Its last rows are those from 28 KB before, which is further than there is memory for.
#[test]
fn a_png_that_copies_from_far_back_opens() {
    let mut noise = 1_u32;
    let mut pixels = Vec::new();
    for _ in 0..56 * 128 {
        noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let light = if noise >> 30 & 1 == 1 { 0x80 } else { 0 };
        pixels.extend(noise.to_be_bytes()[..3].iter().map(|part| part & 0x7F | light));
        pixels.push(0xFF);
    }
    pixels.extend_from_within(..8 * 128 * 4);
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, 128, 64);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::High);
    encoder.set_filter(png::Filter::NoFilter);
    encoder.write_header().expect("a head").write_image_data(&pixels).expect("rows");
    assert!(file.len() < pixels.len() - 3000, "nothing is copied");

    let (album, opened) = open_bytes("some file", &file, is_dark);
    assert!(opened.is_whole);
    let is_dark = |dot: &[u8]| is_dark(Color { red: dot[0], green: dot[1], blue: dot[2], alpha: dot[3] });
    let theirs = pixels.chunks(128 * 4).map(|row| {
        let row = (0..).zip(row.chunks(4)).filter(|(_, dot)| is_dark(dot)).fold(0_u128, |row, (x, _)| row | 1 << x);
        format!("{row:x}")
    });
    assert_eq!(rows(album.current()), theirs.collect::<Vec<_>>().join(" "));
}

#[test]
fn what_nobody_sees_in_a_png_is_light() {
    let case = cases("open png clear black is dark")[0];
    let (album, _) = open_bytes("some file", &case.hex("bytes"), is_dark);
    assert_eq!(rows(album.current()), "a9 14a 54 a5 12a 152 95");
}

#[test]
fn the_code_that_momentum_saves_opens_with_its_frames_and_its_speed() {
    for case in cases("save c ") {
        let (album, opened) = open_bytes("some file", &case.quoted("text"), is_dark);
        assert_eq!((opened.format, opened.is_whole), (Format::C, true), "{}", case.name());
        let is_animation = case.name().contains("animation");
        let frames: Vec<&str> = case.all("frame").take(if is_animation { usize::MAX } else { 1 }).collect();
        let ours: Vec<String> = (0..album.count()).map(|at| rows(album.frame(at))).collect();
        assert_eq!(ours, frames, "{}", case.name());
        assert!(!is_animation || album.rate.to_string() == case.get("rate"), "{}", case.name());
    }
}

#[test]
fn an_animation_that_momentum_saved_opens_from_any_of_its_frames() {
    let mut slot = Slot::new(Card::In(&[]));
    for case in cases("save png animation walk") {
        let name = String::from_utf8(case.quoted("file")).expect("a name");
        slot.put(&name, &case.find("text").map_or_else(|| case.hex("bytes"), |_| case.quoted("text")));
    }
    let case = cases("save png animation walk")[0];
    let mut album = Album::NEW;
    let opened = read(&mut slot, "walk/A_walk_1.png", &mut album, is_dark).expect("it opens");
    assert_eq!((opened.is_folder, opened.is_whole, opened.is_ours), (true, true, true));
    assert_eq!((album.count(), album.open(), album.rate), (3, 1, 7));
    let ours: Vec<String> = (0..album.count()).map(|at| rows(album.frame(at))).collect();
    assert_eq!(ours, case.all("frame").collect::<Vec<_>>());
}
