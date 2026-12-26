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
    // Under the last signal are the rows to add one, to add a folder, and to save.
    press(&mut stage, &[Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok]);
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
    press(&mut stage, &[Key::Ok, Key::Down, Key::Ok, Key::Down, Key::Down, Key::Ok]);
    let text = stage.slot().text("/ext/subghz/playlist/Fans.txt");
    assert_eq!(text, Some("# SubGhz Playlist\nsub: /ext/subghz/Fan.sub\n"));
    assert_eq!(stage.slot().text(FILE), Some(LIST));
}

/// From the list as it opens: to the row for a folder, to all of it, and back to the row that saves.
const WHOLE: &[Key] = &[Key::Down, Key::Ok, Key::Ok, Key::Up, Key::Up, Key::Ok, Key::Ok];

fn card(files: &[&str], list: &str) -> Stage<PlaylistCreator> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put(FILE, list.as_bytes());
    files.iter().for_each(|file| slot.put(file, b""));
    Stage::new(slot, Language::English, Turn::Landscape)
}

#[test]
fn a_whole_folder_goes_after_the_rest_in_the_order_of_the_names() {
    let files = ["/ext/subghz/gate.SUB", "/ext/subghz/b/One.sub", "/ext/subghz/Fan.sub", "/ext/subghz/notes.txt"];
    let hidden = ["/ext/subghz/assets/keeloq.sub", "/ext/subghz/.Trash/Old.sub"];
    let mut stage = card(&[&files[..], &hidden[..]].concat(), "sub: /ext/subghz/Z.sub\n");
    press(&mut stage, WHOLE);
    stage.wait(2_000);
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok]);
    let text =
        "sub: /ext/subghz/Z.sub\nsub: /ext/subghz/b/One.sub\nsub: /ext/subghz/Fan.sub\nsub: /ext/subghz/gate.SUB\n";
    assert_eq!(stage.slot().text(FILE), Some(text));
}

#[test]
fn of_a_folder_that_is_too_long_the_first_ones_by_name_are_in() {
    let mut files: Vec<String> = (0..200).map(|at| format!("/ext/subghz/Signal {:03}.sub", (at * 77) % 200)).collect();
    let mut stage = card(&files.iter().map(String::as_str).collect::<Vec<_>>(), "");
    press(&mut stage, WHOLE);
    stage.wait(5_000);
    // It says so first.
    press(&mut stage, &[Key::Back, Key::Down, Key::Down, Key::Ok]);
    files.sort();
    let text = stage.slot().text(FILE).unwrap_or_default();
    let count = text.lines().count();
    assert!(count > 100, "{count}");
    let first: String = files[..count].iter().map(|file| format!("sub: {file}\n")).collect();
    assert_eq!(text, first);
}

#[test]
fn a_folder_that_was_stopped_leaves_the_list_as_it_was() {
    let files: Vec<String> = (0..2_000).map(|at| format!("/ext/subghz/{at}.sub")).collect();
    let mut stage = card(&files.iter().map(String::as_str).collect::<Vec<_>>(), "sub: /ext/subghz/Z.sub\n");
    press(&mut stage, WHOLE);
    // The folder, the list, and the first screen, with no question about changes.
    press(&mut stage, &[Key::Back, Key::Back, Key::Back, Key::Back]);
    assert!(stage.has_left());
}
