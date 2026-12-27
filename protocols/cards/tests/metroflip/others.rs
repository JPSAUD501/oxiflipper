// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write;

use oxiflipper_files::{Error, parts};
use oxiflipper_golden::{Case, unquote};
use oxiflipper_known_cards::felica::japan::{Entry, Kind, Loading, Railway, Station};
use oxiflipper_known_cards::lists::Lookup;
use oxiflipper_known_cards::st25tb::intertic::{Intertic, Nature, Use};
use oxiflipper_known_cards::type4::tmoney;
use oxiflipper_known_cards::{Date, Known, Time};
use oxiflipper_nfc::blocks::{Message, Next, Talk};

use super::common::{Files, hex, look};
use super::{JAPAN, look_up, text, with_point};

/// The cases of one kind of card, each with its file, if it has one.
fn cases_of(kind: &str, mut each: impl FnMut(&Case, String)) {
    let golden = oxiflipper_golden::open("apps/metroflip");
    let mut files = Files::default();
    for case in golden.cases() {
        let file = files.next(case);
        if case.name().starts_with(kind) {
            each(case, file);
        }
    }
}

fn minutes(time: Time) -> String {
    format!("{:02}:{:02}", time.hour, time.minute)
}

fn with_dashes(date: Date) -> String {
    format!("{:02}-{:02}-{:04}", date.day, date.month, date.year)
}

#[test]
fn a_ticket_says_what_metroflip_says() {
    cases_of("intertic", |case, file| {
        let ours = look(&file, |known| match known {
            Some(Known::Intertic(ticket)) => Some(ticket),
            None => None,
            other => panic!("it is no {other:?}"),
        });
        let city = ours.and_then(|ticket| ticket.city).map(|city| city.name);
        match (case.get("text"), case.name()) {
            // For those cities of which only the times are known, Metroflip compares a name that is not there.
            ("it crashed", "intertic: Amiens") => assert_eq!(city, Some("Amiens")),
            ("it crashed", _) => assert!(ours.is_some() && city.is_none()),
            // It says that it reads this one, and does not.
            (_, "intertic: the other product of the same shape") => assert_eq!(city, Some("Rennes")),
            (_, "intertic: another product" | "intertic: another country") => assert_eq!(ours, None),
            (_, name) => {
                let shown = text(case.quoted("text")).replace("Event", "");
                let shown: Vec<_> = shown.split_whitespace().collect();
                let shown = shown.join(" ");
                // It has the two uses in the order of the ticket, and here the last one is the first.
                let is_in_order = shown.contains("Last usage: USAGE_A");
                assert_eq!(ticket(&ours.expect("it is one"), is_in_order), shown, "{name}");
            }
        }
    });
}

/// The words of Metroflip, with one space between two.
fn ticket(ticket: &Intertic, is_in_order: bool) -> String {
    let city = ticket.city.expect("it is known");
    let operator = city.operator.map(|operator| format!(" / {operator}")).unwrap_or_default();
    let [last, before] = ticket.uses.map(usage);
    let (a, b, name) = if is_in_order { (last, before, "A") } else { (before, last, "B") };
    [
        // It only knows the number of the chip by radio, and not from a file.
        "\x1B#Star UID: 00 00 00 00 00 00 00 00 Country Code: 0x250 (France".to_owned(),
        format!("Organizational Authority: 0x{:02X}", ticket.authority),
        format!("Contract Application Version Number: {} Contract Provider: {}", ticket.version, ticket.provider),
        format!("Contract End Date: {}", with_dashes(ticket.ends)),
        format!("City: {} System: {}{operator}", city.name, city.network),
        format!("Last usage: USAGE_{name} Remaining Trips: {}", ticket.trips_left),
        format!("USAGE A: {a} USAGE B: {b}"),
    ]
    .join(" ")
}

fn usage(usage: Use) -> String {
    let at = usage.at.expect("the time is one");
    // Only these cities have a count, and Metroflip has names for some of the natures there.
    let has_names = usage.count.is_some();
    let nature = usage.nature.map(|nature| match nature {
        Nature::UrbanBus => "0x4 (urban bus)".to_owned(),
        Nature::Tram => "0x1 (tramway)".to_owned(),
        Nature::Other(code) if has_names => format!("0x{code:x} (?)"),
        Nature::Other(code) => format!("0x{code:x}"),
    });
    // For the same cities it writes this one with decimal digits after the x.
    let kind = usage.kind.map(|kind| if has_names { format!("0x{kind}") } else { format!("0x{kind:x}") });
    let mut text = format!("DateStamp: {} TimeStamp: {}", with_dashes(at.date), minutes(at.time));
    for (name, value) in [
        ("Count", usage.count.map(|count| count.to_string())),
        ("Code/Nature", nature),
        ("Code/Type", kind),
        ("GeoVehicleId", usage.vehicle.map(|vehicle| vehicle.to_string())),
        ("GeoRouteId", usage.line.map(|line| line.to_string())),
        ("Direction", usage.direction.map(|direction| direction.to_string())),
        ("Passengers", usage.passengers.map(|passengers| passengers.to_string())),
        ("ValidityTimeFirstStamp", usage.first.map(minutes)),
    ] {
        if let Some(value) = value {
            write!(text, " {name}: {value}").expect("it is a string");
        }
    }
    text
}

/// A file of Momentum's NFC app with the history of a card.
fn felica(blocks: &[Vec<u8>]) -> String {
    let mut file = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa\nUID: 01 01 0A 10 2F 1D 6C 05\n\
        Data format version: 2\nManufacture id: 01 01 0A 10 2F 1D 6C 05\nManufacture parameter: 05 31 43 45 46 82 B7 FF\n\
        IC Type: FeliCa Standard\nSystem found: 1\n\n\nSystem 00: 0003\n\nArea found: 1\n\
        Area 000: | Code 0000 | Services #000-#000 |\n\nService found: 1\n\
        Service 000: | Code 090F | Attrib. 0F | Public  | Random | Read Only  |\n"
        .to_owned();
    writeln!(file, "\nPublic blocks read: {}", blocks.len()).expect("it is a string");
    for (at, block) in blocks.iter().enumerate() {
        let data: Vec<_> = block.iter().map(|byte| format!("{byte:02X}")).collect();
        let data = data.join(" ");
        writeln!(file, "Block {at:04X}: | Service code 090F | Block index {at:02X} | Data: {data} |")
            .expect("it is a string");
    }
    file
}

#[test]
fn a_history_says_what_metroflip_says() {
    cases_of("japan", |case, _| {
        let blocks: Vec<_> = case.all("block").map(hex).collect();
        if blocks.is_empty() {
            return;
        }
        let history = look(&felica(&blocks), |known| match known {
            Some(Known::Japan(card)) => card.history().collect::<Vec<_>>(),
            other => panic!("it is no {other:?}"),
        });
        assert_eq!(history.len(), blocks.len(), "{}", case.name());
        for (entry, shown) in history.iter().zip(case.all("is")) {
            assert_entry(entry, &text(unquote(shown)));
        }
    });
}

/// The file has the number of one entry twice, and Metroflip skips the one that is not in its place.
#[test]
fn a_file_of_the_time_before_opens() {
    let golden = oxiflipper_golden::open("apps/metroflip");
    let case = golden.cases().iter().find(|case| case.name().starts_with("japan: a file")).expect("it is there");
    let mut loading = Loading::default();
    parts::<Error>(&case.quoted("file"), |part| loading.read(&part).map(drop)).expect("it opens");
    let log = loading.finish().expect("it is a card of Japan");
    let shown = text(case.quoted("text"));
    let shown: Vec<_> = shown.split('\x0C').collect();
    assert_eq!(log.history().count(), shown.len());
    for (entry, shown) in log.history().zip(shown) {
        assert_entry(&entry, shown);
    }
}

fn assert_entry(entry: &Entry, shown: &str) {
    let mut lines = shown.lines();
    let date = entry.date.expect("there is such a day");
    let kind = match entry.kind {
        Kind::Issued => "birthday".to_owned(),
        Kind::TopUp(_) => "top up".to_owned(),
        Kind::Train { .. } => "train".to_owned(),
        Kind::Bus { .. } => "bus".to_owned(),
        Kind::Shop { is_vending_machine, time, shop } => {
            let place = if is_vending_machine { "machine" } else { "shop" };
            format!("{place} {shop:04X} at {}", minutes(time.expect("the time is one")))
        }
        Kind::Other => "nothing".to_owned(),
    };
    let day = format!("{:04}-{:02}-{:02}", date.year, date.month, date.day);
    assert_eq!(Some(&*format!("{day}, {} yen, {kind}", entry.balance.amount)), lines.next());
    if let Kind::Train { from, to } = entry.kind {
        assert_station(Some(from), lines.next().expect("it starts somewhere"));
        assert_station(to, lines.next().expect("it ends somewhere"));
    }
}

fn assert_station(station: Option<Station>, shown: &str) {
    let Some(station) = station else {
        return assert_eq!(shown, "Unknown, ??, Unknown, 0, 0");
    };
    let mut lookup = Lookup::station_of_japan(station);
    look_up(&mut lookup, JAPAN);
    let Some(found) = lookup.found_in_japan() else {
        // Metroflip knows the line then, with something wrong for the number and the letters.
        let mut words = shown.split(", ");
        let line = words.next().expect("it has a line");
        assert_eq!(words.nth(1), Some("Unknown"), "{station:?}");
        let is_line = Railway::with_code(station.line).any(|railway| railway.name == line);
        return assert!(is_line || line == "Unknown", "{station:?}: {line}");
    };
    let Some(railway) = found.railway else {
        // The number is what was there from the entry before.
        return assert!(shown.starts_with("Unknown, ??, Unknown, "), "{station:?}: {shown}");
    };
    // It writes `0x1E`, and two of its lists have `0x1e`, so it finds none of those stations.
    if matches!((station.area, station.line), (0, 0x02 | 0x82))
        && format!("{:x}", station.station).contains(char::is_alphabetic)
    {
        return assert_eq!(shown.split(", ").nth(2), Some("Unknown"), "{station:?}");
    }
    // Two lines are called Kyoto, and Metroflip takes the first of them for both.
    let letters = if (station.line, railway.name) == (0x60, "Kyoto") { "A" } else { railway.letters };
    let (number, header) = (found.number.unwrap_or(0), found.letters.unwrap_or("0"));
    assert_eq!(format!("{}, {letters}, {}, {number}, {header}", railway.name, found.name), shown, "{station:?}");
}

#[test]
fn the_other_cards_say_what_metroflip_says() {
    cases_of("octopus", |case, file| {
        let ours = look(&file, |known| match known {
            Some(Known::Octopus(card)) => [card.balance_before_2017, card.balance_since_2017],
            other => panic!("it is no {other:?}"),
        });
        let ours = ours.map(|money| match with_point(money) {
            debt if debt.starts_with('-') => debt.replace('-', "-HK$ "),
            money => format!("HK$ {money}"),
        });
        let shown = text(case.quoted("text"));
        let theirs: Vec<_> = shown.lines().filter_map(|line| line.strip_prefix("Balance: ")).collect();
        assert_eq!(ours[..], theirs, "{}", case.name());
    });
    for kind in ["nol", "tmobilitat"] {
        cases_of(kind, |case, file| {
            let ours = look(&file, |known| match known {
                Some(Known::Nol(card)) => format!("\x1B#nol\n\nSerial No.: {}", card.number),
                // Without its number, only the application says what it is.
                Some(Known::System(system)) if system.name == "nol" => "none".to_owned(),
                Some(Known::TMobilitat(card)) => format!("\x1B#T-Mobilitat\nCard number: {}", card.number),
                other => panic!("it is no {other:?}"),
            });
            assert_eq!(ours, text(case.quoted("text")), "{}", case.name());
        });
    }
}

#[test]
fn a_reading_of_t_money_goes_as_that_of_metroflip() {
    cases_of("tmoney", |case, _| {
        let mut reading = tmoney::Reading::default();
        let mut asked = Vec::new();
        for answer in case.get("answers").split(' ') {
            let mut command = Message::new();
            assert_eq!(reading.ask(&mut command), Next::Send, "{}", case.name());
            asked.push(command.iter().map(|byte| format!("{byte:02X}")).collect::<String>());
            reading.told(Ok(&hex(answer)));
        }
        assert_eq!(asked.join(" "), case.get("asked"), "{}", case.name());
        let ours = reading.balance().map(|balance| format!("Balance: {} KRW", balance.amount));
        assert_eq!(ours.unwrap_or("none".to_owned()), text(case.quoted("text")), "{}", case.name());
    });
}
