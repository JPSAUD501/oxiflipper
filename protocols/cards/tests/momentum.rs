// SPDX-License-Identifier: GPL-3.0-only

//! What a card says against the texts that Momentum's NFC app shows for the same file. The facts are put into its words
//! here, so a fact that is missing or wrong is a text that is not the same.

mod common;

use core::fmt::Write;

use common::{Files, look};
use oxiflipper_known_cards::desfire::clipper::{Agency, Clipper, Stop};
use oxiflipper_known_cards::desfire::itso::Itso;
use oxiflipper_known_cards::desfire::myki::Myki;
use oxiflipper_known_cards::desfire::opal::{Mode, Off, On, Opal, Usage};
use oxiflipper_known_cards::felica::arcade::{Arcade, Maker};
use oxiflipper_known_cards::lists::Lookup;
use oxiflipper_known_cards::st25tb::mykey::MyKey;
use oxiflipper_known_cards::ultralight::all_in_one::{AllInOne, Layout};
use oxiflipper_known_cards::ultralight::sonicare::{Color, Sonicare};
use oxiflipper_known_cards::ultralight::trt::Trt;
use oxiflipper_known_cards::ultralight::ventra::{Product, State, UseKind, Ventra};
use oxiflipper_known_cards::{Date, Known, Moment, Money, Time};

/// Where Momentum is wrong or says nothing, and this is right. It gives what Momentum would say, had it known.
const BETTER: [(&str, &str); 3] = [
    ("itso: the first byte is below 16", "\x1B#ITSO Card\n633597 0123 4567 8901 \nExpiry: 01-10-2025"),
    ("itso: the ninth byte is below 16", "\x1B#ITSO Card\n633597 0123 4507 8901 \nExpiry: 01-10-2025"),
    // Its count of seconds since 1970 is full in 2106, and starts again.
    ("itso: another number and day", "\x1B#ITSO Card\n633597 9876 5432 1098 \nExpiry: 06-06-2176"),
];

/// Here ours has no number, and Momentum shows what is no number as one.
const NOT_A_NUMBER: &str = "aic: with something that is not a digit";

#[test]
fn a_card_says_what_momentum_says() {
    let mut files = Files::default();
    let golden = oxiflipper_golden::open("nfc-cards/cards");
    for case in golden.cases() {
        let file = files.next(case);
        if case.name() == NOT_A_NUMBER {
            look(&file, |known| {
                let Some(Known::Arcade(arcade)) = known else { panic!("it is a card of an arcade") };
                assert_eq!(arcade.access_code, None);
            });
            continue;
        }
        let better = BETTER.iter().find(|(name, _)| *name == case.name()).map(|(_, text)| (*text).to_owned());
        let theirs = better.or_else(|| {
            (case.get("text") != "none").then(|| String::from_utf8(case.quoted("text")).expect("it is ASCII"))
        });
        let ours = look(&file, |known| known.and_then(|known| shown(&known)));
        assert_eq!(ours, theirs.map(|text| without_codes(&text)), "{}", case.name());
    }
}

/// Momentum writes the code of a stop after its name, where ours only has the name.
fn without_codes(text: &str) -> String {
    let lines = text.split_inclusive('\n').map(|line| match line.split_once(" (") {
        Some((stop, _)) if stop.starts_with("On: ") || stop.starts_with("Off: ") => match stop.ends_with("Unknown") {
            true => line.to_owned(),
            false => format!("{stop}\n"),
        },
        _ => line.to_owned(),
    });
    // There are two T in the name of this station of BART.
    lines.collect::<String>().replace("Lake Merrit\n", "Lake Merritt\n")
}

/// Of the systems that have only a name, Momentum says nothing.
fn shown(known: &Known) -> Option<String> {
    let mut text = String::new();
    match known {
        Known::AllInOne(ticket) => all_in_one(&mut text, ticket),
        Known::Sonicare(head) => sonicare(&mut text, head),
        Known::Trt(ticket) => trt(&mut text, ticket),
        Known::Ventra(ticket) => ventra(&mut text, ticket),
        Known::Clipper(card) => clipper(&mut text, card),
        Known::Itso(card) => itso(&mut text, card),
        Known::Myki(card) => myki(&mut text, card),
        Known::Opal(card) => opal(&mut text, card),
        Known::MyKey(key) => mykey(&mut text, key),
        Known::Arcade(card) => arcade(&mut text, card),
        Known::System(_) => return None,
        other => panic!("Momentum does not know {other:?}"),
    }
    .expect("it is a string");
    Some(text)
}

type Written = core::fmt::Result;

fn dollars(money: Money) -> String {
    let (whole, cents) = (money.amount / 100, money.amount.abs() % 100);
    format!("{whole}.{cents:02}")
}

fn day_first(date: Date, separator: &str) -> String {
    format!("{:02}{separator}{:02}{separator}{:04}", date.day, date.month, date.year)
}

fn year_first(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

fn minutes(time: Time) -> String {
    format!("{:02}:{:02}", time.hour, time.minute)
}

fn all_in_one(text: &mut String, ticket: &AllInOne) -> Written {
    assert_eq!(ticket.rides_left.is_some(), matches!(ticket.layout, Layout::A | Layout::D));
    write!(text, "\x1B#All-In-One\nNumber: {}\nRides left: {}", ticket.number, ticket.rides_left.unwrap_or(137))
}

fn sonicare(text: &mut String, head: &Sonicare) -> Written {
    let color = if head.color == Color::White { "White" } else { "Unknown" };
    let (hours, minutes, seconds) = (head.seconds / 3600, head.seconds / 60 % 60, head.seconds % 60);
    writeln!(text, "\x1B#Philips Sonicare head\nColor: {color}\nTime brushed: {hours:02}:{minutes:02}:{seconds:02}")
}

fn trt(text: &mut String, ticket: &Trt) -> Written {
    write!(text, "\x1B#TRT Tianjin Metro\nSingle-Use Ticket\nBalance: {} RMB\n", dollars(ticket.balance))?;
    write!(text, "Sale Date: \n{} {}", year_first(ticket.sold.date), minutes(ticket.sold.time))
}

fn ventra(text: &mut String, ticket: &Ventra) -> Written {
    // The clock of the oracle: 1,700,000,000 seconds since 1970.
    let now = Moment {
        date: Date::new(2023, 11, 14).expect("there is such a day"),
        time: Time { hour: 22, minute: 13, second: 20 },
    };
    let product = match ticket.product {
        Product::Single => "Single".to_owned(),
        Product::OneDay => "1-Day".to_owned(),
        Product::ThreeDays => "3-Day".to_owned(),
        Product::Other(code) => format!("0x{code:02X}"),
    };
    let state = match ticket.state(now) {
        State::New => "NEW",
        State::Active => "ACT",
        State::Used => "USED",
        State::Expired => "EXP",
        State::Unknown => "???",
    };
    let end = ticket.valid_until;
    writeln!(text, "\x1B#Ventra {product} ({state})\nExp: {} {}", year_first(end.date), minutes(end.time))?;
    if let Some(rides) = ticket.rides_left(now).filter(|rides| *rides > 0) {
        writeln!(text, "Rides left: {rides}")?;
    }
    for entry in ticket.uses {
        let Some(entry) = entry else {
            writeln!(text, "-- EMPTY --")?;
            continue;
        };
        match entry.kind {
            UseKind::Purchase => write!(text, "P {:04X}", entry.place)?,
            UseKind::Train => write!(text, "T {:04X}", entry.place)?,
            UseKind::Bus => write!(text, "B {:5}", entry.place)?,
            UseKind::Other(_) => write!(text, "? {:04X}", entry.place)?,
        }
        let at = entry.at.expect("the time is one");
        writeln!(text, " {} {}", year_first(at.date), minutes(at.time))?;
    }
    write!(text, "TVM ID: {:04X}\nTx count: {}\n", ticket.machine, ticket.count)?;
    write!(text, "Hard Expiry: {}", year_first(ticket.expires))
}

/// Momentum shows the time of Greenwich. All cases are far from the days on which the clocks change.
fn in_greenwich(there: Moment) -> String {
    let there = there.plus(if (4..=10).contains(&there.date.month) { 7 } else { 8 } * 3600);
    let Time { hour, minute, second } = there.time;
    format!("{}|{hour:02}:{minute:02}:{second:02} (UTC)", day_first(there.date, "-"))
}

fn clipper(text: &mut String, card: &Clipper<'_>) -> Written {
    let kind = if card.is_phone { "Mobile Device" } else { "Card" };
    let at = |before: &str, moment| format!("{before}Date: {}", in_greenwich(moment).replace('|', "\nTime: "));
    writeln!(text, "\x1B#Clipper\nSerial: {}\nBalance: ${}", card.serial, dollars(card.balance))?;
    let updated = card.updated.map_or("Never".to_owned(), |moment| at("", moment));
    writeln!(text, "Type: {kind}\n\x1B#Last Update\n{updated}")?;
    write!(
        text,
        "Terminal: 0x{:04x}\nTransaction Id: {}\nCounter: {}\n",
        card.terminal, card.transaction, card.counter
    )?;
    for journey in card.journeys() {
        let agency = match journey.agency {
            Agency::Other(code) => format!("Unknown ({code:04x})"),
            agency => {
                let name = agency.name().expect("only the others have none");
                format!("{name} ({:04x})", code_of(agency))
            }
        };
        writeln!(text, "\x1B#Ride Record\n{}", at("", journey.on_at))?;
        write!(text, "Fare: ${}\nAgency: {agency}\nOn: {}\n", dollars(journey.fare), stop(journey.on))?;
        if let Some(vehicle) = journey.vehicle {
            writeln!(text, "Vehicle id: {vehicle}")?;
        }
        if let Some((off, moment)) = journey.off {
            let moment = in_greenwich(moment).replace('|', "\nTime Off: ");
            writeln!(text, "Off: {}\nDate Off: {moment}", stop(off))?;
        }
    }
    Ok(())
}

fn code_of(agency: Agency) -> u16 {
    match agency {
        Agency::AcTransit => 0x01,
        Agency::Bart => 0x04,
        Agency::Caltrain => 0x06,
        Agency::CountyConnection => 0x08,
        Agency::GoldenGateTransit => 0x0B,
        Agency::SamTrans => 0x0F,
        Agency::SantaClara => 0x11,
        Agency::Muni => 0x12,
        Agency::GoldenGateFerry => 0x19,
        Agency::BayFerry => 0x1B,
        Agency::Other(code) => code,
    }
}

fn stop(stop: Stop) -> String {
    match stop {
        Stop::Station(name) => name.to_owned(),
        Stop::Street => "City Street".to_owned(),
        Stop::Zone(zone) => format!("Zone {zone}"),
        Stop::Unknown(code) => format!("Unknown ({code:04x})"),
    }
}

fn itso(text: &mut String, card: &Itso) -> Written {
    write!(text, "\x1B#ITSO Card\n{} \nExpiry: {}", card.number, day_first(card.expires, "-"))
}

fn myki(text: &mut String, card: &Myki) -> Written {
    write!(text, "\x1B#myki\nNo.: {} ", card.number)
}

fn opal(text: &mut String, card: &Opal) -> Written {
    let sign = if card.balance.amount < 0 { "-" } else { "" };
    let cents = card.balance.amount.abs();
    writeln!(text, "\x1B#Opal: ${sign}{}.{:02}\nNo.: {}", cents / 100, cents % 100, card.number)?;
    let mode = match card.mode {
        Mode::Rail => "Rail / Metro",
        Mode::FerryOrLightRail => "Ferry / Light Rail",
        Mode::Bus => "Bus",
        // Nothing else says so, but Momentum takes this code for the one that it made up for the ferry.
        Mode::ManlyFerry | Mode::Other(4) => "Manly Ferry",
        Mode::Other(_) => "Unknown mode",
    };
    let usage = match card.usage {
        Usage::New => "New / Unused",
        Usage::On(On::NewJourney) => "Tap on: new journey",
        Usage::On(On::TransferFromSameMode) => "Tap on: transfer from same mode",
        Usage::On(On::TransferFromOtherMode) => "Tap on: transfer from other mode",
        Usage::Off(Off::DistanceFare) => "Tap off: distance fare",
        Usage::Off(Off::FlatFare) => "Tap off: flat fare",
        Usage::Off(Off::Automatic) => "Automated tap off: failed to tap off",
        Usage::Off(Off::WithoutStart) => "Tap off: end of trip without start",
        Usage::Off(Off::Reversal) => "Tap off: reversal",
        Usage::Rejected => "Tap on: rejected",
        Usage::Other(_) => "Unknown usage",
    };
    let at = card.last_use.expect("the time is one");
    writeln!(text, "{mode}, {usage}\n{} at {}", day_first(at.date, "-"), minutes(at.time))?;
    writeln!(text, "Weekly journeys: {}, Txn #{}", card.weekly_journeys, card.transaction)?;
    if card.tops_up_itself {
        writeln!(text, "Auto-topup enabled")?;
    }
    if card.is_blocked {
        writeln!(text, "Card blocked")?;
    }
    assert_eq!(card.checksum, 0xBEEF);
    Ok(())
}

fn mykey(text: &mut String, key: &MyKey<'_>) -> Written {
    let MyKey::Works(key) = key else { return write!(text, "\x1B#MyKey\n\x1B#Bricked!\nBlock 6 is 0!") };
    writeln!(text, "\x1B#MyKey\nSerial#: {:08X}\nProd. date: {}", key.serial, day_first(key.made, "/"))?;
    writeln!(text, "Blank: {}", if key.is_blank { "yes" } else { "no" })?;
    write!(text, "LockID: {}", if key.may_be_locked { "maybe" } else { "no" })?;
    if let Some(count) = key.count() {
        writeln!(text, "\nOp. count: {count}")?;
        let Some(credit) = key.credit() else { return write!(text, "No history available!") };
        write!(text, "Current credit: {} euros\nOp. history (newest first):", dollars(credit))?;
    }
    key.history().try_for_each(|entry| {
        let date = entry.date.expect("the day is one");
        write!(text, "\n    {} {}", day_first(date, "/"), dollars(entry.credit))
    })
}

fn arcade(text: &mut String, card: &Arcade) -> Written {
    const LINE: &str = "::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::::";
    let maker = match card.maker {
        Maker::BandaiNamco => "Bandai Namco Passport",
        Maker::OldBandaiNamco => "Bandai Namco Passport (Old)",
        Maker::Konami => "Konami e-amusement pass",
        Maker::Sega => "SEGA Aime",
        Maker::Taito => "Taito NESiCA",
    };
    let Some(code) = card.access_code else { return Ok(()) };
    writeln!(text, "\x1B#Amusement IC Card\n{LINE}\nType:\n{maker}\n{LINE}")?;
    writeln!(text, "Access Code:\n{} \nBCD valid: Yes\n{LINE}", code.number)?;
    match code.serial {
        Some(serial) => {
            let check = if serial.is_right { "Passed" } else { "Invalid" };
            writeln!(text, "Decrypted serial number:\n{}\nCRC check: {check}", serial.number.plain())?;
        }
        None => writeln!(text, "Access code preamble wrong: expected 5, got {}", code.number.digits()[0])?,
    }
    write!(text, "{LINE}\nDecrypted S-PAD 0:\n")?;
    for half in card.block.chunks(8) {
        half.iter().try_for_each(|byte| write!(text, "{byte:02X} "))?;
        writeln!(text)?;
    }
    write!(text, "{LINE}")
}

/// The names of the lists that come with the app, found by both in the same files.
#[test]
fn a_bank_card_has_the_names_of_momentum() {
    let golden = oxiflipper_golden::open("nfc-cards/names");
    for case in golden.cases() {
        let (kind, code) = case.name().split_once(' ').expect("it has a code");
        let bytes = common::hex(code);
        let number = || u16::from_be_bytes(bytes[..].try_into().expect("two bytes"));
        let (mut lookup, list): (_, &[u8]) = match kind {
            "application" => (Lookup::application(&bytes), include_bytes!("../lists/aid.nfc")),
            "country" => (Lookup::country(number()), include_bytes!("../lists/country_code.nfc")),
            _ => (Lookup::currency(number()), include_bytes!("../lists/currency_code.nfc")),
        };
        list.chunks(5).take_while(|piece| lookup.read(piece)).count();
        let theirs = (case.get("name") != "none").then(|| case.quoted("name"));
        assert_eq!(lookup.found().map(str::as_bytes), theirs.as_deref(), "{}", case.name());
    }
}
