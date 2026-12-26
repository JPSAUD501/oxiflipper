// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn card(text: &str) -> Card {
    text.parse().expect("a card")
}

fn cards(text: &str) -> Vec<Card> {
    text.split_whitespace().filter(|word| *word != "-").map(card).collect()
}

/// Two are ours: an ace is under a two and not over a king, in a column and in a home.
#[test]
fn a_card_goes_where_it_does_in_momentum() {
    let golden = oxiflipper_golden::open("apps/solitaire");
    for case in golden.cases().iter().filter(|case| case.find("column").is_some() && case.find("pack").is_none()) {
        let this = card(case.name());
        let there = |field: &str, other: Option<Card>| {
            let name = other.map_or("-".to_owned(), |other| other.to_string());
            case.get(field).split(' ').any(|word| word == name)
        };
        for other in Card::PACK.into_iter().map(Some).chain([None]) {
            let ranks = (this.rank, other.map(|other| other.rank));
            if !matches!(ranks, (Rank::Ace, Some(Rank::Two)) | (Rank::King, Some(Rank::Ace))) {
                assert_eq!(goes_on(this, other), there("column", other), "{this} on {other:?}");
            }
            if !matches!(ranks, (Rank::Ace, Some(Rank::King))) {
                assert_eq!(goes_home(this, other), there("home", other), "{this} home on {other:?}");
            }
        }
    }
}

/// The same cards and the same keys, and in the end the same table. Each key also says whether it was a mistake.
#[test]
fn a_game_goes_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/solitaire");
    for case in golden.cases().iter().filter(|case| case.find("pack").is_some()) {
        let pack = cards(case.get("pack")).try_into().expect("52 cards");
        let mut table = Table::deal(Deck::of([pack]));
        let mut did = String::new();
        for (at, letter) in case.get("keys").chars().enumerate() {
            let key = match letter.to_ascii_lowercase() {
                'l' => Key::Left,
                'r' => Key::Right,
                'u' => Key::Up,
                'd' => Key::Down,
                _ => Key::Ok,
            };
            let mut results = vec![table.press(key)];
            let is_free = table.hand.is_empty();
            if letter.is_ascii_uppercase() {
                results.push(table.hold(key));
            }
            assert!(!results.contains(&Did::Finish), "{}: key {at}", case.name());
            did.push(match () {
                () if letter == 'K' && is_free => '-',
                () if results.contains(&Did::Refused) => 'x',
                () => '.',
            });
        }
        assert_eq!(did, case.get("did"), "{}", case.name());

        assert_eq!(table.stock[..], cards(case.get("stock")), "{}", case.name());
        assert_eq!(table.waste[..], cards(case.get("waste")), "{}", case.name());
        assert_eq!(table.hand[..], cards(case.get("hand")), "{}", case.name());
        let homes = table.homes.map(|top| top.map_or("-".to_owned(), |top| top.to_string()));
        assert_eq!(homes.join(" "), case.get("homes"), "{}", case.name());
        let hidden = table.columns.map(|column| column.hidden.to_string());
        assert_eq!(hidden.join(" "), case.get("hidden"), "{}", case.name());
        for (column, theirs) in table.columns.iter().zip(case.all("column")) {
            assert_eq!(column.cards[..], cards(theirs), "{}", case.name());
        }
        let place = match table.cursor.place() {
            Place::Stock => "0 0".to_owned(),
            Place::Waste => "1 0".to_owned(),
            Place::Home(home) => format!("{} 0", home + 3),
            Place::Column(column) => format!("{column} 1 {}", table.cursor.depth),
        };
        assert!(case.get("cursor").starts_with(&place), "{}: {place}", case.name());
        let end = match () {
            () if table.is_solved() => "solved",
            () if table.can_finish() => "quick",
            () => "none",
        };
        assert_eq!(end, case.get("end"), "{}", case.name());

        if end == "quick" {
            table.put_back();
            while let Some((card, _, home)) = table.take_next() {
                assert!(goes_home(card, table.homes[home]), "{}: {card}", case.name());
                table.homes[home] = Some(card);
            }
            assert!(table.is_solved(), "{}", case.name());
        }
    }
}
