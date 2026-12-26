// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_known_cards::calypso::{navigo, opus, ravkav};
use oxiflipper_known_cards::desfire::systems::SYSTEMS;
use oxiflipper_known_cards::felica::japan::Station;
use oxiflipper_known_cards::lists::Lookup;
use oxiflipper_known_cards::st25tb::intertic::city_of;

use super::{JAPAN, PARIS, look_up, text, theirs};

fn table(name: &str) -> String {
    let golden = oxiflipper_golden::open("apps/metroflip-names");
    let case = golden.cases().iter().find(|case| case.name() == name).expect("the table is there");
    text(case.quoted("text"))
}

/// All codes that have a name, each with it.
fn all<T: Copy + core::fmt::Display>(codes: impl Iterator<Item = T>, name: fn(T) -> Option<&'static str>) -> String {
    let lines: Vec<_> = codes.filter_map(|code| Some(format!("{code} {}", theirs(name(code)?)))).collect();
    lines.join("\n")
}

#[test]
fn the_same_codes_have_the_same_names() {
    assert_eq!(all(0..=u8::MAX, opus::provider), table("opus-provider"));
    assert_eq!(all(0..512, opus::line), table("opus-line"));
    assert_eq!(all(0..=u8::MAX, navigo::provider), table("navigo-provider"));
    assert_eq!(all(0..=u16::MAX, navigo::tariff), table("navigo-tariff"));
    let systems = SYSTEMS.iter().map(|system| {
        let [high, middle, low] = system.application;
        // It has the names of its own parsers for those that it can read.
        let (name, access) = match system.is_locked {
            true => (system.name.to_owned(), "locked"),
            false => (system.name.to_lowercase(), "open"),
        };
        format!("{high:02X}{middle:02X}{low:02X} {name}, {}, {access}", system.company)
    });
    // One of the two numbers of myki has the name of the card in the place of the company.
    let table_of_systems = table("system").replace("F010F2 myki, myki", "F010F2 myki, TV");
    assert_eq!(systems.collect::<Vec<_>>().join("\n"), table_of_systems);
}

/// Metroflip writes into the names what became of those who had them, and here only the name is left.
#[test]
fn an_issuer_has_its_name_without_its_history() {
    let table = table("ravkav-issuer");
    let theirs = |code: u8| table.lines().find_map(|line| line.strip_prefix(&format!("{code} ")));
    for code in 0..=u8::MAX {
        match (ravkav::issuer(code), theirs(code)) {
            (Some(ours), Some(theirs)) => assert!(theirs.contains(ours), "{code}: {ours}, {theirs}"),
            (ours, theirs) => assert_eq!(ours, theirs, "{code}"),
        }
    }
}

#[test]
fn a_city_is_found_by_its_numbers() {
    for line in table("city").lines() {
        let mut words = line.splitn(3, ' ');
        let mut word = || words.next().expect("it has three");
        let authority = u16::from_str_radix(word(), 16).expect("it is a number");
        let city = city_of(authority, word().parse().expect("it is a number")).expect("it is known");
        let operator = city.operator.map(|operator| format!(" / {operator}")).unwrap_or_default();
        assert_eq!(format!("{}, {}{operator}", city.name, city.network), word());
    }
}

fn station(transport: navigo::Transport, place: navigo::Place) -> Lookup {
    let mut event = navigo::Event::default();
    event.transport = Some(transport);
    event.place = Some(place);
    let mut lookup = Lookup::station_of_paris(&event).expect("it has a list");
    look_up(&mut lookup, PARIS);
    lookup
}

/// Stations out of all lists of Metroflip, and some that are on none, for which it shows the numbers.
#[test]
fn a_station_of_paris_has_the_name_of_metroflip() {
    for (kind, transport) in [("metro", 3), ("tram", 4), ("train", 5)] {
        for line in table(&format!("{kind}-station")).lines() {
            let mut words = line.splitn(4, ' ');
            let mut number = || words.next().and_then(|word| word.parse::<u8>().ok()).expect("it is a number");
            let place = navigo::Place { group: number(), station: number(), part: number() };
            let name = words.next().expect("it has a name");
            let lookup = station(navigo::Transport::of(transport), place);
            let is_number = name.starts_with(&format!("{}-", place.group)) || name == place.group.to_string();
            assert_eq!(lookup.found(), (!is_number).then_some(name), "{line}");
        }
    }
}

/// The lists were made out of many files, and a number written in another way would never be found.
#[test]
fn every_line_of_the_lists_is_found() {
    for line in str::from_utf8(PARIS).expect("it is text").lines() {
        let mut words = line.split(',');
        let transport = match words.next() {
            Some("metro") => navigo::Transport::Metro,
            Some("tram") => navigo::Transport::Tram,
            Some("train") => navigo::Transport::CommuterTrain,
            other => panic!("there is no list for {other:?}"),
        };
        let mut number = || words.next().and_then(|word| word.parse().ok()).expect("it is a number");
        let mut place = navigo::Place { group: number(), station: number(), part: 0 };
        if transport != navigo::Transport::Metro {
            place.part = number();
        }
        assert_eq!(station(transport, place).found(), words.next(), "{line}");
    }
    for line in str::from_utf8(JAPAN).expect("it is text").lines() {
        let words: Vec<_> = line.split(',').collect();
        let hex = |at: usize| u8::from_str_radix(words[at], 16).expect("it is a number");
        let station = Station { area: hex(0), line: hex(1), station: hex(2) };
        let mut lookup = Lookup::station_of_japan(station);
        look_up(&mut lookup, JAPAN);
        let found = lookup.found_in_japan().expect("it is there");
        assert_eq!((found.line, found.name), (words[3], words[4]), "{line}");
        assert_eq!(found.railway.is_none(), station.line == 0, "{line}");
    }
}
