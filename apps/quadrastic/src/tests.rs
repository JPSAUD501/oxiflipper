// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use oxiflipper_stage::{Slot, Stage};

use super::*;

/// What Momentum's game was played with: a letter for each step, and what its random numbers were.
#[test]
fn a_game_goes_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/quadrastic");
    let numbers = |line: &str| line.split(' ').map(|word| word.parse().expect("a number")).collect::<Vec<u32>>();
    for case in golden.cases() {
        let mut chance = case.all("chance").flat_map(numbers);
        let mut below = |count: u32| chance.next().expect("a number") % count;
        let at = case.all("at").map(numbers).map(|line| (line[0], line)).collect::<HashMap<_, _>>();
        let over: u32 = case.get("over").parse().expect("a step");
        let mut game = Game::new(Difficulty::ALL[case.get("difficulty").parse::<usize>().expect("one")], &mut below);
        for (step, key) in (1..).zip(case.all("keys").flat_map(str::chars)) {
            let ways = match key {
                '<' => (-1, 0),
                '>' => (1, 0),
                '^' => (0, -1),
                'v' => (0, 1),
                _ => (0, 0),
            };
            let went = game.step(ways, &mut below);
            assert_eq!(went == Went::Over, step == over, "{}, step {step}", case.name());
            if let Some(line) = at.get(&step) {
                let places = [game.player, game.target].into_iter().chain(game.enemies());
                let ours = places.flat_map(|place| [place.x as u32, place.y as u32]);
                let ours = [step, game.score].into_iter().chain(ours).collect::<Vec<_>>();
                assert_eq!(&ours, line, "{}", case.name());
            }
        }
    }
}

fn stage(card: Card) -> Stage<Quadrastic> {
    Stage::new(Slot::new(card), Language::English, Turn::Landscape)
}

/// Goes to the target, and says how long that took.
fn take_target(stage: &mut Stage<Quadrastic>) {
    let score = stage.app().game.score;
    while stage.app().game.score == score && matches!(stage.app().state, State::Playing) {
        let (from, to) = (stage.app().game.player, stage.app().game.target);
        let key = match (to.x - from.x, to.y - from.y) {
            (12.., _) => Key::Right,
            (..=-12, _) => Key::Left,
            (_, 0..) => Key::Down,
            _ => Key::Up,
        };
        stage.tap(key);
    }
}

#[test]
fn a_game_that_is_left_in_its_pause_counts_for_the_best() {
    let mut stage = stage(Card::In(&[]));
    stage.press(Key::Ok);
    stage.wait(1_000);
    take_target(&mut stage);
    stage.press(Key::Back);
    assert!(Save::read(&mut stage.slot().clone()).is_ok_and(|save| save.best == 0));
    stage.press(Key::Back);
    assert!(stage.has_left());
    assert!(Save::read(&mut stage.slot().clone()).is_ok_and(|save| save.best == 1));
}

#[test]
fn a_setting_that_the_card_did_not_take_is_saved_when_it_is_back() {
    let mut stage = stage(Card::Out);
    stage.press(Key::Right);
    stage.press(Key::Right);
    assert_eq!(stage.app().trouble, Some(Trouble::NoCard));
    // Another card, with a best of its own.
    stage.change_slot(|slot| *slot = Slot::new(SAVED));
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.has_left());
    let save = Save::read(&mut stage.slot().clone()).expect("a card");
    assert_eq!((save.difficulty, save.best), (Difficulty::Hard, 14));
}
