// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::Case;
use oxiflipper_kit::{Random, Trouble};
use oxiflipper_stage::{Slot, Stage};

use super::*;
use solver::Got;

fn numbers(text: &str) -> Vec<u8> {
    text.split_whitespace().map(|word| word.parse().expect("a number")).collect()
}

/// The tiles for which `is_one` is true, of a field that is written row by row.
fn tiles(text: &str, size: Size, is_one: impl Fn(u8) -> bool) -> Tiles {
    let place = |at: usize| At { x: (at % usize::from(size.width)) as u8, y: (at / usize::from(size.width)) as u8 };
    text.bytes().enumerate().filter(|(_, tile)| is_one(*tile)).map(|(at, _)| place(at)).collect()
}

fn recorded(case: &Case) -> Field {
    let [width, height, difficulty] = numbers(case.get("field"))[..] else { panic!("three numbers") };
    let plan = Plan { size: Size { width, height }, difficulty };
    Field { mines: tiles(case.get("mines"), plan.size, |tile| tile == b'*'), ..Field::new(plan) }
}

#[test]
fn a_field_is_played_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/minesweeper").cases() {
        let mut field = recorded(case);
        let size = field.plan.size;
        assert_eq!(field.mines.count(), field.plan.mines(), "{}", case.name());
        for does in case.all("does") {
            let (what, came) = does.split_once(", ").expect("what came of it");
            let (what, at) = what.split_once(' ').expect("a tile");
            let [x, y] = numbers(at)[..] else { panic!("two numbers") };
            let at = At { x, y };
            let is_lost = match what {
                "open" => field.open(at) == Came::Lost,
                "around" => field.open_around(at) == Came::Lost,
                _ => {
                    field.flag(at);
                    false
                }
            };
            assert_eq!(is_lost, came.starts_with("lost"), "{}: {does}", case.name());
            if field.is_won() {
                break;
            }
            let left = size.tiles() - field.plan.mines() - (field.open & !field.mines).count();
            // Of the mine that ends the game Momentum also takes one off, when it was opened from a number.
            assert!(is_lost || came == format!("on {left} {}", field.flags_left()), "{}: {does}", case.name());
        }
        let Some(ends) = case.find("ends").filter(|_| !field.is_won()) else { continue };
        assert_eq!(field.flags, tiles(ends, size, |tile| tile == b'F'), "{}", case.name());
        assert_eq!(field.open, tiles(ends, size, |tile| tile != b'F' && tile != b'#'), "{}", case.name());
        for at in (field.open & !field.mines).each() {
            let place = usize::from(at.y) * usize::from(size.width) + usize::from(at.x);
            assert_eq!(field.number(at), u32::from(ends.as_bytes()[place] - b'0'), "{}: {at:?}", case.name());
        }
    }
}

#[test]
fn the_solver_says_what_momentum_says() {
    for case in oxiflipper_golden::open("apps/minesweeper").cases() {
        let field = recorded(case);
        let mut solver = Solver::new(At::default());
        while solver.go(&field) == Got::Further {}
        assert_eq!(solver.knows_all_mines(&field), case.get("solvable") == "yes", "{}", case.name());
    }
}

#[test]
fn nobody_has_to_guess_in_a_field_that_was_made_for_it() {
    for (width, height, difficulty) in [(16, 7, 0), (16, 7, 2), (16, 32, 1), (32, 7, 2), (32, 32, 2)] {
        for seed in 1..=20 {
            let mut random = Random::new(seed);
            let plan = Plan { size: Size { width, height }, difficulty };
            let first = At { x: random.below(width.into()) as u8, y: random.below(height.into()) as u8 };
            let mut field = Field::new(plan);
            field.lay(first, &mut random);
            let mut solver = Solver::new(first);
            let mut passes = 1;
            while !solver.improve(&mut field, &mut random) {
                passes += 1;
                assert!(passes < 10_000, "it does not end");
            }
            assert_eq!(field.mines.count(), plan.mines());
            // Someone who starts there gets to the end by the rules alone.
            let mut person = Solver::new(first);
            let end = loop {
                let got = person.go(&field);
                if got != Got::Further {
                    break got;
                }
            };
            assert_eq!(end, Got::Through, "{plan:?}, {seed}");
        }
    }
}

const MOMENTUMS: &str = "Filetype: Mine Sweeper Redux Config File\nVersion: 2\nBoardWidth: 20\nBoardHeight: 9\n\
    BoardDifficulty: 1\nFeedbackEnabled: 0\n";

fn stage(card: Card) -> Stage<MineSweeper> {
    Stage::new(Slot::new(card), Language::English, Turn::Landscape)
}

#[test]
fn the_settings_of_momentum_are_read_and_written_as_they_are() {
    let mut stage = stage(Card::In(&[("mine_sweeper_redux.conf", MOMENTUMS)]));
    let Settings { plan, has_effects, .. } = stage.app().settings;
    assert_eq!((plan.size.width, plan.size.height, plan.difficulty, has_effects), (20, 9, 1, false));
    // One further with the difficulty, and out of the settings.
    for key in [Key::Down, Key::Ok, Key::Right, Key::Back] {
        stage.tap(key);
    }
    let expected = MOMENTUMS.replace("BoardDifficulty: 1", "BoardDifficulty: 2");
    assert_eq!(stage.slot().text("mine_sweeper_redux.conf"), Some(expected.as_str()));
}

#[test]
fn a_size_that_is_not_possible_becomes_the_closest_one() {
    const ODD: &str = "Filetype: Mine Sweeper Redux Config File\nVersion: 3\nBoardWidth: 200\nBoardHeight: 1\n\
        BoardDifficulty: 9\nFeedbackEnabled: 7\n";
    let stage = stage(Card::In(&[("mine_sweeper_redux.conf", ODD)]));
    let Settings { plan, has_effects, .. } = stage.app().settings;
    assert_eq!((plan.size.width, plan.size.height, plan.difficulty, has_effects), (32, 7, 2, true));
}

#[test]
fn a_game_goes_on_after_the_app_was_closed_and_not_after_it_is_over() {
    let mut stage = stage(ALMOST);
    stage.tap(Key::Ok);
    stage.wait(4_200);
    stage.tap(Key::Right);
    stage.press(Key::Back);
    // The clock stands still in the menu.
    stage.wait(60_000);
    let before = (stage.app().field.clone(), stage.app().at, stage.app().seconds());
    assert_eq!(before.2, 87);
    stage.press(Key::Back);
    assert!(stage.has_left());

    let kept = stage.slot().clone();
    let mut stage = Stage::<MineSweeper>::new(kept, Language::English, Turn::Landscape);
    assert!((stage.app().field.clone(), stage.app().at, stage.app().seconds()) == before);
    for key in [Key::Ok, Key::Left, Key::Ok] {
        stage.tap(key);
    }
    assert!(stage.app().field.is_won() && stage.app().ending.is_some_and(|ending| ending.is_record()));
    assert_eq!(stage.slot().text("game.txt"), None);
    assert_eq!(stage.app().times.of(stage.app().field.plan, true), Some(87));
}

#[test]
fn a_game_is_on_the_card_before_the_power_goes_away() {
    let mut stage = stage(Card::In(&[]));
    stage.tap(Key::Ok);
    stage.tap(Key::Ok);
    stage.wait(QUIET + 2_000);
    let kept = stage.slot().clone();
    let other = Stage::<MineSweeper>::new(kept, Language::English, Turn::Landscape);
    assert!(stage.app().field.has_begun() && other.app().field == stage.app().field);
}

#[test]
fn a_best_time_that_was_not_saved_is_saved_once_there_is_a_card() {
    let mut stage = stage(ALMOST);
    stage.change_slot(|slot| *slot = Slot::new(Card::Out));
    stage.tap(Key::Ok);
    stage.tap(Key::Ok);
    assert!(
        stage.app().ending.is_some_and(|ending| ending.is_record())
            && stage.app().trouble == Some(NotSaved::Card(Trouble::NoCard))
    );
    stage.change_slot(|slot| *slot = Slot::new(Card::In(&[])));
    stage.press(Key::Back);
    assert_eq!(stage.app().trouble, None);
    let expected = "Filetype: Oxiflipper Mine Sweeper Times\nVersion: 1\nTime: 16 7 0 1 83\n";
    assert_eq!(stage.slot().text("best.txt"), Some(expected));
}
