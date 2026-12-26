// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_umpire_indicator::UmpireIndicator;

const FILE: &str = "count.txt";

fn stage(slot: Slot) -> Stage<UmpireIndicator> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn counts(stage: &Stage<UmpireIndicator>) -> Option<&str> {
    stage.slot().text(FILE)?.lines().find_map(|line| line.strip_prefix("Counts: "))
}

#[test]
fn a_wrong_key_can_be_taken_back_after_the_app_was_closed() {
    let mut first = stage(Slot::new(Card::In(&[])));
    [Key::Left, Key::Up, Key::Right, Key::Ok].into_iter().for_each(|key| first.tap(key));
    assert_eq!(counts(&first), None);
    first.wait(3_000);
    assert_eq!(counts(&first), Some("000 100 110 111 001"));

    let mut again = stage(first.slot().clone());
    again.tap(Key::Down);
    again.press(Key::Back);
    assert_eq!(counts(&again), Some("000 100 110 111"));
}

#[test]
fn what_the_card_did_not_take_is_saved_as_the_app_closes() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    stage.change_slot(|slot| slot.trouble = Some(Trouble::Full));
    stage.press(Key::Right);
    stage.press(Key::Back);
    stage.change_slot(|slot| slot.trouble = None);
    assert_eq!(counts(&stage), None);
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(counts(&stage), Some("000 001"));
}
