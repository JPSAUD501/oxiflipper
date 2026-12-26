// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language, Trouble};
use oxiflipper_paint::App;
use oxiflipper_stage::{Slot, Stage};

const TURNS: [Turn; 2] = [Turn::Landscape, Turn::Portrait];

fn open(slot: Slot, turn: Turn) -> Stage<App> {
    Stage::new(slot, Language::English, turn)
}

fn press(stage: &mut Stage<App>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

/// A line of four cells to the right, and the pencil is up after it.
fn draw_line(stage: &mut Stage<App>) {
    stage.hold(Key::Ok, 600);
    press(stage, &[Key::Right, Key::Right, Key::Right, Key::Ok]);
}

/// How many cells are dark.
fn dark(stage: &Stage<App>) -> usize {
    let grid = &stage.app().board().grid;
    grid.cells().filter(|(x, y)| grid.is_dark(*x, *y)).count()
}

/// The card as it is, in the next time that the app opens.
fn again(stage: &Stage<App>, turn: Turn) -> Stage<App> {
    open(stage.slot().clone(), turn)
}

#[test]
fn a_drawing_that_is_not_saved_is_there_the_next_time() {
    for (turn, other) in [(TURNS[0], TURNS[1]), (TURNS[1], TURNS[0])] {
        let mut stage = open(Slot::new(Card::In(&[])), turn);
        draw_line(&mut stage);
        press(&mut stage, &[Key::Back, Key::Back]);
        assert!(stage.has_left(), "{turn:?}");

        // Also when the device is held the other way then.
        let mut next = again(&stage, other);
        assert_eq!(next.app().board().grid, stage.app().board().grid, "{turn:?}");

        // Once it is cleared, it does not come back.
        press(&mut next, &[Key::Back, Key::Up, Key::Ok, Key::Back, Key::Back]);
        assert!(next.has_left(), "{turn:?}");
        assert_eq!(next.slot().names().count(), 0, "{turn:?}");
    }
}

#[test]
fn a_saved_picture_opens_on_a_computer_and_here() {
    for turn in TURNS {
        let mut stage = open(Slot::new(Card::In(&[])), turn);
        draw_line(&mut stage);
        press(&mut stage, &[Key::Back, Key::Down, Key::Ok]);
        stage.type_text("Line");

        let file = stage.slot().bytes("Line.bmp").expect("it is saved");
        let (width, height): (u32, u32) = if turn == Turn::Portrait { (64, 128) } else { (128, 64) };
        assert_eq!(file.len(), 62 + 1024, "{turn:?}");
        assert_eq!(file[..2], *b"BM", "{turn:?}");
        assert_eq!(file[18..26], [width.to_le_bytes(), height.to_le_bytes()].concat(), "{turn:?}");
        // The last row comes first. The line is four cells of four dots, from the middle on.
        let row = |y: u32| &file[62 + ((height - 1 - y) * width / 8) as usize..][..width as usize / 8];
        let (middle, left) = (height / 2, width as usize / 16);
        for y in middle - 1..=middle + 4 {
            let is_line = (middle..middle + 4).contains(&y);
            let dots = row(y).iter().map(|dots| dots.count_ones()).sum::<u32>();
            assert_eq!(dots, if is_line { 16 } else { 0 }, "{turn:?}: {y}");
            assert_eq!(row(y)[left], if is_line { 0xff } else { 0 }, "{turn:?}: {y}");
        }

        // Another drawing, and then this one again.
        let saved = stage.app().board().grid.clone();
        stage.wait(2_000);
        press(&mut stage, &[Key::Back, Key::Up, Key::Ok, Key::Ok, Key::Back, Key::Down, Key::Down, Key::Ok, Key::Ok]);
        assert_eq!(stage.app().board().grid, saved, "{turn:?}");
    }
}

#[test]
fn undo_brings_back_what_was_cleared_also_after_the_next_dot() {
    let mut stage = open(Slot::new(Card::In(&[])), Turn::Landscape);
    draw_line(&mut stage);
    press(&mut stage, &[Key::Back, Key::Up, Key::Ok]);
    assert_eq!(dark(&stage), 0);
    press(&mut stage, &[Key::Ok, Key::Back, Key::Down, Key::Down, Key::Down, Key::Ok]);
    assert_eq!(dark(&stage), 4);
}

#[test]
fn a_card_that_says_no_is_asked_again() {
    let mut stage = open(Slot::new(Card::In(&[])), Turn::Landscape);
    draw_line(&mut stage);
    stage.change_slot(|slot| slot.trouble = Some(Trouble::Full));
    // The menu begins at the warning, and OK says why.
    press(&mut stage, &[Key::Back, Key::Ok]);
    stage.change_slot(|slot| slot.trouble = None);
    press(&mut stage, &[Key::Back, Key::Back]);
    assert!(stage.has_left());
    assert_eq!(dark(&again(&stage, Turn::Landscape)), 4);
}
