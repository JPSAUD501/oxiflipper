// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Touch, Turn as Held};
use oxiflipper_kit::{App, Battery, Card as Slotted, Language, Naming, NoHardware, Units, With};
use oxiflipper_stage::{CLOCK, Silence, Slot, Still};

use super::*;
use crate::{Blackjack, Choice, Menu, Notice, Screen, Step};

fn cards(text: &str) -> Vec<Card> {
    text.split_whitespace().map(|card| card.parse().expect("a card")).collect()
}

#[test]
fn a_hand_is_worth_what_it_is_in_momentum() {
    let golden = oxiflipper_golden::open("apps/blackjack");
    for (count, hand) in golden.cases()[0].fields() {
        assert_eq!(total(&cards(hand)).to_string(), count, "{hand}");
    }
}

/// The app plays, with the cards of the record in the place of its own, and the player does the same. In the end of
/// each round both have as many cards as there and the money is the same, and the game is over when it is there.
#[test]
fn a_game_goes_as_in_momentum() {
    let golden = oxiflipper_golden::open("apps/blackjack");
    for case in &golden.cases()[1..] {
        let mut slot = Slot::new(Slotted::In(&[]));
        let (money, price) = (case.get("money"), case.get("price"));
        // Every step takes a moment, so that the test sees all of them.
        let settings = format!(
            "Filetype: Blackjack config file\nVersion: 1\nAnimationDuration: 1\nMessageDuration: 1\n\
             StartingMoney: {money}\nRoundPrice: {price}\n"
        );
        slot.put("blackjack.settings", settings.as_bytes());
        let mut random = Random::new(1);
        let mut with = With {
            now: 0,
            language: Language::English,
            units: Units::Metric,
            name: "Flipper",
            turn: Held::Landscape,
            clock: CLOCK,
            battery: Battery::default(),
            naming: Naming::default(),
            random: &mut random,
            files: &mut slot,
            sound: &mut Silence,
            device: &mut Still,
            hardware: &mut NoHardware,
            room: &mut [],
        };
        let mut app = Blackjack::open(None, &mut with);
        app.touch(Touch::Press(Key::Ok), true, &mut with);

        let mut actions = case.get("actions").chars();
        for (at, (given, ends)) in case.all("round").zip(case.all("ends")).enumerate() {
            assert_eq!(app.step, Step::Deal(0), "{}, round {at}", case.name());
            assert!(app.is_playing(), "{}, round {at}", case.name());
            let mut packs = [Card::PACK; PACKS];
            let given = cards(given);
            packs.as_flattened_mut()[..given.len()].copy_from_slice(&given);
            let bet = app.play.round.as_ref().expect("a round").bet;
            app.play.round = Some(Round::new(bet, Deck::of(packs)));

            while !matches!(app.step, Step::Say(Notice::Outcome(_))) {
                // Long enough for what comes by itself to take a key.
                with.now += 1_000;
                if app.step != Step::Choose {
                    app.wake(&mut with);
                    continue;
                }
                let choice = match actions.next() {
                    // Where Momentum does not offer it, the one who recorded this took a card.
                    Some('d') if app.choices().any(|choice| choice == Choice::Double) => Choice::Double,
                    Some('s') | None => Choice::Stay,
                    Some(_) => Choice::Hit,
                };
                while app.choice != choice {
                    app.touch(Touch::Press(Key::Down), false, &mut with);
                }
                app.touch(Touch::Press(Key::Ok), false, &mut with);
            }
            let round = app.play.round.as_ref().expect("a round");
            let ours = format!("{} {} {}", round.player.len(), round.dealer.len(), app.play.money);
            assert_eq!(ours, ends, "{}, round {at}", case.name());
            while !matches!(app.step, Step::Deal(0)) && app.is_playing() {
                with.now += 1_000;
                app.wake(&mut with);
            }
        }
        let is_over = matches!(app.screen, Screen::Menu { menu: Menu::Over, .. });
        assert_eq!(u8::from(is_over).to_string(), case.get("over"), "{}", case.name());
    }
}
