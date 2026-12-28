// SPDX-License-Identifier: GPL-3.0-only

//! What a person has to lose here is all of their money, so this is about when it is kept.

use oxiflipper_design::{Key, Turn};
use oxiflipper_flipbip::{
    FlipBip,
    phrase::{Phrase, word},
    spell::{Choice, Spell},
    vault::{Lack, delete, load, save},
};
use oxiflipper_kit::{Card, Entry, Files, Language, Over, Space, Trouble};
use oxiflipper_stage::{Slot, Stage};

const KNOWN: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const OTHER: &str = "legal winner thank year wave sausage worth useful legal winner thank yellow";

fn phrase(text: &str) -> Phrase {
    Phrase::read(text).expect("a phrase")
}

fn saved(text: &str) -> Slot {
    let mut slot = Slot::new(Card::In(&[]));
    save(&mut slot, &phrase(text)).expect("a card with room");
    slot
}

fn on_card(slot: &Slot) -> Result<String, Lack> {
    load(&mut slot.clone()).map(|phrase| phrase.text().as_str().to_owned())
}

/// A card that stops changing after some changes.
struct Failing {
    slot: Slot,
    changes: usize,
    /// How many go wrong after that.
    wrong: usize,
}

impl Failing {
    fn change<T>(&mut self, change: impl FnOnce(&mut Slot) -> Result<T, Trouble>) -> Result<T, Trouble> {
        match (self.changes, self.wrong) {
            (0, 1..) => {
                self.wrong -= 1;
                Err(Trouble::Full)
            }
            (changes, _) => {
                self.changes = changes.saturating_sub(1);
                change(&mut self.slot)
            }
        }
    }
}

impl Files for Failing {
    fn list(&mut self, folder: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        self.slot.list(folder, each)
    }

    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        self.slot.read(name, from, into)
    }

    fn save(&mut self, name: &str, over: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
        self.change(|slot| slot.save(name, over, fill))
    }

    fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        self.slot.size(name)
    }

    fn write(&mut self, name: &str, at: u32, bytes: &[u8]) -> Result<usize, Trouble> {
        self.change(|slot| slot.write(name, at, bytes))
    }

    fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Trouble> {
        self.change(|slot| slot.add(name, bytes))
    }

    fn lengthen(&mut self, name: &str, size: u32) -> Result<u32, Trouble> {
        self.change(|slot| slot.lengthen(name, size))
    }

    fn replace(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.change(|slot| slot.replace(name, to))
    }

    fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        self.change(|slot| slot.rename(name, to))
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.change(|slot| slot.delete(name))
    }

    fn shorten(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        self.change(|slot| slot.shorten(name, size))
    }

    fn make_folder(&mut self, name: &str) -> Result<(), Trouble> {
        self.change(|slot| slot.make_folder(name))
    }

    fn space(&mut self) -> Result<Space, Trouble> {
        self.slot.space()
    }
}

/// Saves the other phrase on a card where one change after another goes wrong, until there is none left to go wrong.
fn save_until_it_works(before: &Slot, wrong: usize, check: impl Fn(usize, &Slot)) {
    for changes in 0.. {
        let mut card = Failing { slot: before.clone(), changes, wrong };
        if save(&mut card, &phrase(OTHER)) == Err(Trouble::Full) {
            check(changes, &card.slot);
        } else {
            assert_eq!(on_card(&card.slot).as_deref(), Ok(OTHER));
            assert!(card.slot.text("BTC00.qrcode").is_none());
            // Two files, their copies, and the codes of a wallet that was there.
            assert!(changes >= 4);
            return;
        }
    }
}

#[test]
fn a_wallet_that_is_being_replaced_is_never_lost() {
    let (mut only_the_first, mut only_the_copy) = (saved(KNOWN), saved(KNOWN));
    only_the_first.put(".flipbip.dat.bak", b"fb01\n");
    only_the_copy.put(".flipbip.dat", b"fb01\n");
    for mut before in [saved(KNOWN), only_the_first, only_the_copy] {
        before.put("BTC00.qrcode", b"an address of it");
        // The power goes away, and nothing can be put back.
        save_until_it_works(&before, usize::MAX, |changes, slot| {
            let there = on_card(slot).expect("one of them");
            assert!([KNOWN, OTHER].contains(&there.as_str()), "after {changes}: {there}");
            // What is sent to a code of a wallet that is gone would be lost.
            assert!(there == KNOWN || slot.text("BTC00.qrcode").is_none(), "after {changes}");
        });
        // One file is refused, so the wallet from before is still the one.
        save_until_it_works(&before, 1, |changes, slot| {
            assert_eq!(on_card(slot).as_deref(), Ok(KNOWN), "after {changes}");
        });
    }
    // Nobody can say whose the codes beside damaged files are, or beside none.
    let mut codes = Slot::new(Card::In(&[]));
    codes.put("BTC00.qrcode", b"an address of another");
    let has_no_code_of_another = |changes: usize, slot: &Slot| {
        assert!(on_card(slot).is_err() || slot.text("BTC00.qrcode").is_none(), "after {changes}");
    };
    save_until_it_works(&codes, usize::MAX, has_no_code_of_another);
    codes.put(".flipbip.dat", b"fb01\n");
    save_until_it_works(&codes, usize::MAX, has_no_code_of_another);
    // The same words again are the same wallet, so its codes are still good.
    let mut same = saved(KNOWN);
    same.put("BTC00.qrcode", b"an address of it");
    save(&mut same, &phrase(KNOWN)).expect("a card with room");
    assert!(same.text("BTC00.qrcode").is_some());
    // On a card with nothing, half of a wallet would be damage that nobody did.
    save_until_it_works(&Slot::new(Card::In(&[])), 1, |changes, slot| {
        assert_eq!(slot.names().count(), 0, "after {changes}");
    });
}

#[test]
fn deleting_that_stops_halfway_can_be_done_again() {
    let mut before = saved(KNOWN);
    ["BTC00.qrcode", "ZEC05.qrcode"].into_iter().for_each(|name| before.put(name, b"an address of it"));
    let has_code = |slot: &Slot| slot.names().any(|name| name.ends_with(".qrcode"));
    // The app only offers it while there is a wallet, so there may be no code without one.
    for changes in 0..4 {
        let mut card = Failing { slot: before.clone(), changes, wrong: usize::MAX };
        assert_eq!(delete(&mut card), Err(Trouble::Full));
        assert!(!has_code(&card.slot) || on_card(&card.slot).is_ok(), "after {changes}");
    }
    // A code that stays is told, and does not keep the words there.
    let mut card = Failing { slot: before, changes: 0, wrong: 1 };
    assert_eq!(delete(&mut card), Err(Trouble::Full));
    assert_eq!(on_card(&card.slot), Err(Lack::Nothing));
}

fn press(stage: &mut Stage<FlipBip>, keys: &[Key]) {
    keys.iter().for_each(|key| stage.press(*key));
}

/// Chooses a word by its letters.
fn spell(stage: &mut Stage<FlipBip>, text: &str) {
    let mut spell = Spell::start();
    loop {
        let is_way = |at: &usize| match spell.choice(*at) {
            Choice::Word(number) => word(number).as_str() == text,
            Choice::Letters(letters) => text.starts_with(letters.as_str()),
        };
        // A whole word comes before the longer ones that begin with it.
        let at = (0..spell.count()).find(is_way).expect("a way to every word");
        press(stage, &vec![Key::Down; at]);
        stage.press(Key::Ok);
        match spell.choice(at) {
            Choice::Word(_) => return,
            Choice::Letters(_) => spell = spell.go_on(at),
        }
    }
}

#[test]
fn every_word_is_found_by_its_letters_and_the_way_back_is_the_same() {
    let mut open = vec![Spell::start()];
    let mut found = Vec::new();
    while let Some(spell) = open.pop() {
        for at in 0..spell.count() {
            match spell.choice(at) {
                Choice::Word(number) => found.push(number),
                Choice::Letters(_) => {
                    let next = spell.go_on(at);
                    let (back, selected) = next.go_back().expect("where it came from");
                    assert_eq!((back.count(), selected, back.choice(at)), (spell.count(), at, spell.choice(at)));
                    open.push(next);
                }
            }
        }
    }
    found.sort_unstable();
    assert_eq!(found, (0..2048).collect::<Vec<_>>());
}

#[test]
fn words_that_are_entered_replace_the_wallet_only_when_the_person_says_so() {
    let mut slot = saved(KNOWN);
    slot.put("BTC00.qrcode", b"an address of it");
    slot.put("Mine.qrcode", b"no address of it");
    let mut stage = Stage::<FlipBip>::new(slot, Language::English, Turn::Landscape);
    // To "Enter words", and to 12 of them.
    press(&mut stage, &[Key::Up, Key::Up, Key::Up, Key::Ok, Key::Down, Key::Ok]);
    OTHER.split(' ').for_each(|text| spell(&mut stage, text));

    // It is on "Save". The first answer keeps the wallet from before, and Back does too.
    press(&mut stage, &[Key::Ok, Key::Ok]);
    assert_eq!(on_card(stage.slot()).as_deref(), Ok(KNOWN));
    press(&mut stage, &[Key::Ok, Key::Back]);
    assert_eq!(on_card(stage.slot()).as_deref(), Ok(KNOWN));
    // The words are still there, so nobody enters them again.
    press(&mut stage, &[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(on_card(stage.slot()).as_deref(), Ok(OTHER));
    assert!(stage.slot().text("BTC00.qrcode").is_none());
    assert!(stage.slot().text("Mine.qrcode").is_some());
}

#[test]
fn a_wrong_last_word_is_corrected_after_the_words_were_almost_lost() {
    let mut stage = Stage::<FlipBip>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok, Key::Down, Key::Ok]);
    (0..12).for_each(|_| spell(&mut stage, "abandon"));
    // They do not belong together. Then the way out, and "Keep", which goes to the last word.
    press(&mut stage, &[Key::Ok, Key::Back, Key::Ok, Key::Ok]);
    spell(&mut stage, "about");
    press(&mut stage, &[Key::Down, Key::Ok]);
    assert_eq!(on_card(stage.slot()).as_deref(), Ok(KNOWN));
}

#[test]
fn a_wallet_from_a_die_is_the_hash_of_its_rolls() {
    let mut stage = Stage::<FlipBip>::new(Slot::new(Card::In(&[])), Language::Portuguese, Turn::Portrait);
    // To a new wallet of 12 words. The die begins at one, and goes 1, 2, 3, 4, 5, 6, 1 and on, for 50 rolls.
    press(&mut stage, &[Key::Down, Key::Ok, Key::Down, Key::Ok, Key::Ok]);
    // One by mistake, that is taken back.
    press(&mut stage, &[Key::Ok, Key::Left]);
    (0..49).for_each(|_| press(&mut stage, &[Key::Ok, Key::Up]));
    stage.press(Key::Ok);
    // Nothing is on the card until the person saves it.
    assert_eq!(on_card(stage.slot()), Err(Lack::Nothing));
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
    // From Python: the first 16 bytes of the SHA-256 of "123456123..." as words.
    let expected = "unveil nice picture region tragic fault cream strike tourist control recipe tourist";
    assert_eq!(on_card(stage.slot()).as_deref(), Ok(expected));
}

#[test]
fn a_new_wallet_is_what_the_chip_gave_by_chance() {
    let mut stage = Stage::<FlipBip>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    // The longest one is the first, and nothing is on the card until the person saves it.
    press(&mut stage, &[Key::Ok, Key::Ok]);
    assert_eq!(on_card(stage.slot()), Err(Lack::Nothing));
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
    let chance: Vec<u8> = (1..=32_u32).map(|at| (97 * at % 251) as u8).collect();
    let expected = Phrase::of_entropy(&chance).expect("32 bytes").text().as_str().to_owned();
    assert_eq!(on_card(stage.slot()), Ok(expected));
}

#[test]
fn a_wallet_that_is_not_saved_leaves_nothing_and_does_not_go_by_mistake() {
    let mut stage = Stage::<FlipBip>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    press(&mut stage, &[Key::Down, Key::Down, Key::Ok, Key::Down, Key::Ok]);
    KNOWN.split(' ').for_each(|text| spell(&mut stage, text));
    // "Do not save", then its addresses, all that can be done with them, and the way out.
    press(&mut stage, &[Key::Down, Key::Ok, Key::Ok]);
    stage.wait(5_000);
    (0..8).for_each(|_| press(&mut stage, &[Key::Ok, Key::Back, Key::Down]));
    press(&mut stage, &[Key::Back, Key::Back, Key::Ok]);
    assert!(!stage.has_left());
    press(&mut stage, &[Key::Back, Key::Down, Key::Ok]);
    assert_eq!(stage.slot().names().count(), 0);
    stage.press(Key::Back);
    assert!(stage.has_left());
}

#[test]
fn another_card_keeps_its_wallet_and_gets_no_code() {
    let open = |keys: &[Key]| {
        let mut stage = Stage::<FlipBip>::new(saved(KNOWN), Language::English, Turn::Landscape);
        press(&mut stage, keys);
        stage.wait(5_000);
        stage.change_slot(|slot| *slot = saved(OTHER));
        stage
    };
    // "Save codes" under the addresses, and "Delete" with its question answered.
    let mut stage = open(&[Key::Ok]);
    press(&mut stage, &[Key::Up, Key::Up, Key::Ok]);
    assert_eq!(stage.slot().names().count(), 4);
    let mut stage = open(&[Key::Up, Key::Up, Key::Ok, Key::Down]);
    stage.press(Key::Ok);
    assert_eq!(on_card(stage.slot()).as_deref(), Ok(OTHER));
    // The one in use is not lost either: the way out asks.
    press(&mut stage, &[Key::Back, Key::Back]);
    assert!(!stage.has_left());
}
