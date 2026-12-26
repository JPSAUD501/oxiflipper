// SPDX-License-Identifier: GPL-3.0-only

//! Cards of 125 kHz and contact keys: one that is copied, and many that are tried one after the other.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    ContactKey, Ending, KeyRole, News, Part, Right, Rights, With,
    rfid::{Card, Protocol},
};
use oxiflipper_stage::Act;
use plain::{Does, stage};

/// It reads both. OK writes the last card to a blank and Left the last key. Right is one key after another.
struct Copier {
    card: Option<Card>,
    key: Option<ContactKey>,
    next: Option<(u32, u16)>,
    ended: Vec<(Part, Ending)>,
}

impl Does for Copier {
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);

    fn open(with: &mut With<'_>) -> Self {
        assert_eq!(with.hardware.rfid().read(), Ok(()));
        assert_eq!(with.hardware.contact_keys().read(), Ok(()));
        Self { card: None, key: None, next: None, ended: Vec::new() }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let begun = match (key, &self.card, self.key) {
            (Key::Ok, Some(card), _) => with.hardware.rfid().write(card),
            (Key::Left, _, Some(key)) => with.hardware.contact_keys().write(KeyRole::Key(key)),
            (Key::Right, ..) => {
                self.next = Some((with.now, 0));
                with.hardware.keep_sending(Part::ContactKey)
            }
            _ => return,
        };
        assert_eq!(begun, Ok(()));
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) {
        match news {
            News::Tag(card) => self.card = Some(*card),
            News::ContactKey(key) => self.key = Some(key),
            News::Ended(part, ending) => {
                self.next = None;
                self.ended.push((part, ending));
            }
            _ => {}
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.next.map(|(at, _)| at)
    }

    fn wake(&mut self, with: &mut With<'_>) {
        if let Some((_, key)) = self.next {
            assert_eq!(with.hardware.contact_keys().be(KeyRole::Key(ContactKey::Cyfral(key))), Ok(()));
            self.next = Some((with.now.wrapping_add(200), key + 1));
        }
    }
}

#[test]
fn a_card_and_a_key_are_copied() {
    let mut stage = stage::<Copier>();
    let card = Card::new(Protocol::Em4100, &[1, 2, 3, 4, 5]).expect("it has five bytes");
    let key = ContactKey::Dallas([1, 2, 3, 4, 5, 6, 7, 0x90]);
    assert!(stage.news(News::Tag(&card)) && stage.news(News::ContactKey(key)));
    for (press, part, act) in
        [(Key::Ok, Part::Rfid, Act::WritesTag(card)), (Key::Left, Part::ContactKey, Act::WritesKey(key))]
    {
        stage.press(press);
        assert_eq!(stage.done().last().map(|done| &done.act), Some(&act));
        assert!(stage.news(News::Ended(part, Ending::Whole)), "the blank took it");
        assert_eq!(stage.app().0.ended.last(), Some(&(part, Ending::Whole)));
        // A key right after the end of something is for what was there before.
        stage.wait(1000);
    }
}

#[test]
fn keys_are_tried_one_after_the_other_until_back() {
    let mut stage = stage::<Copier>();
    stage.press(Key::Right);
    stage.wait(1000);
    stage.press(Key::Back);
    let tried = || stage.done().iter().filter(|done| matches!(done.act, Act::IsKey(_))).count();
    assert!((8..12).contains(&tried()), "it tried {}", tried());
    assert_eq!(stage.app().0.ended, [(Part::ContactKey, Ending::Stopped)]);
}
