// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Pitch};
use oxiflipper_stage::{Slot, Stage};

use super::MusicPlayer;

/// Three notes of 428.571 ms and a rest of as much.
const SONG: &str = "Three:d=4,o=5,b=140:c,d,e,p";

fn stage() -> Stage<MusicPlayer> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("Three.txt", SONG.as_bytes());
    Stage::with_file(slot, "Three.txt", Language::English, Turn::Landscape)
}

#[test]
fn a_song_is_on_time_however_long_it_plays() {
    let mut stage = stage();
    stage.wait(60_000);
    let notes: Vec<_> = stage.heard().iter().filter(|heard| heard.note.pitch.0 > 0).collect();
    assert!(notes.len() > 100);
    let first = notes[0].from;
    for (at, heard) in notes.iter().enumerate() {
        let (round, note) = (at as f64 / 3.0, at % 3);
        let due = round.floor() * (4.0 * 60_000.0 / 140.0 + 10.0) + note as f64 * 60_000.0 / 140.0;
        assert!((f64::from(heard.from - first) - due).abs() <= 1.0, "note {at} is at {}, not {due}", heard.from);
        assert_eq!(heard.note.pitch, Pitch::key([72, 74, 76][note]));
    }
}

#[test]
fn after_a_pause_it_goes_on_with_the_note_that_was_on() {
    let mut stage = stage();
    stage.wait(500);
    stage.tap(Key::Ok);
    assert!(!stage.is_sounding());
    let before = stage.heard().len();
    let last = stage.heard()[before - 1].note.pitch;
    stage.wait(5_000);
    assert_eq!(stage.heard().len(), before);
    stage.press(Key::Ok);
    assert_eq!(stage.heard()[before].note.pitch, last);
}
