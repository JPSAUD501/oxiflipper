// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Write;
use std::collections::BTreeSet;

use oxiflipper_files::{Error, Writer, parts};
use oxiflipper_known_cards::calypso::navigo::{
    self, Action, HolderKind, Line, Navigo, Outcome, Payment, Status, Transport,
};
use oxiflipper_known_cards::calypso::opus::{self, Opus, Tariff};
use oxiflipper_known_cards::calypso::ravkav::{self, RavKav};
use oxiflipper_known_cards::calypso::{Calypso, File, Loading, Memory, Place, Reading, lines};
use oxiflipper_known_cards::lists::Lookup;
use oxiflipper_known_cards::{Date, Moment};
use oxiflipper_nfc::blocks::{Message, Next, Talk};

use super::common::Files;
use super::{PARIS, day, look_up, text, theirs, with_point};

fn load(file: &str) -> Memory {
    let mut loading = Loading::default();
    parts::<Error>(file.as_bytes(), |part| loading.read(&part).map(drop)).expect("it opens");
    loading.finish().expect("it is a card")
}

/// Metroflip looks for the marks of the sale of an Opus ticket among the bits of its dates, so it depends on the days of
/// the ticket what it sees of it. This is what we say of these cards, and what it says.
const UNSEEN: [(&str, &str, &str); 3] = [
    ("opus: a card", "Sales Agent: RTM", "Sales Agent: 0x00"),
    ("opus: another holder", "Sales Agent: RTM", "Sales Agent: 0x00"),
    ("opus: four tickets, the others", "Contract inhibited\n", ""),
];

#[test]
fn a_card_says_what_metroflip_says() {
    let mut files = Files::default();
    for case in oxiflipper_golden::open("apps/metroflip-calypso").cases() {
        let mut ours = pages(&load(&files.next(case))).join("\x0C");
        if let Some((_, right, wrong)) = UNSEEN.iter().find(|(name, ..)| *name == case.name()) {
            assert!(ours.contains(right), "{}", case.name());
            ours = ours.replace(right, wrong);
        }
        assert_eq!(ours, text(case.quoted("pages")), "{}", case.name());
    }
}

/// The file that the harness opened in Metroflip is the one that is written here, and the one that Metroflip wrote opens
/// here, with its first lines in disorder.
#[test]
fn a_saved_card_opens_in_both() {
    let golden = oxiflipper_golden::open("apps/metroflip-calypso");
    let mut files = Files::default();
    for case in golden.cases() {
        let file = files.next(case);
        let memory = load(&file);
        let mut written = vec![0; 4096];
        let length = Writer::new(lines(&memory)).fill(&mut written);
        assert_eq!(text(written[..length].to_vec()), file, "{}", case.name());
        if case.find("saved").is_some() {
            // It leaves out the last contract and the last special event when they are empty.
            let saved = load(&text(case.quoted("saved")));
            assert_eq!(pages(&saved), pages(&memory));
            assert!(saved.records().all(|(place, record)| memory.get(place) == Some(record)));
        }
    }
}

/// A card that has the records of a file, as the one that Metroflip read.
struct Card {
    memory: Memory,
    chosen: u16,
}

impl Card {
    fn answer(&mut self, command: &[u8]) -> Vec<u8> {
        if let [0x94, 0xA4, 0x00, 0x00, 0x02, high, low, 0x00] = *command {
            self.chosen = u16::from_be_bytes([high, low]);
            return vec![0x90, 0x00];
        }
        let [0x94, 0xB2, record, 0x04, 0x1D] = *command else { panic!("Metroflip never asked {command:02X?}") };
        let file = File::ALL.into_iter().find(|file| file.id() == self.chosen).expect("it chose a file");
        match self.memory.get(Place { file, record }) {
            Some(record) => [&record[..], &[0x90, 0x00]].concat(),
            None => vec![0x6A, 0x83],
        }
    }
}

#[test]
fn a_reading_asks_what_metroflip_asks() {
    let golden = oxiflipper_golden::open("apps/metroflip-calypso");
    let case = golden.cases().iter().find(|case| case.find("asked").is_some()).expect("one is by radio");
    let mut card = Card { memory: load(&text(case.quoted("file"))), chosen: 0 };
    let mut reading = Reading::default();
    let mut asked = BTreeSet::new();
    loop {
        let mut command = Message::new();
        match reading.ask(&mut command) {
            Next::Send => reading.told(Ok(&card.answer(&command))),
            Next::Over => break,
            other => panic!("the card has no trouble, and it wants {other:?}"),
        }
        asked.insert(command.to_vec());
    }
    let theirs = text(case.quoted("asked"));
    assert!(theirs.split(' ').all(|command| asked.contains(&super::common::hex(command))));
    assert_eq!(*reading.memory(), card.memory);
}

/// None of it is ever shown by Metroflip, which looks for the first two under names that they do not have, and does not
/// look into the rest. The values are those that `tools/codes/metroflip/record.py` wrote into the bits that it names.
#[test]
fn an_event_of_a_rav_kav_has_its_place_and_price() {
    let golden = oxiflipper_golden::open("apps/metroflip-calypso");
    let mut files = Files::default();
    let mut of_name = golden.cases().iter().map(|case| (case.name(), files.next(case)));
    let (_, file) = of_name.find(|(name, _)| *name == "ravkav: with a place and a price").expect("it is there");
    let memory = load(&file);
    let Some(Calypso::RavKav(card)) = Calypso::new(&memory) else { panic!("it is a Rav-Kav") };
    let event = card.events().next().expect("it has events");
    assert_eq!((event.place, event.line, event.stop), (Some(1234), Some(480), Some(7)));
    assert_eq!((event.fare, event.paid.map(|paid| paid.amount)), (Some(9), Some(550)));
}

fn pages(memory: &Memory) -> Vec<String> {
    let number = memory.number().expect("the chip has a number");
    match Calypso::new(memory).expect("it has a network") {
        Calypso::Navigo(card) => of_navigo(&card, number),
        Calypso::Opus(card) => of_opus(&card, number),
        Calypso::RavKav(card) => of_ravkav(&card, number),
        Calypso::Other(network) => {
            vec![format!("\x1B#{} {number}:\n", theirs(network.name().unwrap_or("Unknown")))]
        }
    }
}

/// Metroflip shows zeros for a day that the card does not have.
fn or_zeros(date: Option<Date>) -> String {
    date.map_or("00.00.0000".to_owned(), day)
}

fn clock(at: Option<Moment>) -> String {
    let Moment { date, time } = at.expect("the time is one");
    format!("{}  {:02}:{:02}", day(date), time.hour, time.minute)
}

macro_rules! say {
    ($page:expr, $($words:tt)*) => { write!($page, $($words)*).expect("it is a string") };
}

fn of_navigo(card: &Navigo<'_>, number: u32) -> Vec<String> {
    let mut first = format!("\x1B#Navigo {number}:\n\x1B#Environment:\n");
    let environment = card.environment().expect("it is there");
    let holder = environment.holder.expect("somebody has it");
    let kind = match holder.kind {
        HolderKind::Anonymous => "Anonymous",
        HolderKind::Identified => "Identified",
        HolderKind::Personalized => "Personalized",
        HolderKind::OfNetwork => "Network Specific",
    };
    say!(first, "Card status: {kind}\n{}", if holder.is_linked { "Linked to an organization\n" } else { "" });
    let version = match environment.version.0 {
        1 => "Intercode I",
        2 => "Intercode II",
        _ => "Unknown",
    };
    say!(first, "App Version: {version} - v{}\nCountry: France\nNetwork: IDFM\n", environment.version.1);
    say!(first, "End of validity:\n{}\n", or_zeros(environment.ends));

    let contracts: Vec<_> = card.contracts().collect();
    let tariff_of =
        |number: u8| contracts.iter().find(|(at, _)| *at == number).and_then(|(_, contract)| contract.tariff);
    let mut pages = vec![first];
    pages.extend(contracts.iter().map(|(number, contract)| navigo_contract(*number, contract)));
    pages.extend(card.events().enumerate().map(|(at, event)| {
        let mut page = format!("\x1B#Event {}:\n", at + 1);
        navigo_event(&mut page, &event, None);
        if let Some(gate) = event.gate {
            say!(page, "Gate: {gate}\n");
        }
        if let Some(door) = event.door() {
            say!(page, "Door: {}\nSide: {}\n", door.number, if door.is_left { "left" } else { "right" });
        }
        if let Some(device) = event.device() {
            say!(page, "Device: {device}\n");
        }
        if let Some(mission) = event.mission {
            say!(page, "Mission: {mission}\n");
        }
        if let Some(vehicle) = event.vehicle {
            say!(page, "Vehicle: {vehicle}\n");
        }
        let contract = event.contract.expect("each has one");
        say!(page, "Contract: {contract} - {}\n{}\n", tariff(tariff_of(contract)), clock(event.at));
        page
    }));
    pages.extend(card.special_events().enumerate().map(|(at, event)| {
        let mut page = format!("\x1B#Special Event {}:\n", at + 1);
        // Metroflip reads the device of these, too, and forgets to say that it is there.
        navigo_event(&mut page, &event, event.result);
        say!(page, "{}\n", clock(event.at));
        page
    }));
    pages
}

fn tariff(code: Option<u16>) -> String {
    let code = code.unwrap_or(0);
    navigo::tariff(code).map_or(code.to_string(), theirs)
}

fn provider(code: Option<u8>) -> String {
    let code = code.unwrap_or(0);
    navigo::provider(code).map_or(code.to_string(), theirs)
}

fn navigo_contract(number: u8, contract: &navigo::Contract) -> String {
    let mut page = format!("\x1B#Contract {number}:\nType: {}\n", tariff(contract.tariff));
    if let Some(trips) = contract.trips {
        say!(page, "Remaining Tickets: {}\nLast load: {}\n", trips.left, trips.loaded);
    }
    say!(page, "Valid from: {}\n", or_zeros(contract.starts));
    if let Some(ends) = contract.ends {
        say!(page, "to: {}\n", day(ends));
    }
    if let Some(serial) = contract.serial {
        say!(page, "TCN Number: {serial}\n");
    }
    if let Some(price) = contract.price {
        say!(page, "Amount: {} EUR\n", with_point(price));
    }
    if let Some(payment) = contract.payment {
        let payment = match payment {
            Payment::Phone => "Apple Pay/Google Pay",
            Payment::Debit => "Debit PME",
            Payment::Cash => "Cash",
            Payment::MobilityCheck => "Mobility Check",
            Payment::Check => "Check",
            Payment::VacationCheck => "Vacation Check",
            Payment::Card => "Payment Card",
            Payment::Telepayment => "Telepayment",
            Payment::Remote => "Remote Payment",
            Payment::Voucher => "Voucher, Prepayment, Exchange Voucher, Travel Voucher",
            Payment::DiscountVoucher => "Discount Voucher",
            Payment::Other(_) => "Unknown",
        };
        say!(page, "Payment Method: {payment}\n");
    }
    if let Some(zones) = contract.zones {
        // Metroflip counts them from the wrong end.
        let zones: Vec<u8> = zones.all().map(|zone| 6 - zone).collect();
        match (zones.iter().min(), zones.iter().max()) {
            (Some(1), Some(5)) => say!(page, "All Zones (1-5)\n"),
            (Some(first), Some(last)) if first == last => say!(page, "Zone {first}\n"),
            (Some(first), Some(last)) => say!(page, "Zones {first}-{last}\n"),
            _ => say!(page, "Unknown\n"),
        }
    }
    say!(page, "Sold on: {}\nSales Agent: {}\n", or_zeros(contract.sold), provider(contract.seller));
    let status = match contract.status.unwrap_or(Status::NeverUsed) {
        Status::NeverUsed => "Valid (never used)",
        Status::Used => "Valid (used)",
        Status::ToBeRenewed => "Renewal required",
        Status::NotValidable => "Not validable",
        Status::Blocked => "Blocked",
        Status::Suspended => "Suspended",
        Status::Invalid => "Invalid",
        Status::Refunded => "Refunded",
        Status::Erasable => "Erasable",
        Status::Other(_) => "Unknown",
    };
    say!(page, "Sales Terminal: {}\nStatus: {status}\n", contract.device.unwrap_or(0));
    say!(page, "Authenticity Code: {}\n", contract.authenticator.unwrap_or(0));
    page
}

/// What it was and where, with how it went for a special one.
fn navigo_event(page: &mut String, event: &navigo::Event, result: Option<Outcome>) {
    let transport = event.transport.expect("each has one");
    let action = match event.action.expect("each has one") {
        Action::Entry => "Entry (First validation)".to_owned(),
        Action::Exit => "Exit".to_owned(),
        Action::Validation => "Validation".to_owned(),
        Action::Inspection => "Inspection".to_owned(),
        Action::Test => "Test validation".to_owned(),
        Action::EntryAtChange => "Entry (Interchange)".to_owned(),
        Action::ExitAtChange => "Exit (Interchange)".to_owned(),
        Action::Canceled => "Validation cancelled".to_owned(),
        Action::EntryFromStreet => "Entry (Public road)".to_owned(),
        Action::ExitToStreet => "Exit (Public road)".to_owned(),
        Action::Sale => "Distribution".to_owned(),
        Action::Invalidation => "Invalidation".to_owned(),
        Action::Other(code) => code.to_string(),
    };
    let name = match transport {
        Transport::UrbanBus => "Urban Bus",
        Transport::InterurbanBus => "Interurban Bus",
        Transport::Metro => "Metro",
        Transport::Tram => "Tram",
        Transport::CommuterTrain => "Train",
        Transport::Parking => "Parking",
        _ => "Unknown",
    };
    match (transport, event.line()) {
        (_, Some(Line::Rer(line))) => say!(page, "RER {line}\n{action}\n"),
        (_, Some(Line::ThreeBis)) => say!(page, "{name} 3 bis\n{action}\n"),
        (_, Some(Line::Tram(line))) => say!(page, "{name} {line}\n{action}\n"),
        (Transport::Tram, Some(Line::Number(line))) => say!(page, "{name} ?{line}?\n{action}\n"),
        (Transport::UrbanBus | Transport::InterurbanBus | Transport::Metro, Some(Line::Number(line))) => {
            say!(page, "{name} {line}\n{action}\n");
        }
        (
            Transport::UrbanBus
            | Transport::InterurbanBus
            | Transport::Metro
            | Transport::Tram
            | Transport::CommuterTrain,
            _,
        ) => say!(page, "{name}\n{action}\n"),
        _ => say!(page, "{name} - {action}\n"),
    }
    if let Some(result) = result {
        let result = match result {
            Outcome::Good => "OK".to_owned(),
            Outcome::TransferOrDysfunction => "Transfer / Dysfunction".to_owned(),
            Outcome::DisabledForFraud => "Disabled due to fraud".to_owned(),
            Outcome::DisabledForMoneyFraud => "Disabled due to monetary fraud".to_owned(),
            Outcome::CannotInvalidate => "Invalidation impossible".to_owned(),
            Outcome::SecondEntry => "Double validation (Entry)".to_owned(),
            Outcome::WrongZone => "Invalid zone".to_owned(),
            Outcome::Expired => "Contract expired".to_owned(),
            Outcome::SecondExit => "Double validation (Exit)".to_owned(),
            Outcome::Other(code) => code.to_string(),
        };
        say!(page, "Result: {result}\n");
    }
    let named = |lookup: Option<Lookup>| {
        let mut lookup = lookup?;
        look_up(&mut lookup, PARIS);
        lookup.found().map(theirs)
    };
    let place = event.place.unwrap_or(navigo::Place { group: 0, station: 0, part: 0 });
    let numbers = match place {
        _ if transport == Transport::CommuterTrain => format!("{}-{}-{}", place.group, place.station, place.part),
        navigo::Place { group, station: 0, part: 0 } => group.to_string(),
        navigo::Place { group, station, part: 0 } => format!("{group}-{station}"),
        navigo::Place { group, station, part } => format!("{group}-{station}-{part}"),
    };
    let station = named(Lookup::station_of_paris(event)).unwrap_or(numbers);
    let sector = event.sector().map(theirs).or_else(|| named(Lookup::sector_of_paris(event)));
    let sector = sector.unwrap_or(place.group.to_string());
    say!(page, "Transporter: {}\nStation: {station}\nSector: {sector}\n", provider(event.provider));
}

fn of_opus(card: &Opus<'_>, number: u32) -> Vec<String> {
    let provider = |code: Option<u8>| {
        let code = code.expect("each has one");
        opus::provider(code).map_or(format!("0x{code:02X}"), theirs)
    };
    let tariff = |tariff: Option<Tariff>| match tariff.expect("each has one") {
        Tariff::Month => "Monthly".to_owned(),
        Tariff::Week | Tariff::SecondWeek | Tariff::ThirdWeek => "Weekly".to_owned(),
        Tariff::Trips => "Single Trips".to_owned(),
        Tariff::StudentMonth => "Monthly Student".to_owned(),
        Tariff::Other(code) => format!("0x{code:02X}"),
    };
    let environment = card.environment().expect("it is there");
    let mut first = format!("\x1B#Opus {number}:\n\x1B#Environment:\nApp Version: {}\n", environment.version);
    say!(first, "Country: Canada\nNetwork: Opus\nEnd of validity:\n{}\n", or_zeros(environment.ends));
    let status = environment.status.expect("it has one");
    say!(first, "Issuer: {}\nCard status: {status}\n", environment.issuer.expect("it has one"));
    let is_used = environment.is_used.expect("it says so");
    say!(first, "Card utilisation: {}\n", if is_used { "Used" } else { "Not used" });
    say!(first, "Holder birth date: {}\n", or_zeros(environment.birthday));

    let contracts: Vec<_> = card.contracts().collect();
    let mut pages = vec![first];
    pages.extend(contracts.iter().map(|(number, contract)| {
        let mut page = format!("\x1B#Contract {number}:\nType: {}\n", tariff(contract.tariff));
        say!(page, "Provider: {}\nValid from: {}\n", provider(contract.provider), or_zeros(contract.starts));
        say!(page, "to: {}\nSold on: {}\n", or_zeros(contract.ends), clock(contract.sold));
        say!(page, "Sales Agent: {}\n", provider(contract.seller));
        say!(page, "{}Used: {}\n", if contract.is_inhibited { "Contract inhibited\n" } else { "" }, contract.is_used);
        page
    }));
    pages.extend(card.events().enumerate().map(|(at, event)| {
        let transport = match event.transport.expect("each has one") {
            opus::Transport::Bus => "Bus".to_owned(),
            opus::Transport::Metro => "Metro".to_owned(),
            opus::Transport::Other(code) => format!("0x{code:02X}"),
        };
        let line = event.line.expect("each has one");
        let line = opus::line(line).map_or(format!("0x{line:02X}"), str::to_owned);
        let mut page = format!("\x1B#Event {}:\n{transport} {line}\n", at + 1);
        say!(page, "Transporter: {}\nResult: {}\n", provider(event.provider), event.result.expect("each has one"));
        let number = event.contract.expect("each has one");
        let contract = contracts.iter().find(|(at, _)| *at == number).expect("the contract is there");
        say!(page, "Contract: {number} - {}\nSimulation: {}\n", tariff(contract.1.tariff), event.is_simulation);
        say!(page, "Date: {}\nFirst stamp: {}\n", clock(event.at), clock(event.first));
        page
    }));
    pages
}

fn of_ravkav(card: &RavKav<'_>, number: u32) -> Vec<String> {
    let environment = card.environment().expect("it is there");
    let mut first = match number {
        0 => "\x1B#Anonymous Rav-Kav:\n".to_owned(),
        number => format!("\x1B#RavKav {number}:\n"),
    };
    say!(first, "\x1B#Environment:\nEnd of validity:\n{}\n", day(environment.ends));
    // It writes the number where the version is, and then the version where nothing is read.
    say!(first, "Issue date:\n{}\nApp version: 0\n", day(environment.issued));
    // The way of paying is never found.
    say!(first, "App number: {}\nPay method: 0\n", environment.number);

    let mut pages = vec![first];
    // The others are not read.
    pages.extend(card.contracts().take(1).map(|(number, contract)| {
        let mut page = format!("\x1B#Contract {number}:\n");
        let balance = card.balance().expect("it was read").amount;
        if balance != 0 {
            // It has the amount in a number that is not exact enough for the largest ones.
            say!(page, "Balance: {:.2} ILS\n", f64::from((f64::from(balance) / 100.0) as f32));
        }
        say!(page, "Valid from: {}\n", day(contract.starts));
        if let Some(ends) = contract.ends {
            say!(page, "to: {}\n", day(ends));
        }
        let issuer = ravkav::issuer(contract.issuer).expect("the cases have one with a name");
        say!(page, "Issuer: {issuer}\nSold on: {}\n", day(contract.sold));
        say!(page, "Sale device: {}\nSale number: {}\n", contract.device, contract.sale);
        if let Some(restriction) = contract.restriction {
            say!(page, "Restriction code: {restriction}\n");
        }
        if let Some(minutes) = contract.minutes {
            say!(page, "Restriction duration: \n{minutes} minutes\n");
        }
        say!(page, "Contract version: {}\n", contract.version);
        say!(page, "Journey interchanges flag: {}\n", u8::from(contract.has_changes));
        page
    }));
    pages.extend(card.events().enumerate().map(|(at, event)| {
        let mut page = format!("\x1B#Event {}:\nTime:\n{}\n", at + 1, clock(Some(event.at)));
        say!(page, "Service provider: {}\nArea ID: {}\n", event.issuer, event.area);
        say!(page, "Contract ID: {}\nEvent Type: {}\n", event.contract, event.kind);
        say!(page, "Event Interchange Flag: {}\n", u8::from(event.is_change));
        page
    }));
    pages
}
