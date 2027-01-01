// SPDX-License-Identifier: GPL-3.0-only

//! The part that writes to a card: a copy goes to a blank. The card that is copied stays in the area while the code
//! changes, and so do the screens under this one.

use oxiflipper_design::{Key, Text, Touch, step};
use oxiflipper_protocol::oxi::{JobFound, Request, TagCopyResultEnd};
use oxiflipper_rfid::Card as Badge;
use oxiflipper_tags::{Broken, Copied, Copying as Goes, Tag as _, There};
use oxiflipper_ui::{Around, Change, Ending, Shown, Sight, Step, To, Told, Wrong};

use crate::{
    Done, Draft, Found, InHand, Options, Rfid, Work,
    password::password_of,
    rest::Does,
    screen::{Hand, Place, Purpose, Screen},
};

mod asked;
mod view;

pub(crate) struct Copying;

impl Does for Copying {
    /// It begins with a card, and no entry has one.
    fn open(&self, _: &mut Rfid, _: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
        None
    }

    fn asked(&self, area: &mut Rfid, request: &Request<'_>) -> Result<(), Wrong> {
        area.ask_copying(request)
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        area.touch_copying(touch, is_ok, around)
    }

    fn is_typing(&self, area: &Rfid) -> bool {
        matches!(area.screen, Screen::Password { .. })
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        area.work_copying()
    }

    fn heard(&self, area: &mut Rfid, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        area.heard_copying(work, told)
    }

    fn gives<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        area.gives_copying()
    }
}

impl Rfid {
    /// To the question before a copy. From there Back leads to the menu of the card, and never to a list of passwords.
    fn ask_to_copy(&mut self) -> Step {
        self.way.cut(|place| matches!(place, Place::Locks | Place::CopyReady));
        self.screen = self.copy_screen(There::Silent);
        Change::Opened.into()
    }

    /// The rows of [`Screen::Locks`]: the password that is offered, the last one, and the keyboard.
    fn locks(offered: Option<u32>, last: Option<u32>) -> [Option<(u32, bool)>; 2] {
        [offered.map(|password| (password, true)), last.map(|password| (password, false))]
    }

    fn lock_with(&mut self, password: u32, options: &mut Options) -> Step {
        options.password = Text::from_format(format_args!("{password:08X}"));
        self.new = Some(password);
        self.ask_to_copy()
    }

    fn typed_to_copy(&mut self, purpose: Purpose, password: u32, options: &mut Options) -> Step {
        if purpose == Purpose::Lock {
            return self.lock_with(password, options);
        }
        self.old = Some(password);
        self.ask_to_copy()
    }

    /// The end of a copy.
    fn copied(&mut self, copied: Copied) -> Step {
        let password = match copied {
            Copied::Done { password, .. } => password,
            Copied::WriteDown { password, .. } => Some(password),
            _ => None,
        };
        if let (Some(_), Hand::Card(hand)) = (password, &mut self.hand) {
            hand.password = password;
            // What a program told us itself, it still has.
            if hand.path.is_none() && self.asked.is_none() {
                self.waiting.put(Draft { card: hand.card, password }, false);
            }
        }
        let Screen::Copying { there, .. } = self.screen else { return Change::Stay.into() };
        self.screen = Screen::Copying { copying: Goes::Over(copied), there };
        Change::Opened.into()
    }

    /// Something else is on the back now. What OK acts on is not the same any more, so no key from before counts.
    fn see(&mut self, card: Option<Badge>) -> Step {
        let wanted = self.hand.card().and_then(|hand| hand.card.as_written());
        let Screen::CopyReady { ready, heard, .. } = &mut self.screen else { return Change::Stay.into() };
        if *heard == card && ready.there != There::Another {
            return Change::Stay.into();
        }
        *heard = card;
        ready.there = match card {
            // It says so until there is one that can be named.
            None if ready.there == There::Another => return Change::Stay.into(),
            None => There::Silent,
            card if card == wanted => There::Same,
            Some(card) => There::One(Text::of(card.protocol().name())),
        };
        Change::Corrected.into()
    }

    /// What a copy of a program came to.
    fn measured_copying(&mut self, told: Told<Found>) -> Step {
        if let Told::Found(found) = &told {
            self.copied_fact(found);
        }
        self.goes_on(told)
    }

    fn copied_fact(&mut self, found: &Found) {
        let mut written = self.written();
        match *found {
            Found::Had(card) => written.had = card,
            Found::Another => written.end = TagCopyResultEnd::OtherCard,
            Found::Copied(Copied::Done { chip, password }) => {
                (written.end, written.blank, written.password) = (TagCopyResultEnd::Copied, Some(chip), password);
            }
            Found::Copied(Copied::WriteDown { chip, password }) => {
                (written.end, written.blank, written.password) = (TagCopyResultEnd::Copied, Some(chip), Some(password));
            }
            Found::Copied(Copied::Same) => written.end = TagCopyResultEnd::Same,
            Found::Copied(Copied::NoChange | Copied::Locked) => written.end = TagCopyResultEnd::NoChange,
            Found::Copied(Copied::NoneThere) => written.end = TagCopyResultEnd::NoCardThere,
            Found::Copied(Copied::Never) => written.end = TagCopyResultEnd::OtherKind,
            _ => return,
        }
        self.done = Done::Written(written);
    }

    fn touch_copying(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let last = password_of(around.options.password.as_str());
        self.is_touched(touch, around);
        if let Some(step) = self.touch_password(touch, is_ok, around, Self::typed_to_copy) {
            return step;
        }
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        if is_ok {
            return match &self.screen {
                Screen::Locks { selected, offered } => {
                    let row = Self::locks(*offered, last).into_iter().flatten().nth(*selected);
                    match row {
                        Some((password, _)) => self.lock_with(password, around.options),
                        None => self.ask_password(Purpose::Lock),
                    }
                }
                Screen::CopyReady { ready, heard, .. } if ready.may(InHand::SORT) => {
                    let there = *heard;
                    self.screen = Screen::Copying { copying: Goes::Going, there };
                    Change::Opened.into()
                }
                Screen::Copying { copying: Goes::Over(copied), .. } => {
                    if matches!(copied, Copied::Done { .. } | Copied::WriteDown { .. }) {
                        self.old = None;
                    }
                    self.ask_to_copy()
                }
                _ => Change::Stay.into(),
            };
        }
        // Down has another way to do it.
        if touch == Touch::Press(Key::Down)
            && let Screen::Copying { copying: Goes::Over(Copied::NoChange | Copied::Locked), .. } = &self.screen
        {
            return self.ask_password(Purpose::Copy);
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        match &mut self.screen {
            Screen::Locks { selected, offered } => {
                let count = Self::locks(*offered, last).iter().flatten().count() + 1;
                *selected = step(*selected, count, touch);
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn work_copying(&self) -> Option<Work> {
        let hand = self.hand.card();
        Some(match &self.screen {
            Screen::Opening { .. } => {
                let Hand::File(path) = &self.hand else { return None };
                Work::Open { path: path.clone() }
            }
            Screen::Locks { offered: None, .. } => Work::Suggest,
            Screen::CopyReady { is_looking: true, .. } => Work::Look,
            Screen::Copying { copying: Goes::Going, there } => {
                let InHand { card, path, .. } = hand?;
                let (old, new, path) = (self.old, self.new, path.clone());
                Work::Copy { card: *card, there: *there, old, new, path, from: None }
            }
            Screen::Running { work, done: false } => work.clone(),
            _ => return None,
        })
    }

    fn heard_copying(&mut self, work: &Work, told: Told<Found>) -> Step {
        if self.is_measured() {
            return self.measured_copying(told);
        }
        match (work, told) {
            (Work::Open { path }, Told::Found(Found::Card { card, password })) => {
                self.hand = Hand::Card(InHand::saved(card, password, path.clone()));
                (self.old, self.new) = (None, None);
                self.screen = self.copy_screen(There::Silent);
                Change::Opened.into()
            }
            (Work::Open { .. } | Work::Copy { .. }, Told::Over(Ending::Failed(code))) => self.did_not(code),
            (Work::Look, Told::Over(Ending::Failed(code))) => self.fail(Broken::Elsewhere(code)),
            (Work::Look, Told::Found(Found::There(card))) => self.see(card),
            (Work::Suggest, Told::Found(Found::Password(password))) => {
                if let Screen::Locks { offered, .. } = &mut self.screen {
                    *offered = Some(password);
                }
                Change::Corrected.into()
            }
            (Work::Copy { .. }, Told::Found(Found::Copied(copied))) => self.copied(copied),
            (Work::Copy { .. }, Told::Found(Found::Another)) => {
                self.screen = self.copy_screen(There::Another);
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }
}
