// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_multi_dice::MultiDice;
use oxiflipper_stage::{Slot, Stage};

/// Of the player on the left and of the one on the right.
const FILE: &str = "score.txt";

fn stage(slot: Slot) -> Stage<MultiDice> {
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn press(stage: &mut Stage<MultiDice>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

/// The kind after the one that it opens with, and the one after that.
const TO_WAR: [Key; 2] = [Key::Right; 2];

#[test]
fn a_held_ok_rolls_until_it_is_up() {
    let mut stage = stage(Slot::new(Card::Out));
    // Six dice of a hundred, which do not fall the same twice.
    press(&mut stage, &[Key::Down, Key::Right]);
    stage.down(Key::Ok);
    stage.wait(1_000);
    for _ in 0..5 {
        let before = stage.draw();
        stage.wait(200);
        assert!(stage.draw() != before);
    }
    stage.up(Key::Ok);
    let last = stage.draw();
    stage.wait(2_000);
    assert!(stage.draw() == last);
}

#[test]
fn a_held_ok_counts_each_draw_of_war() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    press(&mut stage, &TO_WAR);
    stage.hold(Key::Ok, 3_000);
    let score = stage.slot().text(FILE).expect("a score");
    let won = score.trim_end().rsplit_once(": ").expect("a field").1.split(' ');
    let draws: u32 = won.map(|won| won.parse::<u32>().expect("a number")).sum();
    // One every 150 ms, from when the key counts as held.
    assert!((16..=20).contains(&draws), "{draws}");
}

#[test]
fn the_score_of_war_is_there_the_next_time() {
    // Out of War itself, over its list, and from another kind.
    for way in [&[Key::Back, Key::Back] as &[Key], &[Key::Right, Key::Back]] {
        let mut stage = stage(Slot::new(Card::In(&[])));
        press(&mut stage, &TO_WAR);
        press(&mut stage, &[Key::Ok; 3]);
        press(&mut stage, way);
        assert!(stage.has_left());
        let score = stage.slot().text(FILE).expect("a score");
        assert!(score.ends_with("Won: 2 1\n"), "{score}");

        let mut next = self::stage(stage.slot().clone());
        press(&mut next, &TO_WAR);
        press(&mut next, &[Key::Ok; 3]);
        press(&mut next, way);
        let score = next.slot().text(FILE).expect("a score");
        assert!(score.ends_with("Won: 4 2\n"), "{score}");
    }
}

#[test]
fn a_score_that_began_with_no_card_is_not_saved_over_another_one() {
    const BEFORE: &str = "Filetype: Oxiflipper Multi-Dice Score\nVersion: 1\nWon: 10 5\n";
    let mut stage = stage(Slot::new(Card::Out));
    press(&mut stage, &TO_WAR);
    press(&mut stage, &[Key::Ok, Key::Ok, Key::Ok, Key::Right, Key::Back]);
    assert!(!stage.has_left(), "it says first that the score is not saved");
    stage.change_slot(|slot| *slot = Slot::new(Card::In(&[(FILE, BEFORE)])));
    press(&mut stage, &[Key::Ok, Key::Back]);
    assert!(!stage.has_left(), "and that it is another one that is there");
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert_eq!(stage.slot().text(FILE), Some(BEFORE));
}
