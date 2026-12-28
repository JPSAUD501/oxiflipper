// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::Case;
use oxiflipper_kit::{Note, Pitch};

use super::*;
use crate::json::tests::of;
use crate::ours::{GAMES, TABLES};
use crate::sounds::notes;

/// The turns that are the same in both. After them a mistake of Momentum's app shows, which is not in ours:
/// a bumper pushes a ball that waits, an arc catches one that comes from its open side, a right flipper that rests pulls
/// the ball through itself, and so does a left one from under, two balls that touch are pushed the same way, all stands
/// still while a lost ball sounds, and the flippers go on when the game is over.
const SAME_UNTIL: [(&str, usize); 9] = [
    ("arc on its open side", 5),
    ("right flipper, still", 27),
    ("right flipper, in time", 27),
    ("right flipper, late", 27),
    ("left flipper from under", 2),
    ("two balls", 3),
    ("two balls, one over the other", 10),
    ("one ball of two", 27),
    ("lost", 83),
];

/// What there is to see after a turn.
struct Seen {
    balls: Vec<Point>,
    tip: Point,
    score: u32,
    /// Of the key, and of the turn after it.
    events: [Option<Event>; 2],
}

fn look(game: &Game, events: [Option<Event>; 2]) -> Seen {
    let balls = game.table.balls.iter().filter(|ball| !ball.is_lost).map(|ball| ball.at).collect();
    let tip = game.table.things.iter().find_map(|thing| match *thing {
        Thing::Flipper { pivot, size, side, raised } => Some(flipper_end(pivot, size, side, raised)),
        _ => None,
    });
    Seen { balls, tip: tip.unwrap_or_default(), score: game.score, events }
}

/// Does what the case did, from the turn in which the table opens on.
fn play(case: &Case) -> Vec<Seen> {
    let table = String::from_utf8(case.quoted("table")).expect("a text");
    let mut game = Game::new();
    game.table.read(&mut of(table.as_bytes())).expect("a table");
    game.start();
    let mut seen = vec![look(&game, [None; 2])];
    for step in case.get("do").split(", ") {
        let (what, key) = step.split_once(' ').expect("what, and which key");
        let turns = if what == "wait" { key.parse().expect("a number") } else { 1 };
        for _ in 0..turns {
            let is_down = what != "release";
            let is_by_hand = case.find("settings").is_some() && game.phase == Phase::Waiting && is_down;
            let mut event = None;
            match key {
                "left" if is_by_hand => game.carry(Point::new(-20.0, 0.0)),
                "right" if is_by_hand => game.carry(Point::new(20.0, 0.0)),
                "up" if is_by_hand => game.carry(Point::new(0.0, -20.0)),
                "down" if is_by_hand => game.carry(Point::new(0.0, 20.0)),
                "left" => event = game.hold(Side::Left, is_down),
                "right" => event = game.hold(Side::Right, is_down),
                "up" if is_down => event = game.push(),
                "up" => game.end_push(),
                "ok" => event = game.release(),
                _ => {}
            }
            let events = [event, game.turn()];
            seen.push(look(&game, events));
        }
    }
    seen
}

fn numbers<T: std::str::FromStr<Err: std::fmt::Debug>>(text: &str) -> Vec<T> {
    text.split_whitespace().map(|number| number.parse().expect("a number")).collect()
}

/// The notes in what the case heard. None is a vibration or a light.
fn heard(signal: &str) -> Option<Vec<Note>> {
    let mut notes: Vec<(Option<u8>, u16)> = Vec::new();
    let mut key = None;
    for word in signal.split(' ') {
        if let Some(name) = word.strip_prefix("note_") {
            let (name, octave) = name.split_at(name.len() - 1);
            let at =
                ["c", "cs", "d", "ds", "e", "f", "fs", "g", "gs", "a", "as", "b"].iter().position(|one| *one == name);
            key = Some(12 * (octave.parse::<u8>().expect("an octave") + 1) + at.expect("a note") as u8);
            notes.push((key, 0));
        } else if word == "sound_off" {
            key = None;
        } else if let Some(time) = word.strip_prefix("delay_") {
            if notes.last().is_none_or(|note| note.0 != key) {
                notes.push((key, 0));
            }
            notes.last_mut().expect("the one before").1 += time.parse::<u16>().expect("a time");
        }
    }
    let note = |(key, time): (Option<u8>, u16)| match key {
        Some(key) => Note::new(Pitch::key(key), time),
        None => Note::rest(time),
    };
    notes.iter().any(|(key, _)| key.is_some()).then(|| notes.into_iter().map(note).collect())
}

#[test]
fn a_table_plays_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/pinball0").cases() {
        if case.find("do").is_none() {
            continue;
        }
        let name = case.name();
        let ours = play(case);
        let last = SAME_UNTIL.iter().find(|(other, _)| *other == name).map_or(usize::MAX, |(_, last)| *last);
        let until = |field: &str| -> Vec<(usize, String)> {
            let turns = case.find(field).unwrap_or_default().split(" | ").filter(|turn| !turn.is_empty());
            let turns = turns.map(|turn| turn.split_once(' ').unwrap_or((turn, "")));
            let turns = turns.map(|(turn, rest)| (turn.parse().expect("a turn"), rest.to_owned()));
            turns.filter(|(turn, _)| *turn <= last).collect()
        };

        for (turn, places) in until("balls") {
            // Momentum's bumper has pushed the ball out of itself while it waits, and ours does it with the first step.
            if name == "bumper on the ball" && turn < 4 {
                continue;
            }
            let places: Vec<f32> = numbers(&places);
            assert_eq!(places.len(), 2 * ours[turn].balls.len(), "{name}, turn {turn}");
            for (ball, place) in ours[turn].balls.iter().zip(places.chunks(2)) {
                let gap = (*ball - Point::new(place[0], place[1])).length();
                // A tenth of a dot, after up to 90 turns.
                assert!(gap < 1.0, "{name}, turn {turn}: {ball:?} and not {place:?}");
            }
        }
        for (turn, tip) in until("tip") {
            let tip: Vec<i32> = numbers(&tip);
            let place = ours[turn].tip * 0.1;
            assert_eq!([place.x.round() as i32, place.y.round() as i32], *tip, "{name}, turn {turn}");
        }

        let scores: Vec<(usize, String)> = ours
            .iter()
            .enumerate()
            .take(last.saturating_add(1))
            .map(|(turn, seen)| (turn, seen.score.to_string()))
            .collect();
        let theirs = until("score");
        for (turn, score) in scores {
            let of_then =
                theirs.iter().rev().find(|(since, _)| *since <= turn).map_or("0", |(_, score)| score.as_str());
            assert_eq!(score, of_then, "{name}, turn {turn}");
        }

        let signals = until("signals");
        for (turn, seen) in ours.iter().enumerate().take(last.saturating_add(1)) {
            let mut theirs: Vec<_> =
                signals.iter().filter(|(other, _)| *other == turn).filter_map(|(_, one)| heard(one)).collect();
            // Ours says what matters most, and is quiet when a ball lies on a rail.
            for (event, notes) in seen.events.into_iter().flatten().map(|event| (event, notes(event))) {
                let has_sound = !notes.is_empty() && event != Event::Rollover;
                assert!(!has_sound || theirs.iter().any(|heard| heard == notes), "{name}, turn {turn}: {event:?}");
                if has_sound {
                    theirs.clear();
                }
            }
            assert!(theirs.iter().all(|heard| heard == notes(Event::Rail)), "{name}, turn {turn}: {theirs:?}");
        }
    }
}

/// What a right flipper that rests does wrong in Momentum's app, a left one does right.
#[test]
fn a_right_flipper_is_a_left_one_in_a_mirror() {
    let golden = oxiflipper_golden::open("apps/pinball0");
    for name in ["still", "early", "in time", "late"] {
        let find = |side: &str| {
            let name = format!("{side} flipper, {name}");
            golden.cases().iter().find(|case| case.name() == name).expect("a case")
        };
        let right = play(find("right"));
        let left = find("left").get("balls").split(" | ").map(numbers::<f32>);
        for place in left.take_while(|place| place[0] < 60.0) {
            let ball = right[place[0] as usize].balls[0];
            // Every ball goes a little to the right, in the mirror as well.
            let gap = (ball - Point::new(620.0 - place[1], place[2])).length();
            assert!(gap < 10.0, "{name}, turn {}: {ball:?} and not {place:?}", place[0]);
        }
    }
}

/// Momentum's app does not take them apart, so their places are others, and they go on as fast as here.
#[test]
fn two_balls_that_touch_part_as_fast_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/pinball0");
    for name in ["two balls", "two balls, one over the other"] {
        let case = golden.cases().iter().find(|case| case.name() == name).expect("a case");
        let theirs: Vec<Vec<f32>> = case.get("balls").split(" | ").map(numbers).collect();
        let ours = play(case);
        // Both have met by now.
        for turn in 13..18 {
            for ball in 0..2 {
                let at = |turn: usize| Point::new(theirs[turn][1 + 2 * ball], theirs[turn][2 + 2 * ball]);
                let gap = (ours[turn + 1].balls[ball] - ours[turn].balls[ball]) - (at(turn + 1) - at(turn));
                assert!(gap.length() < 0.3, "{name}, turn {turn}, ball {ball}: {gap:?}");
            }
        }
    }
}

/// No recorded run has a bumper that sends, nor a second game.
#[test]
fn a_bumper_that_sends_goes_away_until_the_next_game() {
    const TABLE: &str = r#"{
        "balls": [{"position": [300, 100]}],
        "rollovers": [{"position": [300, 200], "signal": {"rx": 1}}],
        "bumpers": [{"position": [300, 400], "signal": {"tx": 1}}]
    }"#;
    let mut game = Game::new();
    game.table.read(&mut of(TABLE.as_bytes())).expect("a table");
    let see = |game: &Game| {
        let is_lit = game.table.things.iter().any(|thing| matches!(thing, Thing::Rollover { is_lit: true, .. }));
        let is_there = game.table.things.iter().any(|thing| matches!(thing, Thing::Bumper { now, .. } if now.is_solid));
        (is_lit, is_there)
    };
    for _ in 0..2 {
        game.start();
        assert_eq!(see(&game), (false, true));
        game.release();
        let mut seen = vec![see(&game)];
        while game.phase == Phase::Rolling && seen.len() < 4 {
            game.turn();
            if seen.last() != Some(&see(&game)) {
                seen.push(see(&game));
            }
        }
        // It lights the letter on its way down, puts it out with the bumper, and lights it again on its way up.
        assert_eq!(seen, [(false, true), (true, true), (false, false), (true, false)]);
    }
}

/// A place where a ball can come to rest, away from what a flipper can hit, ends the game without an end.
#[test]
fn no_ball_stays_on_our_tables() {
    for ours in &TABLES[..GAMES] {
        let mut game = Game::new();
        game.table.read(&mut of(ours.bytes)).expect("a table");
        let mut chance = 1_u32;
        for round in 0..200 {
            game.start();
            let (mut place, mut since) = (Point::default(), 0);
            for turn in 0..20_000 {
                chance = chance.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                // In every fourth game nobody touches a key.
                if round % 4 > 0 && chance >> 29 == 0 {
                    let side = if chance >> 28 & 1 == 0 { Side::Left } else { Side::Right };
                    game.hold(side, chance >> 27 & 1 == 0);
                }
                if chance >> 28 == 3 {
                    game.release();
                }
                game.turn();
                if game.phase == Phase::Over {
                    break;
                }
                let at = game.table.balls[0].at;
                if game.phase == Phase::Waiting || (at - place).length() > 20.0 {
                    (place, since) = (at, turn);
                }
                assert!(turn - since < 300, "{}, round {round}: it stays at {at:?}", ours.name);
            }
        }
    }
}
