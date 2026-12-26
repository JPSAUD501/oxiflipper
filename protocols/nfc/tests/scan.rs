// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Protocol::{self, *};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::apdu::{Command, Status, answer};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Ats, Introduced, Message, Next, Talk, Work};
use oxiflipper_nfc::{Card, Choosing, Dialog, Scan, Session, Technology, Trouble, a, b};

/// What is asked and what is found with a card that knows these protocols, and nothing near for the first few times.
fn scan(knows: &[Protocol], alone: usize) -> (Vec<Protocol>, Vec<Protocol>) {
    let mut scan = Scan::new();
    let mut asked = Vec::new();
    while let Some(protocol) = scan.next() {
        scan.tried(asked.len() >= alone && knows.contains(&protocol));
        asked.push(protocol);
    }
    (asked, scan.found().collect())
}

/// Momentum's order, read in `nfc_scanner.c`: each root once from the first that is there, and then what stands on it.
#[test]
fn a_card_is_asked_in_momentums_order() {
    let (asked, found) = scan(&[Iso14443_3a, Classic], 0);
    let children = [Iso14443_4a, Ultralight, Classic];
    assert_eq!(asked, [&[Iso14443_3a, Iso14443_3b, Iso15693_3, Felica, St25tb][..], &children].concat());
    assert_eq!(found, [Classic]);
}

#[test]
fn a_card_that_comes_late_is_found_too() {
    let (asked, found) = scan(&[Felica], 5 + 1);
    assert_eq!(asked.len(), 5 + 3 + 5, "a round without a card, three roots, and all from FeliCa on");
    assert_eq!(found, [Felica]);
}

#[test]
fn only_what_nothing_stands_on_is_told() {
    let phone = [Iso14443_3a, Iso14443_4a, Emv, Type4, Felica, Iso14443_3b];
    assert_eq!(scan(&phone, 2).1, [Iso14443_3b, Felica, Type4, Emv]);
    let (asked, found) = scan(&[Iso15693_3], 0);
    assert_eq!((asked.last(), found), (Some(&Slix), vec![Iso15693_3]));
}

/// Chooses the application with this name, and is happy when there is one.
struct Chooser {
    name: &'static [u8],
    is_there: Option<bool>,
}

impl Talk for Chooser {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        match self.is_there {
            None => {
                Command::select(self.name).write(command);
                Next::Send
            }
            Some(true) => Next::Over,
            Some(false) => Next::Fail(Trouble::OtherKind),
        }
    }

    fn told(&mut self, told: Result<&[u8], Trouble>) {
        self.is_there = Some(matches!(told.map(answer), Ok(Some((_, Status::DONE)))));
    }
}

/// A card with one application.
struct Only(&'static [u8]);

impl Application for Only {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        let is_mine = Command::read(command).is_some_and(|command| command.data == self.0);
        if is_mine { Status::DONE } else { Status::NOT_FOUND }.end(answer);
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

/// The names of the applications of a Type 4 Tag, and of a bank card for a reader without contact.
const NDEF: &[u8] = &[0xD2, 0x76, 0x00, 0x00, 0x85, 0x01, 0x01];
const BANK: &[u8] = b"2PAY.SYS.DDF01";

fn is_read<C: Choosing, D: Dialog<C::Identity>>(dialog: D, card: &mut (Technology, &mut dyn Card)) -> bool {
    let mut reader = Session::<C, D>::new(dialog);
    assert!(meet(&mut reader, &mut [(card.0, &mut *card.1)], |_| Harm::None, 100));
    reader.result() == Some(Ok(()))
}

/// Scans a card with a session of its own for each protocol that this crate can read, and for two families.
fn scan_card(technology: Technology, card: &mut dyn Card) -> Vec<Protocol> {
    let card = &mut (technology, card);
    let family = |name| Asking::new(Chooser { name, is_there: None });
    let mut scan = Scan::new();
    while let Some(protocol) = scan.next() {
        scan.tried(match protocol {
            Iso14443_3a => is_read::<a::Choosing, _>((), card),
            Iso14443_3b => is_read::<b::Choosing, _>((), card),
            Iso14443_4a => is_read::<a::Choosing, _>(Asking::new(()), card),
            Iso14443_4b => is_read::<b::Choosing, _>(Asking::new(()), card),
            Type4 => is_read::<a::Choosing, _>(family(NDEF), card),
            Emv => is_read::<a::Choosing, _>(family(BANK), card),
            _ => false,
        });
    }
    scan.found().collect()
}

/// A card that takes blocks hears nothing else until it loses the field, so a reader that was there before can hide it.
#[test]
fn a_card_that_takes_blocks_is_found_to_its_last_family() {
    let ats = Ats::new(&[5, 0x78, 0x80, 0x71, 0x00]).expect("a right one");
    let number = a::Identity { uid: a::Uid::Four([1, 2, 3, 4]), atqa: [0x00, 0x04], sak: 0x20 };
    for (name, protocol) in [(NDEF, Type4), (BANK, Emv), (b"another", Iso14443_4a)] {
        let mut card = a::Chip::new(number, Answering::new(ats.clone(), Only(name)));
        assert_eq!(scan_card(Technology::A, &mut card), [protocol]);
    }
    let number = b::Identity { uid: [1, 2, 3, 4], application: [0; 4], protocol: [0, 0x81, 0x71] };
    let mut card = b::Chip::new(number, Answering::new(Ats::default(), Only(NDEF)));
    assert_eq!(scan_card(Technology::B, &mut card), [Iso14443_4b]);
}
