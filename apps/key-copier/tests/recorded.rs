// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use oxiflipper_golden::Case;
use oxiflipper_key_copier::formats::{FORMATS, Format};
use oxiflipper_key_copier::key::Key;
use oxiflipper_key_copier::outline::{self, middle};

type Dots = BTreeSet<(i32, i32)>;

fn formats(golden: &oxiflipper_golden::Golden) -> impl Iterator<Item = (&Case, &'static Format)> {
    assert_eq!(golden.cases().len(), FORMATS.len());
    golden.cases().iter().map(|case| {
        let format = FORMATS.iter().find(|format| format.name == case.get("name"));
        (case, format.unwrap_or_else(|| panic!("there is no {}", case.get("name"))))
    })
}

/// Whatever is on the display.
fn dots(key: &Key) -> Dots {
    let mut dots = Dots::new();
    outline::draw(key, |x, y| {
        if (0..128).contains(&x) && (0..64).contains(&y) {
            dots.insert((x, y));
        }
    });
    dots
}

/// From `62:0-101,103 63:7`.
fn recorded(rows: &str) -> Dots {
    let number = |text: &str| text.parse::<i32>().expect("a number");
    let mut dots = Dots::new();
    for row in rows.split_whitespace() {
        let (y, runs) = row.split_once(':').expect("a row");
        for run in runs.split(',') {
            let (from, to) = run.split_once('-').unwrap_or((run, run));
            dots.extend((number(from)..=number(to)).map(|x| (x, number(y))));
        }
    }
    dots
}

#[test]
fn every_format_has_the_numbers_of_momentum() {
    for (case, format) in formats(&oxiflipper_golden::open("apps/keys")) {
        let inches = |name| (case.get(name).parse::<f64>().expect("a number") * 10_000.0).round() as u32;
        let count = |name| case.get(name).parse::<u8>().expect("a number");
        let theirs = Format {
            maker: format.maker,
            name: format.name,
            sheet: format.sheet,
            has_two_sides: count("sides") == 2,
            stops_at_tip: count("stop") == 2,
            first: inches("first"),
            apart: inches("apart"),
            cuts: count("pins"),
            flat: inches("flat"),
            last: inches("last"),
            tip: inches("tip"),
            blade: inches("blade"),
            deeper: inches("deeper"),
            from: count("from"),
            to: count("to"),
            neighbors: count("neighbors"),
        };
        assert_eq!(*format, theirs);
        assert_eq!((format.maker, format.sheet), (case.get("maker"), case.get("sheet")));
        // Ours has no field for it, because it is the same in all of them.
        assert_eq!(case.get("angle"), "90");
    }
}

#[test]
fn the_same_keys_make_the_same_cuts() {
    for (case, format) in formats(&oxiflipper_golden::open("apps/keys")) {
        for play in case.all("play") {
            let (buttons, theirs) = play.split_once(", cuts: ").expect("cuts");
            let (mut key, mut at) = (Key::new(format), 0);
            for button in buttons.chars() {
                match button {
                    'L' => at = at.max(1) - 1,
                    'R' => at = (at + 1).min(key.cuts().len() - 1),
                    // What is refused stays as it was, and so it does in theirs.
                    up_or_down => _ = key.cut(at, up_or_down == 'D'),
                }
            }
            assert_eq!(
                format!("{}, selected: {}", key.pattern().as_str(), at + 1),
                theirs,
                "{}: {buttons}",
                format.name
            );
        }
    }
}

/// Where the sides of two cuts meet, Momentum's lines leave gaps or end too early. Ours is what a cutter leaves there, so
/// these keys only have to be as deep in the middle of each cut.
#[test]
fn the_outline_is_the_one_of_momentum() {
    let (mut whole, mut in_part) = (0, 0);
    for (case, format) in formats(&oxiflipper_golden::open("apps/keys")) {
        for draw in case.all("draw") {
            let (cuts, rows) = draw.split_once(", ").expect("rows");
            let key = Key::parse(format.name, cuts).expect("cuts that the format has");
            let (ours, theirs) = (dots(&key), recorded(rows));
            for at in 0..key.cuts().len() {
                let x = middle(format, at);
                let column = |dots: &Dots| dots.range((x, 0)..(x + 1, 0)).copied().collect::<Vec<_>>();
                assert_eq!(column(&ours), column(&theirs), "{} {cuts}, at {x}", format.name);
            }
            if is_apart(&key) {
                // At the end of a side their lines go on for one dot more.
                let is_near = |dots: &Dots, dot: &(i32, i32)| {
                    dots.iter().any(|other| dot.0.abs_diff(other.0).max(dot.1.abs_diff(other.1)) <= 1)
                };
                assert!(ours.iter().all(|dot| is_near(&theirs, dot)), "{} {cuts}", format.name);
                assert!(theirs.iter().all(|dot| is_near(&ours, dot)), "{} {cuts}", format.name);
                whole += 1;
            } else {
                in_part += 1;
            }
        }
    }
    assert_eq!((whole, in_part), (120, 145));
}

/// Whether no side of a cut reaches the bottom of another one.
fn is_apart(key: &Key) -> bool {
    let format = key.format();
    let apart = f64::from(format.apart - format.flat) - 100.0;
    let depths = key.cuts().iter().map(|cut| f64::from(u32::from(cut - format.from) * format.deeper));
    depths.collect::<Vec<_>>().windows(2).all(|two| two[0] + two[1] <= apart)
}
