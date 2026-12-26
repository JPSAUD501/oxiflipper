// SPDX-License-Identifier: GPL-3.0-only

//! What a card says against what Metroflip shows for the same one. The facts are put into its words here, so a fact that is
//! missing or wrong is a text that is not the same.

mod common;

#[path = "metroflip/calypso.rs"]
mod calypso;
#[path = "metroflip/names.rs"]
mod names;
#[path = "metroflip/others.rs"]
mod others;

use oxiflipper_known_cards::lists::Lookup;
use oxiflipper_known_cards::{Date, Money};

const PARIS: &[u8] = include_bytes!("../lists/navigo.csv");
const JAPAN: &[u8] = include_bytes!("../lists/suica.csv");

/// The names that are written in another way here, because Metroflip does without accents or leaves out a part.
const RENAMED: [(&str, &str); 11] = [
    ("Île-de-France Mobilités", "IDF Mobilites"),
    ("(Veolia)", "(VEOLIA)"),
    ("Paris Visite", "Paris-Visite"),
    ("75%", "75%%"),
    ("Saint-Lazare", "St Lazare"),
    ("Pass Pass", "PassPass"),
    ("TaM", "TAM"),
    ("OùRA", "Oura"),
    // It knows this network, and has no name for it.
    ("Transpole", "Unknown"),
    ("ù", "u"),
    ("î", "i"),
];

/// A name as Metroflip writes it.
fn theirs(name: &str) -> String {
    let name = RENAMED.iter().fold(name.to_owned(), |name, (ours, theirs)| name.replace(ours, theirs));
    name.replace(['é', 'è', 'ê'], "e").replace('É', "E").replace('ô', "o").replace('ç', "c")
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("it is text")
}

fn look_up(lookup: &mut Lookup, list: &[u8]) {
    list.chunks(512).take_while(|piece| lookup.read(piece)).count();
}

fn day(date: Date) -> String {
    format!("{:02}.{:02}.{:04}", date.day, date.month, date.year)
}

fn with_point(money: Money) -> String {
    let sign = if money.amount < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", money.amount.abs() / 100, money.amount.abs() % 100)
}
