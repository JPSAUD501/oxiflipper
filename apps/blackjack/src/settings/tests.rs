// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Card;
use oxiflipper_stage::Slot;

use super::*;

/// As Momentum's app writes it when there is none.
const THEIRS: &str = "Filetype: Blackjack config file\nVersion: 1\n# Card animation duration in ms\n\
    AnimationDuration: 800\n# Popup message duration in ms\nMessageDuration: 1500\n# Player's starting money\n\
    StartingMoney: 200\n# Round price\nRoundPrice: 10\n# Enable sound effects\nSoundEffects: true\n";

#[test]
fn a_new_file_is_the_one_that_momentum_writes() {
    let mut slot = Slot::new(Card::In(&[]));
    assert_eq!(Settings::FIRST.save(&mut slot), Ok(()));
    assert_eq!(slot.text(FILE), Some(THEIRS));
}

#[test]
fn a_save_changes_its_lines_and_leaves_the_others() {
    let mut slot = Slot::new(Card::In(&[]));
    let old = THEIRS.replace("true", "false") + "Deck: red\n# mine\n";
    slot.put(FILE, old.as_bytes());
    let mut settings = Settings::read(&mut slot).expect("the card is there");
    settings.change(Setting::Money, true);
    assert_eq!(settings.save(&mut slot), Ok(()));
    assert_eq!(slot.text(FILE), Some(old.replace("StartingMoney: 200", "StartingMoney: 210").as_str()));
}

/// The first of two lines counts, one that is wrong is as if it was not there, and without a header nothing is.
#[test]
fn what_is_wrong_in_a_file_is_what_momentum_begins_with() {
    let read = |text: &str| {
        let mut slot = Slot::new(Card::In(&[]));
        slot.put(FILE, text.as_bytes());
        Settings::read(&mut slot).expect("the card is there")
    };
    let first = Settings::FIRST;
    assert_eq!(read("StartingMoney: 90\n"), first);
    let start = "Filetype: anything\nVersion: 9\n";
    assert_eq!(read(&format!("{start}StartingMoney: 90\nStartingMoney: 80\n")), Settings { money: 90, ..first });
    assert_eq!(read(&format!("{start}StartingMoney: many\nRoundPrice: 20\n")), Settings { price: 20, ..first });
}
