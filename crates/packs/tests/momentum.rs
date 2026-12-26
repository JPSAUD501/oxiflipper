// SPDX-License-Identifier: GPL-3.0-only

//! Momentum's own code (`tools/oracle`) and ours read the same made-up packs, and show the same on the home screen.

mod support;
#[path = "support/theirs.rs"]
mod theirs;

use oxiflipper_golden::{open, unquote};
use oxiflipper_packs::{Font, Letters, Moving, Path, Size};
use support::{Files, picture, play, slides, write};
use theirs::as_ours;

/// Where ours shows something else on purpose, and what.
const DIFFERENT: &[(&str, &[&str])] = &[
    // Theirs starts again with the first picture, and plays the active part.
    (
        "coming back",
        &[
            r#"0 Walk 16 0"#,
            r#"500 Walk 16 1 1 40 Some(LeftBottom) "Hello""#,
            r#"1000 Walk 16 0 1 40 Some(LeftBottom) "Hello""#,
            r#"1500 Walk 16 2"#,
            r#"11000 Walk 16 0"#,
            r#"11500 Walk 16 1 1 40 Some(LeftBottom) "Hello""#,
            r#"12000 Walk 16 0 1 40 Some(LeftBottom) "Hello""#,
            r#"12500 Walk 16 2"#,
            r#"13000 Walk 16 0"#,
            r#"13500 Walk 16 1 1 40 Some(LeftBottom) "Hello""#,
            r#"14000 Walk 16 0 1 40 Some(LeftBottom) "Hello""#,
            r#"14500 Walk 16 2"#,
        ],
    ),
    // Theirs cannot read the animation.
    ("keys in another order", &["0 Walk 16 0", "500 Walk 16 1"]),
    // Theirs forgets what comes after the wrong one.
    ("a wrong one in the list", &["0 Any 16 0", r#"0 Walk 16 0 2 3 Some(RightTop) "Two\nlines""#, "0 Any 16 0"]),
    // Theirs cannot read the animation. Ours leaves out the bubble that is wrong.
    (
        "a wrong bubble",
        &[
            r#"0 Walk 16 0"#,
            r#"500 Walk 16 1 1 40 Some(LeftBottom) "Hello""#,
            r#"1000 Walk 16 3"#,
            r#"1500 Walk 16 4"#,
            r#"2000 Walk 16 5"#,
            r#"2500 Walk 16 3 7 8 Some(LeftCenter) "Bye""#,
            r#"3000 Walk 16 4 7 8 Some(LeftCenter) "Bye""#,
            r#"3500 Walk 16 5"#,
            r#"4000 Walk 16 0"#,
        ],
    ),
    // Theirs takes the bubble without its text, and stops when it has to draw that.
    ("a text that is too long", &["0 Walk 16 0"]),
    // Theirs cannot read the animation. Ours has the first 20.
    ("a bubble too many", &[r#"0 Walk 16 0 19 1 Some(LeftTop) "Hi""#, r#"0 Walk 16 0 0 1 Some(LeftTop) "Hi""#]),
    // Theirs divides by zero, and then always takes the first of the list, or the second when that one plays.
    ("no weights", &["0 Any 16 0", r#"0 Walk 16 0"#]),
];

#[test]
fn pictures() {
    for case in open("packs/pictures").cases() {
        let number = |key| case.get(key).parse().expect("a number");
        let size = Size::new(number("width"), number("height")).expect("it fits");
        let rows = picture(size, &case.hex("file")).expect("it is whole");
        assert_eq!(rows, case.hex("rows"), "{}", case.name());
    }
}

#[test]
fn letters() {
    let paths = Letters::ALL.map(|letters| Path::Letters { pack: "made", letters }.to_string());
    for case in open("packs/letters").cases() {
        assert!(paths.iter().any(|path| path == case.get("path")), "{}", case.name());
        let file = case.hex("font");
        let font = Font::new(&file).expect("it is whole");
        let text = String::from_utf8(case.quoted("text")).expect("it is a text");
        assert_eq!(font.line().to_string(), case.get("line"));
        assert_eq!(font.above().to_string(), case.get("above"));
        // Theirs takes the larger of it and 0, and it is never above 0.
        assert_eq!((font.below(), case.get("below")), (2, "0"));
        assert_eq!(write(&font, &text), case.hex("rows"), "{}", case.name());
        assert_eq!(font.width(&text).to_string(), case.get("width"), "{}", case.name());
    }
}

#[test]
fn icons() {
    for case in open("packs/icons").cases() {
        let files: Vec<(&str, Vec<u8>)> = case
            .all("file")
            .map(|file| file.split_once(' ').expect("a path and a file"))
            .map(|(path, digits)| (path, bytes(digits)))
            .collect();
        let find = |path: &str| files.iter().find(|(other, _)| *other == path).map(|(_, file)| file.as_slice());
        let still = find("still.bmx").map(|file| {
            let size = Size::of_icon(file).expect("it fits");
            picture(size, &file[Size::OF_ICON..]).expect("it is whole");
            format!("{} {} 0 1", size.width(), size.height())
        });
        let moving = find("moving/meta").map(|meta| Moving::read(meta).expect("it is whole")).filter(|moving| {
            (0..moving.pictures).all(|number| {
                find(&format!("moving/frame_{number:02}.bm")).is_some_and(|file| picture(moving.size, file).is_ok())
            })
        });
        let moving = moving.map(|Moving { size, per_second, pictures }| {
            format!("{} {} {per_second} {pictures}", size.width(), size.height())
        });
        assert_eq!(still.as_deref(), case.find("still"), "{}", case.name());
        assert_eq!(moving.as_deref(), case.find("moving"), "{}", case.name());
    }
}

#[test]
fn several_pictures_in_one_file() {
    for case in open("packs/slides").cases() {
        let ours = slides(&case.hex("file")).ok();
        let size = ours.as_ref().map(|(size, _)| format!("{} {}", size.width(), size.height()));
        assert_eq!(size.as_deref(), case.find("size"), "{}", case.name());
        let theirs: Vec<Vec<u8>> = case.all("rows").map(bytes).collect();
        assert_eq!(ours.map(|(_, pictures)| pictures).unwrap_or_default(), theirs, "{}", case.name());
    }
}

#[test]
fn home() {
    let golden = open("packs/home");
    for case in golden.cases() {
        let mut files = Files::new();
        for file in case.all("file") {
            let (path, text) = file.split_once(' ').expect("a path and a file");
            files.insert(path.to_owned(), unquote(text));
        }
        for pictures in case.all("pictures") {
            let (folder, count) = pictures.split_once(' ').expect("a folder and how many");
            for number in 0..count.parse().expect("a number") {
                files.insert(format!("{folder}/frame_{number}.bm"), vec![0, number]);
            }
        }
        let theirs: Vec<String> = case.all("shown").map(as_ours).collect();
        let ours = play(&files, case.get("script"));
        match DIFFERENT.iter().find(|(name, _)| *name == case.name()) {
            Some((_, expected)) => {
                assert_ne!(ours, theirs, "{} is no different", case.name());
                assert_eq!(ours, *expected, "{}", case.name());
            }
            None => assert_eq!(ours, theirs, "{}", case.name()),
        }
    }
    assert!(DIFFERENT.iter().all(|(name, _)| golden.cases().iter().any(|case| case.name() == *name)));
}

fn bytes(digits: &str) -> Vec<u8> {
    let digit = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).expect("it is hex");
    (0..digits.len()).step_by(2).map(digit).collect()
}
