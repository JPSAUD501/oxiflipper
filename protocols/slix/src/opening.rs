// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_iso15693::{ANSWER, Choosing, Named, WRITTEN, answered};
use oxiflipper_nfc::{Checksum, Choice, Cycles, Frame, Heard, Listen, Receive, Technology, Trouble};

use crate::Password;
use crate::command::{RANDOM, SET_PASSWORD, ask_all, hide};

/// The passwords of the figures of a Toniebox, as Momentum has them: the one that they all share, and the one that every
/// tag has at first.
pub const TONIEBOX: [[u8; 4]; 2] = [[0x7F, 0xFD, 0x6E, 0x5B], [0x0F; 4]];

/// A tag, and how it was opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Identity {
    pub tag: oxiflipper_iso15693::Identity,
    /// The privacy password, when the tag was hidden and this one opened it.
    pub password: Option<[u8; 4]>,
}

/// A tag that can have been opened with a password.
pub trait Opened: Named {
    fn password(&self) -> Option<[u8; 4]> {
        None
    }
}

impl Named for Identity {
    fn uid(&self) -> [u8; 8] {
        self.tag.uid
    }
}

impl Opened for Identity {
    fn password(&self) -> Option<[u8; 4]> {
        self.password
    }
}

impl Opened for oxiflipper_iso15693::Identity {}

/// How a reader finds a tag that may be hidden.
///
/// It looks for tags as usual. When none answers, it asks for a random number, which a hidden tag gives too, and says the
/// first password. The tag then answers a search, or hears nothing until it lost the field, and the next password has its
/// turn. When none is right, the reading ends with [`Trouble::Silent`]: somebody is there. Without any password it only
/// finds that out.
#[derive(Default, Debug)]
pub struct Opening<'a> {
    passwords: &'a [[u8; 4]],
    choosing: Choosing,
    stage: Stage,
    /// The password whose turn it is.
    at: usize,
    opened: Option<[u8; 4]>,
}

#[derive(Clone, Copy, Default, Debug)]
enum Stage {
    #[default]
    Search,
    Random,
    Password([u8; 2]),
}

impl<'a> Opening<'a> {
    pub fn with(passwords: &'a [[u8; 4]]) -> Self {
        Self { passwords, ..Self::default() }
    }

    fn next_password(&mut self) -> Choice<Identity> {
        self.at += 1;
        self.stage = Stage::Search;
        self.choosing = Choosing::default();
        if self.at < self.passwords.len() { Choice::TurnOff } else { Choice::Failed(Trouble::Silent) }
    }
}

impl oxiflipper_nfc::Choosing for Opening<'_> {
    const TECHNOLOGY: Technology = Technology::V;
    const CHECKSUM: Checksum = Checksum::B;
    const WARM_UP: Cycles = Choosing::WARM_UP;
    const AFTER_ANSWER: Cycles = Choosing::AFTER_ANSWER;
    const AFTER_SILENCE: Cycles = Choosing::AFTER_SILENCE;

    type Identity = Identity;

    fn ask(&mut self, question: &mut Frame) -> Listen {
        let within = match self.stage {
            Stage::Search => return self.choosing.ask(question),
            Stage::Random => {
                ask_all(question, RANDOM);
                ANSWER
            }
            Stage::Password(random) => {
                ask_all(question, SET_PASSWORD);
                question.push(Password::Privacy.id());
                question.extend(&hide(self.passwords.get(self.at).copied().unwrap_or_default(), random));
                WRITTEN
            }
        };
        question.push_checksum(Checksum::B);
        Listen { within, receive: Receive::Checked }
    }

    fn told(&mut self, heard: Heard<'_>) -> Choice<Identity> {
        if let Stage::Search = self.stage {
            return match self.choosing.told(heard) {
                Choice::GoOn => Choice::GoOn,
                Choice::TurnOff => Choice::TurnOff,
                Choice::Chosen(tag) => Choice::Chosen(Identity { tag, password: self.opened }),
                Choice::Failed(Trouble::Gone) if self.opened.is_none() => {
                    self.stage = Stage::Random;
                    Choice::GoOn
                }
                Choice::Failed(trouble) => Choice::Failed(trouble),
            };
        }
        let answer = match heard {
            Heard::Frame(frame) => frame.checked(Checksum::B).and_then(answered),
            _ => None,
        };
        match (self.stage, answer) {
            (Stage::Random, Some(Ok(&[low, high]))) if self.at < self.passwords.len() => {
                self.stage = Stage::Password([low, high]);
                Choice::GoOn
            }
            (Stage::Random, Some(_)) => Choice::Failed(Trouble::Silent),
            (Stage::Random, None) if matches!(heard, Heard::Silence) => Choice::Failed(Trouble::Gone),
            (Stage::Random, None) => Choice::Failed(Trouble::Damaged),
            (_, Some(Ok(_))) => {
                self.opened = self.passwords.get(self.at).copied();
                self.stage = Stage::Search;
                self.choosing = Choosing::default();
                Choice::GoOn
            }
            _ => self.next_password(),
        }
    }

    fn again(before: &Identity, was_off: bool) -> Self {
        Self { choosing: Choosing::again(&before.tag, was_off), opened: before.password, ..Self::default() }
    }

    fn start_over(&self, before: Option<&Identity>, was_off: bool) -> Self {
        // It stays open once it is, also when whoever opened it did not hear that.
        let new = before.map_or_else(Self::default, |before| Self::again(before, was_off));
        Self { passwords: self.passwords, opened: self.opened, ..new }
    }

    fn is_same(before: &Identity, now: &Identity, _: bool) -> bool {
        before.tag.uid == now.tag.uid
    }
}
