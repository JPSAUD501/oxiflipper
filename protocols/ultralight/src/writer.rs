// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_nfc::{Ask, Dialog, Frame, Seen, Told, Trouble, a};

use crate::card::MOST_PAGES;
use crate::link::{Find, Link, Said};
use crate::{Card, Login, Model, Page, Secret, command};

/// Writes the pages of a card in memory to a tag of the same model.
///
/// It looks at each page first, writes only what differs, and looks again. Pages that can change a tag for good are left
/// alone: its number, locks, one-time bytes, settings, password and key. One that stays as it was is no reason to stop, and is
/// in [`stayed`](Self::stayed).
///
/// Only a tag that says no is told the password, so one that is open never counts it. When the tag leaves, the same
/// writing goes on in a new session, and takes no other tag.
#[derive(Debug)]
pub struct Writing<'a> {
    card: &'a Card,
    link: Link,
    stage: Stage,
    secret: Option<Secret>,
    uid: Option<a::Uid>,
    found: Option<Model>,
    written: u16,
    stayed: Seen<{ MOST_PAGES.div_ceil(32) as usize }>,
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Find(Find),
    /// At the four pages from this one on.
    Look(u16),
    /// Each bit is one of them that is still to be written, or that was.
    Write {
        at: u16,
        left: u8,
        all: u8,
    },
    LookAgain {
        at: u16,
        all: u8,
    },
    Over,
}

impl<'a> Writing<'a> {
    /// The password can be the one of the card in memory, or another one.
    pub fn new(card: &'a Card, secret: Option<Secret>) -> Self {
        Self {
            card,
            link: Link::new(),
            stage: Stage::Find(Find::Version),
            secret,
            uid: None,
            found: None,
            written: 0,
            stayed: Seen::new(card.model().pages()),
            trouble: None,
        }
    }

    /// The model of the tag. When it is not the one of the card, the session ends with [`Trouble::OtherKind`].
    pub fn found(&self) -> Option<Model> {
        self.found
    }

    pub fn login(&self) -> Login {
        self.link.login()
    }

    /// How many pages were written, and read back as they should be.
    pub fn written(&self) -> u16 {
        self.written
    }

    /// The page that it is at, to show how far it is. The tag took those before it, or let them stay as they were.
    pub fn at(&self) -> u16 {
        match self.stage {
            Stage::Find(_) => 0,
            Stage::Look(at) => at,
            Stage::Write { at, left, .. } => at + left.trailing_zeros() as u16,
            Stage::LookAgain { at, all } => at + (u8::BITS - all.leading_zeros()) as u16,
            Stage::Over => self.card.model().pages(),
        }
    }

    /// The pages that are not as in the card. The tag did not let them be written, or it shows something else there: an NTAG can
    /// lay its number and its counter over them.
    pub fn stayed(&self) -> impl Iterator<Item = u16> {
        (0..self.stayed.total()).filter(|at| self.stayed.has(*at))
    }

    /// The first page from here on that is to be written.
    fn next(&self, from: u16) -> Stage {
        let pages = self.card.model().user_pages().into_iter().flatten();
        pages.into_iter().find(|at| *at >= from && self.card.seen.has(*at)).map_or(Stage::Over, Stage::Look)
    }

    /// The pages that one READ gives and that are to be written.
    fn four(&self, at: u16) -> Range<u16> {
        let ranges = self.card.model().user_pages();
        let end = ranges.iter().find(|pages| pages.contains(&at)).map_or(at, |pages| pages.end);
        let run = self.card.model().place(at).map_or(at, |(_, end)| end);
        at..end.min(run).min(at + 4)
    }

    /// Which of them are not as they should be.
    fn differing(&self, at: u16, bytes: &[u8]) -> u8 {
        let pages: &[Page] = bytes.as_chunks().0;
        let differs = |(at, page): (u16, &Page)| self.card.page(at).is_some_and(|wanted| wanted != *page);
        self.four(at).zip(pages).enumerate().fold(0, |bits, (bit, pair)| bits | u8::from(differs(pair)) << bit)
    }

    /// Lets the tag hear the password before it is asked again, if that can help.
    fn opens(&mut self) -> bool {
        let Some(secret) = self.secret.take() else { return false };
        // Only the settings of the tag itself say if it counts, and the reader of a card for a copy did not see them.
        self.link.log_in(secret, false);
        true
    }

    fn stay(&mut self, at: u16, bits: u8) {
        (at..at + 4).filter(|page| bits >> (page - at) & 1 != 0).for_each(|page| self.stayed.mark(page));
    }

    fn looked(&mut self, at: u16, said: Said<'_>) -> Stage {
        match said {
            Said::Bytes(bytes) if bytes.len() == 16 => match self.differing(at, bytes) {
                0 => self.next(self.four(at).end),
                all => Stage::Write { at, left: all, all },
            },
            _ if self.opens() => Stage::Look(at),
            // All pages from here on are behind the password.
            _ => {
                let end =
                    self.card.model().user_pages().iter().find(|pages| pages.contains(&at)).map_or(at, |it| it.end);
                (at..end).filter(|page| self.card.seen.has(*page)).for_each(|page| self.stayed.mark(page));
                self.next(end)
            }
        }
    }
}

impl Dialog<a::Identity> for Writing<'_> {
    fn chosen(&mut self, tag: &a::Identity) {
        self.link.woke();
        if *self.uid.get_or_insert(tag.uid) != tag.uid {
            self.trouble = Some(Trouble::OtherCard);
        }
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if let Some(trouble) = self.trouble.take() {
            return Ask::Fail(trouble);
        }
        let page = match self.stage {
            Stage::Find(_) => None,
            Stage::Look(at) | Stage::LookAgain { at, .. } => Some(at),
            Stage::Write { at, left, .. } => Some(at + left.trailing_zeros() as u16),
            Stage::Over => return Ask::Over,
        };
        let place = page.and_then(|at| self.card.model().place(at)).map(|(place, _)| place);
        if let Some(ask) = self.link.prepare(place.map(|place| place.sector), question) {
            return ask;
        }
        let there = place.map_or(0, |place| place.page);
        match self.stage {
            Stage::Find(find) => find.ask(question),
            Stage::Write { .. } => {
                question.extend(&[command::WRITE, there]);
                question.extend(&page.and_then(|at| self.card.page(at)).unwrap_or_default());
            }
            _ => question.extend(&[command::READ, there]),
        }
        Link::ask()
    }

    fn told(&mut self, told: Told<'_>) {
        let said = match self.link.told(told, matches!(self.stage, Stage::Find(_))) {
            Said::NotYet => return,
            // To a question about the model, silence is an answer.
            Said::Lost(trouble) if !matches!(self.stage, Stage::Find(_)) || trouble != Trouble::Silent => {
                self.trouble = Some(trouble);
                return;
            }
            said => said,
        };
        self.stage = match self.stage {
            Stage::Find(find) => match find.told(&said, &mut self.link) {
                Err(next) => Stage::Find(next),
                Ok((model, _)) => {
                    self.found = Some(model);
                    if model != self.card.model() {
                        self.trouble = Some(Trouble::OtherKind);
                    }
                    self.next(0)
                }
            },
            Stage::Look(at) => self.looked(at, said),
            Stage::Write { at, left, all } => match said {
                Said::Yes if left & (left - 1) != 0 => Stage::Write { at, left: left & (left - 1), all },
                Said::Yes => Stage::LookAgain { at, all },
                _ if self.opens() => self.stage,
                _ if left & (left - 1) != 0 => Stage::Write { at, left: left & (left - 1), all },
                _ => Stage::LookAgain { at, all },
            },
            Stage::LookAgain { at, all } => {
                let differing = match said {
                    Said::Bytes(bytes) if bytes.len() == 16 => self.differing(at, bytes) & all,
                    _ => all,
                };
                self.stay(at, differing);
                self.written += (all & !differing).count_ones() as u16;
                self.next(self.four(at).end)
            }
            Stage::Over => Stage::Over,
        };
    }
}
