// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use oxiflipper_golden::Case;

use super::*;

/// How long an arrow is down until Momentum's app hears it once more.
const LONG: u32 = 300;

fn number(text: &str) -> u32 {
    text.parse().expect("a number")
}

fn cell(text: &str) -> Cell {
    let (column, row) = text.split_once(',').expect("a cell");
    Cell::new(number(column) as u8, number(row) as u8)
}

fn words<'a>(case: &'a Case, field: &str) -> impl Iterator<Item = &'a str> + Clone {
    case.find(field).unwrap_or_default().split_whitespace()
}

fn way(key: &str) -> Option<Way> {
    match key {
        "U" => Some(Way::Up),
        "R" => Some(Way::Right),
        "D" => Some(Way::Down),
        "L" => Some(Way::Left),
        _ => None,
    }
}

/// Steps and keys come when they came there, and only the last arrow counts. Ours keeps two of them, and has a pace
/// that no other key disturbs.
#[test]
fn a_play_goes_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/snake");
    let plays: Vec<_> = golden.cases().iter().filter(|case| case.find("until").is_some()).collect();
    assert!(!plays.is_empty());
    for case in plays {
        let states: Vec<(u32, &str)> = words(case, "states")
            .map(|state| state.split_once(':').expect("a state"))
            .map(|(at, state)| (number(at), state))
            .collect();
        let was =
            |at: u32| states.iter().take_while(|(then, _)| *then < at).last().map_or("plays", |(_, state)| *state);
        let steps: Vec<(u32, &str)> = words(case, "steps")
            .map(|step| step.split_once(':').expect("a step"))
            .map(|(at, to)| (number(at), to))
            .collect();
        // Where the snake moved, and where it did not.
        let mut times: BTreeSet<u32> = words(case, "bumps").map(number).collect();
        times.extend(states.iter().filter(|(_, state)| *state == "blocked").map(|(at, _)| at));

        // The keys as they go down, and once more when they are long.
        let mut keys: Vec<(u32, &str, bool)> = Vec::new();
        for told in words(case, "keys") {
            let at = number(&told[..told.len() - 2]);
            let key = &told[told.len() - 1..];
            if told.contains('+') {
                keys.push((at, key, false));
            } else if let Some((then, _, _)) = keys.iter().rfind(|(_, other, is_long)| *other == key && !is_long)
                && at > then + LONG
            {
                keys.push((then + LONG, key, true));
            }
        }
        // The game that begins with OK has its head where the first one had it, and that is in the steps too.
        let begins: BTreeSet<u32> = keys
            .iter()
            .filter(|(at, key, is_long)| *key == "O" && !is_long && was(*at) == "over")
            .map(|(at, ..)| *at)
            .collect();
        times.extend(steps.iter().map(|(at, _)| at).filter(|at| !begins.contains(at)));

        let opens = case.find("opens").map(|_| case.hex("opens")).unwrap_or_default();
        let opened = opens.first_chunk().and_then(crate::file::parse);
        let is_endless = opens.get(941) == Some(&1);
        let mut game = opened.map_or_else(|| Game::new(is_endless), |saved| Game { state: State::Plays, ..saved.game });
        let mut fruits = words(case, "fruits").map(cell);
        let mut bumps = Vec::new();
        let mut moments: Vec<(u32, Option<(&str, bool)>)> =
            keys.iter().map(|(at, key, is_long)| (*at, Some((*key, *is_long)))).collect();
        moments.extend(times.iter().map(|at| (*at, None)));
        // A key is first when both come at once, as there.
        moments.sort_by_key(|(at, key)| (*at, key.is_none()));
        for (at, moment) in moments {
            let Some((key, is_long)) = moment else {
                let stepped = game.step(|_| 0);
                if stepped == Stepped::Ate {
                    game.fruit = fruits.next().expect("one more fruit");
                }
                let theirs = steps.iter().find(|(then, _)| *then == at).map(|(_, to)| to.trim_end_matches('*'));
                match stepped {
                    Stepped::On | Stepped::Ate => {
                        assert_eq!(theirs.map(cell), Some(game.cells[0]), "{} {at}", case.name())
                    }
                    Stepped::Stopped => assert_eq!(theirs, None, "{} {at}", case.name()),
                    Stepped::Bumped | Stepped::Over => bumps.push(at),
                }
                continue;
            };
            match (was(at), way(key)) {
                ("paused" | "over", Some(Way::Left | Way::Right)) if !is_long => game.is_endless = !game.is_endless,
                ("over", None) if key == "O" && !is_long => game = Game::new(game.is_endless),
                ("plays" | "blocked", Some(way)) => game.want(way),
                _ => {}
            }
        }
        assert!(bumps.iter().copied().eq(words(case, "bumps").map(number)), "{}: {bumps:?}", case.name());
        assert_eq!(game.score().to_string(), case.get("score"), "{}", case.name());
        assert_eq!(u8::from(game.is_endless).to_string(), case.get("endless"), "{}", case.name());
        if case.find("body").is_some() {
            assert!(game.body().iter().copied().eq(words(case, "body").map(cell)), "{}", case.name());
        }
    }
}

#[test]
fn how_much_is_done_is_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/snake");
    let [percents] = &golden.cases().iter().filter(|case| case.name() == "percents").collect::<Vec<_>>()[..] else {
        panic!("one list of percents");
    };
    let mut game = Game::new(false);
    for says in words(percents, "says") {
        assert_eq!(format!("{}.{}", game.done() / 10, game.done() % 10), says, "with {}", game.score());
        game.length += 1;
    }
}

/// Up and then Left, both before the next step of a snake that goes right.
#[test]
fn two_quick_turns_both_count() {
    let mut game = Game::new(false);
    game.turn(Way::Up);
    game.turn(Way::Left);
    let heads = [(); 3].map(|()| {
        assert_eq!(game.step(|_| 0), Stepped::On);
        game.cells[0]
    });
    assert_eq!(heads, [Cell::new(8, 5), Cell::new(7, 5), Cell::new(6, 5)]);
}
