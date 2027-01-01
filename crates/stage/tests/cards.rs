// SPDX-License-Identifier: GPL-3.0-only

//! Contact keys that are tried one after the other.

use crate::plain;

use std::iter::once;

use oxiflipper_design::Key;
use oxiflipper_kit::{Ending, News, Part, Right, Rights, With, rfid::Waves};
use oxiflipper_stage::Act;
use plain::{Does, stage};

/// Right is one key after another.
struct Trier {
    next: Option<(u32, u16)>,
    ended: Vec<(Part, Ending)>,
}

impl Does for Trier {
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);

    fn open(_with: &mut With<'_>) -> Self {
        Self { next: None, ended: Vec::new() }
    }

    fn key(&mut self, _: Key, with: &mut With<'_>) {
        self.next = Some((with.now, 1));
        assert_eq!(with.hardware.keep_sending(Part::ContactKey), Ok(()));
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) {
        if let News::Ended(part, ending) = news {
            self.next = None;
            self.ended.push((part, ending));
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.next.map(|(at, _)| at)
    }

    fn wake(&mut self, with: &mut With<'_>) {
        if let Some((_, key)) = self.next {
            assert_eq!(with.hardware.contact_keys().say(&mut once(Waves::once(key, key))), Ok(()));
            self.next = Some((with.now.wrapping_add(200), key + 1));
        }
    }
}

#[test]
fn keys_are_tried_one_after_the_other_until_back() {
    let mut stage = stage::<Trier>();
    stage.press(Key::Right);
    stage.wait(1000);
    stage.press(Key::Back);
    let tried = || stage.done().iter().filter(|done| matches!(done.act, Act::SaysAsKey(_))).count();
    assert!((8..12).contains(&tried()), "it tried {}", tried());
    assert_eq!(stage.app().0.ended, [(Part::ContactKey, Ending::Stopped)]);
}
