// SPDX-License-Identifier: GPL-3.0-only

//! The part that takes the password off a card. It is another part than the one that copies, because a person holds the
//! locked card to the back before it begins, and picks the card that goes on it when it is over.

use oxiflipper_design::{Key, Touch};
use oxiflipper_protocol::oxi::{JobFound, Request, TagCopyResultEnd};
use oxiflipper_tags::Broken;
use oxiflipper_ui::{Around, At, Change, Ending, Shown, Sight, Step, To, Told, Wrong};

use crate::{
    Done, First, Found, Options, Rfid, Unlocked, Work,
    password::password_of,
    pick_card,
    rest::Does,
    screen::{Place, Purpose, Screen},
};

mod asked;
mod view;

pub(crate) struct Unlocking;

impl Does for Unlocking {
    fn open(&self, area: &mut Rfid, to: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
        let To::Screen(At { entry: "unlock.ready", .. }) = to else { return None };
        area.enter(Place::UnlockReady);
        Some(())
    }

    fn asked(&self, area: &mut Rfid, request: &Request<'_>) -> Result<(), Wrong> {
        area.ask_unlocking(request)
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        area.touch_unlocking(touch, is_ok, around)
    }

    fn is_typing(&self, area: &Rfid) -> bool {
        matches!(area.screen, Screen::Password { .. })
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        Some(match &area.screen {
            Screen::UnlockReady { is_looking: true, .. } => Work::Look,
            Screen::Unlocking { there, last, .. } => {
                let first = First::of([area.old, *last].into_iter().flatten());
                Work::Unlock { there: *there, first, and_known: true }
            }
            Screen::Running { work, done: false } => work.clone(),
            _ => return None,
        })
    }

    fn heard(&self, area: &mut Rfid, _: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        if area.is_measured() {
            if let Told::Found(found) = &told {
                area.unlocked_fact(found);
            }
            return area.goes_on(told);
        }
        match (told, &mut area.screen) {
            (Told::Over(Ending::Failed(code)), Screen::UnlockReady { .. }) => area.fail(Broken::Elsewhere(code)),
            (Told::Over(Ending::Failed(code)), _) => area.did_not(code),
            // What OK acts on is not the same any more, so no key from before counts.
            (Told::Found(Found::There(card)), Screen::UnlockReady { heard, .. }) if *heard != card => {
                *heard = card;
                Change::Corrected.into()
            }
            (Told::Progress { done: now, total: all }, Screen::Unlocking { done, total, .. }) => {
                (*done, *total) = (now, all);
                Change::Progress.into()
            }
            (Told::Found(Found::Unlocked(unlocked)), _) => {
                area.screen = Screen::Unlocked(unlocked);
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn gives<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        area.gives_unlocking()
    }
}

impl Rfid {
    fn unlocked_fact(&mut self, found: &Found) {
        let mut written = self.written();
        match *found {
            Found::Passed(skipped) => written.skipped = skipped,
            Found::Unlocked(Unlocked::Opened { password, is_empty }) => {
                written.end = TagCopyResultEnd::Copied;
                written.kept_number = !is_empty;
                written.password = Some(password);
                self.opened = Some(password.to_be_bytes());
            }
            Found::Unlocked(Unlocked::Already) => {
                (written.end, written.kept_number) = (TagCopyResultEnd::Same, true);
            }
            Found::Unlocked(Unlocked::NoneThere) => written.end = TagCopyResultEnd::NoCardThere,
            Found::Unlocked(Unlocked::Another) => written.end = TagCopyResultEnd::OtherCard,
            Found::Unlocked(Unlocked::NoneOpened) => written.end = TagCopyResultEnd::NoChange,
            _ => return,
        }
        self.done = Done::Written(written);
    }

    fn typed_to_unlock(&mut self, _: Purpose, password: u32, _: &mut Options) -> Step {
        self.old = Some(password);
        self.way.cut(|place| place == Place::UnlockReady);
        self.turn(Place::UnlockReady)
    }

    fn touch_unlocking(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let last = password_of(around.options.password.as_str());
        self.is_touched(touch, around);
        if let Some(step) = self.touch_password(touch, is_ok, around, Self::typed_to_unlock) {
            return step;
        }
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        match &self.screen {
            Screen::UnlockReady { heard, .. } if is_ok => {
                let there = *heard;
                self.way.cut(|place| place == Place::UnlockReady);
                self.screen = Screen::Unlocking { there, last, done: 0, total: 0 };
                Change::Opened.into()
            }
            Screen::UnlockReady { .. } if touch == Touch::Press(Key::Down) => self.ask_password(Purpose::Unlock),
            Screen::Unlocked(unlocked) if is_ok => match unlocked {
                Unlocked::Opened { .. } | Unlocked::Already => pick_card(),
                Unlocked::NoneOpened => self.ask_password(Purpose::Unlock),
                Unlocked::NoneThere | Unlocked::Another => self.turn(Place::UnlockReady),
            },
            _ => Change::Stay.into(),
        }
    }
}
