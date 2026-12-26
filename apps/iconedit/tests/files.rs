// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of the pictures and of their files, by the keys that a person presses.

use oxiflipper_design::{Key, Turn};
use oxiflipper_iconedit::{
    IconEdit,
    album::Album,
    png::is_dark,
    read::open,
    store::{Format, Frames, Part, Target},
};
use oxiflipper_kit::{Card, Language, Stroke, Through, Trouble};
use oxiflipper_stage::{Slot, Stage};

const BACK: Key = Key::Back;
const DOWN: Key = Key::Down;
const LEFT: Key = Key::Left;
const OK: Key = Key::Ok;
const RIGHT: Key = Key::Right;
const UP: Key = Key::Up;

fn stage(files: &[(&str, &str)]) -> Stage<IconEdit> {
    let mut slot = Slot::new(Card::In(&[]));
    files.iter().for_each(|(name, text)| slot.put(name, text.as_bytes()));
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<IconEdit>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

fn names(stage: &Stage<IconEdit>) -> Vec<&str> {
    stage.slot().names().collect()
}

/// A dot in the middle of the picture that is there at first, and then the tab of the files.
const DOT: &[Key] = &[OK, OK, BACK, RIGHT, RIGHT];
/// From the first row of the files to the formats.
const SAVE: &[Key] = &[DOWN, DOWN, OK];
/// A dot, a copy of the frame, a dot beside the first one, and then the tab of the files.
const TWO_FRAMES: &[Key] = &[OK, OK, BACK, RIGHT, DOWN, OK, RIGHT, OK, BACK, RIGHT];

const ONE_DOT: &str = "#define Dot_width 10\n#define Dot_height 10\nstatic unsigned char Dot_bits[] = {\n\
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x10,0x00,0x00,0x00,\n0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00 };\n";

/// The rows of the formats, from the top.
const TO_XBM: &[Key] = &[DOWN, DOWN, OK];

#[test]
fn a_file_of_someone_else_is_only_replaced_after_a_yes() {
    let mut stage = stage(&[("dot.xbm", "not ours")]);
    press(&mut stage, DOT);
    press(&mut stage, SAVE);
    press(&mut stage, TO_XBM);
    stage.type_text("Dot");
    assert!(stage.is_typing(), "the name is taken, so another one is offered");
    press(&mut stage, &[OK]);
    assert_eq!(stage.slot().text("dot.xbm"), Some("not ours"));
    assert_eq!(names(&stage), ["Dot 2.xbm", "dot.xbm"]);

    // It is its own now, so it is written again at once.
    press(&mut stage, &[BACK, LEFT, LEFT, OK, RIGHT, OK, BACK, RIGHT, RIGHT, OK]);
    press(&mut stage, &[OK]);
    let text = stage.slot().text("Dot 2.xbm").expect("it is there");
    assert!(text.contains("0x30"), "the second dot is in the same file: {text}");
}

#[test]
fn a_name_that_another_format_took_asks_before_it_replaces() {
    let mut stage = stage(&[("Dot.c", "not ours")]);
    press(&mut stage, DOT);
    press(&mut stage, SAVE);
    press(&mut stage, TO_XBM);
    stage.type_text("Dot");
    assert_eq!(stage.slot().text("Dot.xbm"), Some(ONE_DOT));
    // From the message to the files, and then C, which is over XBM.
    press(&mut stage, &[BACK, OK, UP, OK]);
    // The first answer keeps it.
    press(&mut stage, &[OK]);
    assert_eq!(stage.slot().text("Dot.c"), Some("not ours"));
    press(&mut stage, &[OK, UP, OK]);
    assert!(stage.slot().text("Dot.c").is_some_and(|text| text.contains("I_Dot")));
}

#[test]
fn a_full_card_leaves_the_animation_that_was_there() {
    let mut stage = stage(&[]);
    press(&mut stage, TWO_FRAMES);
    press(&mut stage, SAVE);
    press(&mut stage, &[DOWN, OK]);
    stage.type_text("Walk");
    let files = ["Walk/A_Walk_0.png", "Walk/A_Walk_1.png", "Walk/frame_rate"];
    assert_eq!(names(&stage), files);

    // Another frame, and no room for a PNG.
    press(&mut stage, &[BACK, LEFT, UP, UP, UP, UP, UP, UP, OK]);
    press(&mut stage, &[BACK, RIGHT, OK]);
    stage.change_slot(|slot| slot.room = Some(20));
    press(&mut stage, &[OK]);
    assert_eq!(names(&stage), files);

    stage.change_slot(|slot| slot.room = None);
    press(&mut stage, &[BACK, OK]);
    assert_eq!(names(&stage), [files[0], files[1], "Walk/A_Walk_2.png", files[2]]);
    assert_eq!(stage.slot().text("Walk/frame_rate"), Some("4"));
}

#[test]
fn an_animation_asks_before_it_takes_the_names_of_another() {
    let theirs = [("Walk_1.bmx", "not ours"), ("Walk_7.bmx", "not ours")];
    let mut stage = stage(&theirs);
    // An empty frame, a copy of it with a dot, and then all of them as BMX.
    press(&mut stage, &[RIGHT, DOWN, OK, OK, BACK, RIGHT]);
    press(&mut stage, SAVE);
    press(&mut stage, &[DOWN, DOWN, DOWN, DOWN, OK]);
    stage.type_text("Walk");
    assert_eq!(names(&stage), ["Walk_1.bmx", "Walk_7.bmx"]);

    // There is only room for the first frame, which is packed better, and it does not stay alone.
    stage.change_slot(|slot| slot.room = Some(16));
    press(&mut stage, &[DOWN, DOWN, OK]);
    assert_eq!(names(&stage), ["Walk_1.bmx", "Walk_7.bmx"]);
    assert_eq!(stage.slot().text("Walk_1.bmx"), Some("not ours"));

    stage.change_slot(|slot| slot.room = None);
    press(&mut stage, &[BACK, OK, DOWN, DOWN, OK]);
    assert_eq!(names(&stage), ["Walk_0.bmx", "Walk_1.bmx", "Walk_7.bmx"]);
    assert_ne!(stage.slot().text("Walk_1.bmx"), Some("not ours"));
    assert_eq!(stage.slot().text("Walk_7.bmx"), Some("not ours"));
}

#[test]
fn what_was_not_saved_is_there_the_next_time() {
    let mut first = stage(&[]);
    press(&mut first, TWO_FRAMES);
    press(&mut first, &[BACK]);
    assert!(first.has_left());
    let slot = first.slot().clone();

    let mut second = Stage::<IconEdit>::new(slot, Language::English, Turn::Landscape);
    press(&mut second, &[OK, RIGHT, RIGHT]);
    press(&mut second, SAVE);
    press(&mut second, &[DOWN, DOWN, OK]);
    second.type_text("Walk");
    // Once all of it has a place of its own, nothing waits any more.
    assert_eq!(names(&second), ["Walk.c"]);
    let text = second.slot().text("Walk.c").expect("it is there");
    assert!(text.contains("_I_Walk_1[]") && text.contains(".frame_count=2,.frame_rate=4"), "{text}");
}

#[test]
fn one_that_waits_is_not_lost_when_it_is_opened_from_the_list() {
    let mut first = stage(&[]);
    press(&mut first, DOT);
    press(&mut first, &[BACK]);
    let slot = first.slot().clone();
    let before = slot.text("Unsaved.c").expect("it waits").to_owned();

    let mut second = Stage::<IconEdit>::new(slot, Language::English, Turn::Landscape);
    // The changes may go, and then the same picture is chosen.
    press(&mut second, &[OK, RIGHT, RIGHT, DOWN, OK, DOWN, OK, OK]);
    assert_eq!(second.slot().text("Unsaved.c"), Some(before.as_str()));
    press(&mut second, &[OK, BACK]);
    assert!(second.has_left());
    assert_eq!(second.slot().text("Unsaved.c"), Some(before.as_str()));
}

#[test]
fn a_save_over_the_one_that_waits_stays_there() {
    let mut first = stage(&[]);
    press(&mut first, DOT);
    press(&mut first, &[BACK]);

    let mut second = Stage::<IconEdit>::new(first.slot().clone(), Language::English, Turn::Landscape);
    press(&mut second, &[OK, RIGHT, RIGHT, UP, OK]);
    second.type_text("Unsaved");
    // To C, and the last answer replaces it.
    press(&mut second, &[UP, UP, OK, DOWN, OK, DOWN, DOWN, OK]);
    let text = second.slot().text("Unsaved.c").expect("it is there");
    assert!(text.starts_with("#include"), "{text}");
}

#[test]
fn a_picture_from_elsewhere_does_not_replace_one_with_its_name() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("Dot.xbm", b"not ours");
    slot.choose("/ext/pictures/Dot.xbm", ONE_DOT.as_bytes());
    let mut stage = Stage::<IconEdit>::with_file(slot, "/ext/pictures/Dot.xbm", Language::English, Turn::Landscape);
    press(&mut stage, &[OK, BACK, RIGHT, RIGHT]);
    press(&mut stage, SAVE);
    press(&mut stage, TO_XBM);
    assert_eq!(stage.slot().text("Dot.xbm"), Some("not ours"));
    press(&mut stage, &[DOWN, DOWN, OK]);
    assert!(stage.slot().text("Dot.xbm").is_some_and(|text| text.contains("Dot_bits")));
}

#[test]
fn one_frame_of_many_does_not_count_as_all_of_them() {
    let mut stage = stage(&[]);
    press(&mut stage, TWO_FRAMES);
    press(&mut stage, SAVE);
    press(&mut stage, &[RIGHT, DOWN, DOWN, OK]);
    stage.type_text("Walk");
    assert!(stage.slot().text("Walk.c").is_some_and(|text| text.contains(".frame_count=1")));
    press(&mut stage, &[BACK, BACK]);
    assert!(stage.has_left());
    assert_eq!(names(&stage), ["Unsaved.c", "Walk.c"]);
}

#[test]
fn nobody_leaves_without_a_card_and_without_knowing() {
    let mut stage = stage(&[]);
    press(&mut stage, DOT);
    stage.change_slot(|slot| slot.trouble = Some(Trouble::NoCard));
    press(&mut stage, &[BACK]);
    assert!(!stage.has_left());
    // With a card again, it is kept after all.
    stage.change_slot(|slot| slot.trouble = None);
    press(&mut stage, &[OK, BACK]);
    assert!(stage.has_left());
    assert_eq!(names(&stage), ["Unsaved.c"]);
}

#[test]
fn an_animation_gets_to_the_computer_whole() {
    let icon = "const uint8_t _I_Two_0[] = { 0x00, 0x36, 0x7f, 0x7f, 0x3e, 0x1c, 0x08};\n\
        const uint8_t _I_Two_1[] = { 0x00, 0x00, 0x36, 0x3e, 0x1c, 0x08, 0x00};\n\
        const Icon I_Two = {.width=7,.height=6,.frame_count=2,.frame_rate=5};\n";
    let mut stage = stage(&[("Two.c", icon)]);
    let mut album = Album::default();
    open(&mut stage.slot().clone(), "Two.c", &mut album, is_dark).expect("it opens");
    let target = Target { album: &album, place: "", name: "Two", format: Format::Png, frames: Frames::All };
    let mut all = String::new();
    target.type_out(Part::Picture, &mut |letter| {
        all.push(letter);
        true
    });

    stage.connect(Through::Cable, true);
    press(&mut stage, &[RIGHT, RIGHT, DOWN, OK, OK, BACK, RIGHT, RIGHT, DOWN, DOWN, OK, DOWN, OK, DOWN, OK]);
    stage.wait(60_000);
    let typed = stage.typed().iter().map(|stroke| match stroke {
        Stroke::Letter(letter) => *letter,
        other => panic!("{other:?} is no letter"),
    });
    assert_eq!(typed.collect::<String>(), all);
}
