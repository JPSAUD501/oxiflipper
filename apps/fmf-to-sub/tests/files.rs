// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of the files, by the keys that a person presses.

use oxiflipper_design::{Key, Turn};
use oxiflipper_fmf_to_sub::FmfToSub;
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

const SONG: &str = "Filetype: Flipper Music Format\nVersion: 0\nBPM: 240\nDuration: 32\nOctave: 5\nNotes: C, G\n";
const SAVED: &str = "/ext/subghz/Flip1.sub";
const UNFINISHED: &str = "/ext/subghz/Flip.part";

/// With the list of songs open, and this one in it.
fn stage(song: &str, old: Option<&str>) -> Stage<FmfToSub> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("/ext/apps_data/music_player/Song.fmf", song.as_bytes());
    if let Some(old) = old {
        slot.put(SAVED, old.as_bytes());
    }
    let mut stage = Stage::new(slot, Language::English, Turn::Landscape);
    stage.press(Key::Ok);
    stage
}

#[test]
fn the_one_from_before_is_there_until_the_person_gives_it_up() {
    let mut stage = stage(SONG, Some("old"));
    stage.press(Key::Ok);
    stage.wait(1_000);
    assert_eq!(stage.slot().text(SAVED), Some("old"));
    // To keep it is what OK does first.
    stage.press(Key::Ok);
    assert_eq!(stage.slot().text(SAVED), Some("old"));
    assert_eq!(stage.slot().text(UNFINISHED), None);

    stage.press(Key::Ok);
    stage.press(Key::Ok);
    stage.wait(1_000);
    stage.press(Key::Down);
    stage.press(Key::Ok);
    let new = stage.slot().text(SAVED).expect("it is replaced");
    let head = "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 433920000\n\
                Preset: FuriHalSubGhzPresetOok650Async\nProtocol: RAW\nRAW_Data: 480 -480 480 -480 ";
    assert!(new.starts_with(head), "{new}");
    assert_eq!(stage.slot().text(UNFINISHED), None);
}

#[test]
fn nothing_is_left_of_one_that_was_stopped_or_had_no_room() {
    let long = SONG.replace("C, G", &"1C, ".repeat(400));
    let mut stopped = stage(&long, None);
    stopped.press(Key::Ok);
    assert!(stopped.slot().text(UNFINISHED).is_some());
    stopped.press(Key::Back);

    let mut full = stage(&long, None);
    full.change_slot(|slot| slot.room = Some(9_000));
    full.press(Key::Ok);
    full.wait(5_000);
    for stage in [stopped, full] {
        assert_eq!(stage.slot().text(SAVED), None);
        assert_eq!(stage.slot().text(UNFINISHED), None);
    }
}
