// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    json::tests::of,
    ours::{OURS, TABLES},
};

fn read(text: &str) -> Result<Box<Table>, Wrong> {
    let mut table = Box::new(Table::new());
    table.read(&mut of(text.as_bytes())).map(|()| table)
}

/// What is not as in Momentum's app, and where the ball is then: where it crashes, where it takes a text for 0, and
/// where a 0 in front makes it count in eights.
const BETTER: [(&str, Result<Point, Wrong>); 7] = [
    ("a position of texts", Err(Wrong::NoBall)),
    ("a position as a two", Err(Wrong::NoBall)),
    ("a number that starts with 0", Ok(Point::new(100.0, 100.0))),
    ("lives as a negative number", Ok(Point::new(300.0, 100.0))),
    ("no list of balls", Err(Wrong::NoBall)),
    ("no ball in the list", Err(Wrong::NoBall)),
    ("a ball with no position", Err(Wrong::NoBall)),
];

/// Each of these files says one thing in its own way. Two of the cases have no file: they are of what Momentum's app
/// remembers from one table to the next.
#[test]
fn a_file_opens_or_not_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/pinball0").cases() {
        let (Some(name), Some(_)) = (case.name().strip_prefix("file, "), case.find("file")) else { continue };
        let mut text = String::from_utf8(case.quoted("file")).expect("a text");
        let spaces = case.find("spaces").map_or(0, |count| count.parse().expect("a number"));
        text.push_str(&" ".repeat(spaces));
        let place = read(&text).map(|table| table.balls[0].at);
        if let Some((_, better)) = BETTER.iter().find(|(better, _)| *better == name) {
            assert_eq!(place, *better, "{name}");
            continue;
        }
        assert_eq!(place.is_ok(), case.get("opens") == "yes", "{name}: {place:?}");
        if let Ok(place) = place {
            // The first turn, and then the first ball in it.
            let theirs = case.get("balls").split(' ').skip(1).take(2).map(|number| number.parse().expect("a number"));
            assert_eq!([place.x, place.y], *theirs.collect::<Vec<f32>>(), "{name}");
        }
    }
}

#[test]
fn the_line_that_is_wrong_is_the_one_that_is_named() {
    let ball = r#""balls": [{"position": [300, 100]}]"#;
    let bumper = |signal: &str| format!(r#"{{{ball}, "bumpers": [{{"position": [1, 1], "signal": {{{signal}}}}}]}}"#);
    let cases = [
        (format!("{{\n{ball}\n, x }}"), Wrong::Mistake(3)),
        (format!("{{\n{ball}, \n\"lives\": {{\"value\":\n1e30}}}}"), Wrong::TooLarge(4)),
        (format!("{{\"balls\": [{}]}}", "{\"position\": [1, 1]}\n".repeat(40)), Wrong::TooManyBalls(17)),
        (bumper(r#""tx": 7"#), Wrong::NobodyWaits(7)),
        (bumper(r#""rx": -3"#), Wrong::NobodySends(-3)),
    ];
    for (text, wrong) in cases {
        assert_eq!(read(&text).err(), Some(wrong), "{text}");
    }
    let Ok(table) = read(&format!("{{{ball},\n\"rails\": [\n{{\"start\": [1, 1]}}, {{}}]}}")) else {
        panic!("a table")
    };
    assert_eq!((table.left_out, table.things.len()), (Some(3), 0));
}

/// A person may note a date or a number of their own on a table.
#[test]
fn a_number_that_nobody_uses_may_be_of_any_size() {
    let ball = r#""balls": [{"position": [300, 100]}]"#;
    for text in [
        format!(r#"{{"made": 20241122, {ball}}}"#),
        format!(r#"{{"id": {{"time": -1732234567e40}}, {ball}}}"#),
        format!(r#"{{{ball}, "bumpers": [{{"position": [100, 900], "value": 50000}}]}}"#),
        format!(r#"{{{ball}, "balls": [20241122]}}"#),
    ] {
        assert_eq!(read(&text).map(|table| table.left_out), Ok(None), "{text}");
    }
}

/// The shortest thing there is, as often as a file has room for, so any other file has fewer.
#[test]
fn whatever_fits_in_a_file_fits_in_a_table() {
    let mut text = String::from(r#"{"balls":[{"position":[9,9]}]"bumpers":["#);
    let mut count = 0;
    while text.len() + 18 + 2 <= LONGEST {
        text.push_str(r#"{"position":[0,0]}"#);
        count += 1;
    }
    text.push_str("]}");
    assert_eq!(read(&text).map(|table| table.things.len()), Ok(count));
}

#[test]
fn our_tables_can_be_played_but_the_one_that_shows_a_mistake() {
    for (ours, file) in OURS.iter().zip(&TABLES) {
        assert_eq!(file.name.strip_suffix(".json"), Some(ours.id));
        match read(str::from_utf8(file.bytes).expect("a text")) {
            Ok(table) => assert_eq!(table.left_out, None, "{}", ours.id),
            Err(wrong) => assert_eq!((ours.id, wrong), ("test-mistake", Wrong::NoBall)),
        }
    }
}
