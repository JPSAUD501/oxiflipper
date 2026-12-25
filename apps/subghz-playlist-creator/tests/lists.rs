// SPDX-License-Identifier: GPL-3.0-only

//! What becomes of a playlist, by the keys that a person presses.

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_subghz_playlist_creator::PlaylistCreator;

const FILE: &str = "/ext/subghz/playlist/Evening.txt";
const LIST: &str = "# When I come home\nsub: /ext/subghz/Gate.sub\n# and then\nsub: /ext/subghz/Light.sub\n\
                    sub: /ext/subghz/Blind.sub";

fn stage() -> Stage<PlaylistCreator> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(FILE, LIST.as_bytes());
    slot.put("/ext/subghz/Fan.sub", b"");
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<PlaylistCreator>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

/// Opens the list, and takes its first signal one place down.
const MOVE: &[Key] = &[Key::Down, Key::Ok, Key::Ok, Key::Ok, Key::Ok, Key::Down, Key::Ok];
const MOVED: &str = "# When I come home\nsub: /ext/subghz/Light.sub\n# and then\nsub: /ext/subghz/Gate.sub\n\
                     sub: /ext/subghz/Blind.sub\n";

#[test]
fn the_notes_of_a_person_stay_where_they_are() {
    let mut stage = stage();
    press(&mut stage, MOVE);
    // Under the last signal is the row to add one, and then the one to save.
    press(&mut stage, &[Key::Down, Key::Down, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().text(FILE), Some(MOVED));
}

#[test]
fn a_change_is_not_lost_on_the_way_back_nor_on_a_full_card() {
    let mut stage = stage();
    press(&mut stage, MOVE);
    stage.change_slot(|slot| slot.room = Some(10));
    press(&mut stage, &[Key::Back, Key::Ok]);
    assert_eq!(stage.slot().text(FILE), Some(LIST));
    // Back to the list as it was changed, and it is asked again.
    stage.change_slot(|slot| slot.room = None);
    press(&mut stage, &[Key::Back, Key::Back, Key::Ok]);
    assert_eq!(stage.slot().text(FILE), Some(MOVED));
}

#[test]
fn a_new_one_is_what_the_playlist_app_reads_and_takes_no_place_of_another() {
    let mut stage = stage();
    stage.press(Key::Ok);
    stage.type_text("Evening");
    assert!(stage.is_typing(), "the name is taken, so another one is offered");
    stage.type_text("Fans");
    press(&mut stage, &[Key::Ok, Key::Down, Key::Ok, Key::Down, Key::Ok]);
    let text = stage.slot().text("/ext/subghz/playlist/Fans.txt");
    assert_eq!(text, Some("# SubGhz Playlist\nsub: /ext/subghz/Fan.sub\n"));
    assert_eq!(stage.slot().text(FILE), Some(LIST));
}
