// SPDX-License-Identifier: GPL-3.0-only

//! Types a code on a computer, after the person chose to on the screen with the name of the account.

use oxiflipper_design::{Content, Icon, Line, Message, Name, Picture, Progress, Signal, View};
use oxiflipper_kit::{Change, Note, Pitch, With};

use crate::device::{Device, Link, Profile};
use crate::typing::Typing;
use crate::words::Words;
use crate::{Screen, Totp, Wrong};

/// How long a cable has to get to a computer, as in Momentum. By Bluetooth the person may have to pair first, so there
/// it waits until they stop it.
const CABLE_WAIT: u32 = 50_000;
/// The computer has to have the last key before the keyboard goes away.
const REST: u32 = 100;
const LOOK_AGAIN: u32 = 100;

pub struct Hand {
    link: Link,
    step: Step,
    pub next: u32,
}

enum Step {
    /// For a computer, until this time.
    Waiting(Option<u32>),
    Typing(Typing),
    Resting,
}

impl<D: Device> Totp<D> {
    pub(crate) fn take_cable(&mut self, with: &With<'_>) -> Result<Change, Wrong> {
        self.take_hand(Link::Usb, Some(with.now.wrapping_add(CABLE_WAIT)), with)
    }

    pub(crate) fn take_bluetooth(&mut self, with: &With<'_>) -> Result<Change, Wrong> {
        self.take_hand(Link::Bluetooth(self.profile()), None, with)
    }

    /// The address of each profile has something of the file in it, so that it is the same here and in Momentum.
    fn profile(&self) -> Profile {
        let number = self.settings.profile;
        let own = self.settings.mark.map_or(0, |mark| u16::from_le_bytes([mark[0], mark[1]]));
        Profile { number, address: (own & 0xFF80).wrapping_add(number.into()) }
    }

    fn take_hand(&mut self, link: Link, until: Option<u32>, with: &With<'_>) -> Result<Change, Wrong> {
        self.device.connect(link)?;
        self.hand = Some(Hand { link, step: Step::Waiting(until), next: with.now });
        Ok(self.go(Screen::Typing))
    }

    /// A pairing by Bluetooth stays until the app closes, so that the next code goes at once.
    pub(crate) fn drop_hand(&mut self) {
        match self.hand.take() {
            Some(Hand { link: Link::Usb, .. }) => self.device.disconnect(),
            // It may stop with a key down.
            Some(Hand { step: Step::Typing(_), .. }) if self.device.press(None).is_err() => self.device.disconnect(),
            _ => {}
        }
    }

    pub(crate) fn move_hand(&mut self, with: &mut With<'_>) -> Result<Change, Wrong> {
        let moved = self.try_hand(with);
        if moved.is_err() {
            self.drop_hand();
        }
        moved
    }

    fn try_hand(&mut self, with: &mut With<'_>) -> Result<Change, Wrong> {
        let Some(hand) = &mut self.hand else { return Ok(Change::Stay) };
        match &mut hand.step {
            Step::Waiting(until) => {
                if !self.device.is_connected() {
                    hand.next = with.now.wrapping_add(LOOK_AGAIN);
                    let is_over = until.is_some_and(|until| until.wrapping_sub(with.now) as i32 <= 0);
                    return if is_over { Err(Wrong::NoComputer) } else { Ok(Change::Progress) };
                }
                // Time went by while it waited, so this is the code of now.
                self.refresh(with)?;
                let (Some(code), Some(hand)) = (self.shown.code, &mut self.hand) else { return Ok(Change::Stay) };
                let typing = Typing::new(code, self.settings.layout, self.shown.account.ends);
                hand.step = Step::Typing(typing);
                hand.next = with.now.wrapping_add(self.settings.delay.into());
                if self.settings.sound {
                    with.sound.play(&[74, 64, 53].map(|key| Note::new(Pitch::key(key), 50)));
                }
                Ok(Change::Says(Signal::Sending))
            }
            Step::Typing(typing) => {
                match typing.next() {
                    Some((stroke, wait)) => {
                        self.device.press(stroke)?;
                        hand.next = with.now.wrapping_add(wait);
                    }
                    None => (hand.step, hand.next) = (Step::Resting, with.now.wrapping_add(REST)),
                }
                Ok(Change::Progress)
            }
            Step::Resting => {
                self.drop_hand();
                Ok(self.go_home(with))
            }
        }
    }

    pub(crate) fn show_hand(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let Some(Hand { link, step, .. }) = &self.hand else { return };
        let icon = if *link == Link::Usb { Icon::Usb } else { Icon::Bluetooth };
        let called = Line::from_format(format_args!("{} TOTP-{:02X}", words.pair.1, self.settings.profile));
        let (heading, body) = match (step, link) {
            (Step::Waiting(_), Link::Usb) => words.plug_in,
            (Step::Waiting(_), Link::Bluetooth(_)) => (words.pair.0, called.as_str()),
            _ => (words.typing, ""),
        };
        let picture = if matches!(step, Step::Waiting(_)) { Picture::Icon(icon) } else { Picture::Emitting(icon) };
        let message = Message { picture, heading, body, progress: Some(Progress::Unknown) };
        show(&View { back: Some(words.stops), ..View::new(Name(self.name(words)), Content::Message(message)) });
    }
}
