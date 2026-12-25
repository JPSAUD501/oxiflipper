// SPDX-License-Identifier: GPL-3.0-only

//! Our codes against those of the library in Momentum's app, dot by dot, and what fits against segno.

use oxiflipper_golden::Case;
use oxiflipper_qr::{Code, LAST, Level, Mode};

fn named<T: Copy>(name: &str, all: impl IntoIterator<Item = (&'static str, T)>) -> T {
    let found = all.into_iter().find(|(other, _)| *other == name);
    found.unwrap_or_else(|| panic!("nothing is called {name}")).1
}

fn mode(name: &str) -> Mode {
    named(name, ["numbers", "capitals", "bytes"].into_iter().zip(Mode::ALL))
}

fn level(name: &str) -> Level {
    named(name, ["low", "medium", "quartile", "high"].into_iter().zip(Level::ALL))
}

fn is_room(case: &Case) -> bool {
    case.name().starts_with("room ")
}

#[test]
fn a_text_gives_the_same_dots_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/qr");
    let codes = golden.cases().iter().filter(|case| !is_room(case)).collect::<Vec<_>>();
    assert_eq!(codes.len(), 48);
    for case in codes {
        let version = case.get("version").parse().expect("a version is a number");
        let text = case.quoted("text");
        let code = Code::new(&text, mode(case.get("mode")), version, level(case.get("level")));
        let code = code.unwrap_or_else(|| panic!("{} does not fit", case.name()));
        let rows = case.get("rows").split(' ').map(|row| u64::from_str_radix(row, 16).expect("a row is a number"));
        let ours = (0..code.side()).map(|y| (0..64).fold(0, |row, x| row | u64::from(code.is_dark(x, y)) << x));
        assert!(rows.eq(ours), "{}", case.name());
    }
}

#[test]
fn as_much_fits_as_the_standard_has_room_for() {
    let golden = oxiflipper_golden::open("apps/qr");
    let rooms = golden.cases().iter().filter(|case| is_room(case)).collect::<Vec<_>>();
    assert_eq!(rooms.len(), 12);
    for case in rooms {
        let (_, name) = case.name().split_once(' ').expect("it starts with room");
        let (mode, level) =
            name.split_once(' ').map(|(one, other)| (self::mode(one), self::level(other))).expect("both");
        let most = case.get("letters").split(' ').map(|most| most.parse::<usize>().expect("a number"));
        for (version, most) in (1..=LAST).zip(most) {
            assert!(level.fits(mode, version, most) && !level.fits(mode, version, most + 1), "{name} {version}");
        }
    }
}
