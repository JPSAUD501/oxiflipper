// SPDX-License-Identifier: GPL-3.0-only

//! What the screen does with each thing that a work says. A part of the area hears its own works and no others.

use oxiflipper_design::{Scroll, Signal};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_tags::{Broken, Reader};
use oxiflipper_ui::{Change, Ending, Step, Told};

use crate::{
    Came, Facts, Found, Kept, Method, New, Nfc, Numbers, Source, Unlocked, Wants, Where, Work,
    asked::name_of,
    card::{Acts, Unnamed},
    known::Known,
    part::{Cut, Group, has},
    screen::{Hand, Place, SaveLog, Screen, Undoing},
};

impl Nfc {
    fn heard_card<C: Cut>(&mut self, work: &Work, card: Unnamed) -> Step {
        let mut card = card.named(Known::default(), None);
        // The same card is back from its file, with what a person was doing with it.
        if self.is_gone {
            self.is_gone = false;
            if let Hand::Card(hand) = &self.hand {
                (card.path, card.known, card.title) = (hand.path.clone(), hand.known.clone(), hand.title.clone());
                self.hand = Hand::Card(card);
                return Change::Stay.into();
            }
        }
        // What was said to a reader before is not about this one.
        if matches!(work, Work::Open { .. } | Work::Make { .. } | Work::Use { .. }) {
            self.frames = 0;
        }
        (self.is_news, self.is_known) = (true, false);
        match work {
            Work::Open { path } if const { has::<C>(Group::Opens) } => {
                let revision = match self.screen {
                    Screen::Editing { revision, .. } | Screen::Undoing(Undoing::Going(revision)) => revision,
                    _ => 0,
                };
                if revision != 0 && revision != card.revision {
                    return self.fail(Broken::Outside(ProblemCode::Changed));
                }
                card.path = Some(path.clone());
                self.came = match self.screen {
                    Screen::Opening => Some(Came::Opened),
                    Screen::Undoing(Undoing::Opening) => Some(Came::Undone),
                    // The screen has something to do with it, and that comes first.
                    _ => None,
                };
                (self.hand, self.wants, self.kept) = (Hand::Card(card), Wants::Hand, Kept::Never);
            }
            Work::Edit { path, .. } if const { has::<C>(Group::Changes) } => {
                card.path = Some(path.clone());
                (self.hand, self.came) = (Hand::Card(card), Some(Came::Edited));
            }
            Work::Read { .. } | Work::Sum if const { has::<C>(Group::Reads) } => {
                card.path =
                    self.hand.path().filter(|_| matches!(self.screen, Screen::Reading { goes_on: true, .. })).cloned();
                self.kept = if self.asked.is_none() && card.path.is_none() { Kept::Wanted } else { Kept::Never };
                (self.hand, self.frames, self.wants) = (Hand::Card(card), 0, Wants::Hand);
                // The screen has something to do with it, and that comes first.
                self.came = (!matches!(self.screen, Screen::Unlocking { .. })).then_some(Came::Read);
            }
            Work::Make { new } if const { has::<C>(Group::Changes) } => {
                self.draft = Some(Numbers::of(&card));
                (self.hand, self.wants, self.kept) = (Hand::Card(card), Wants::Hand, Kept::Never);
                self.came = Some(Came::Made { is_number: matches!(new, New::A { .. }) });
            }
            Work::Change { path, .. } if const { has::<C>(Group::Changes) } => {
                card.path = path.clone();
                (self.hand, self.came) = (Hand::Card(card), Some(Came::Changed));
                self.keep_again();
            }
            Work::Unlock { path, .. } if const { has::<C>(Group::Unlocks) } => {
                card.path = path.clone();
                card.is_changed |= path.is_some() && self.hand.card().is_some_and(|hand| hand.is_changed);
                self.hand = Hand::Card(card);
                // One that was not in hand before was read by this.
                if self.wants != Wants::Hand && self.asked.is_none() {
                    self.kept = Kept::Wanted;
                }
                self.keep_again();
            }
            // It was read to know its number, or is what a program named. The screen goes on with it.
            _ => {
                card.path = card.path.or(match work.of() {
                    Some(Source::File(path)) => Some(path.clone()),
                    _ => None,
                });
                self.hand = Hand::Card(card);
                return Change::Progress.into();
            }
        }
        Change::Stay.into()
    }

    pub(crate) fn hear<C: Cut>(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (_, Told::Found(Found::Broken(error))) => self.fail(Broken::Inside(error)),
            (_, Told::Found(Found::Fault(fault))) => {
                self.turn_screen(Screen::Failed { fault: Some(fault), details: None })
            }
            (work, Told::Found(Found::Card(card))) => self.heard_card::<C>(work, card),
            (_, Told::Found(Found::Gone)) => {
                self.is_gone = self.hand.card().is_some();
                self.begins_again = self.is_gone;
                Change::Stay.into()
            }
            (_, Told::Found(Found::Place(now))) => {
                if let Screen::Reading { place, .. } | Screen::Copying { place, .. } = &mut self.screen {
                    *place = now;
                }
                if let Screen::Unlocking { is_here, .. } = &mut self.screen {
                    *is_here = now == Where::Here;
                }
                Change::Progress.into()
            }
            // Whatever else has the antenna said already what was wrong. When it never got that far, nobody did.
            (
                Work::Bytes { .. }
                | Work::Contents { .. }
                | Work::Copy { .. }
                | Work::CopyTo { .. }
                | Work::Edit { .. }
                | Work::Keep { .. }
                | Work::Look
                | Work::OpenIt { .. }
                | Work::Page { .. }
                | Work::Prepare { .. }
                | Work::Read { .. }
                | Work::Scan { .. }
                | Work::Talk(_)
                | Work::Unlock { .. },
                Told::Over(Ending::Failed(code)),
            ) if !matches!(self.screen, Screen::Failed { .. } | Screen::Broken { .. }) => {
                self.fail(Broken::Outside(code))
            }
            (work, told) => match work.group() {
                Group::Begins if const { has::<C>(Group::Begins) } => {
                    if let (Told::Over(_), Some(asked)) = (told, &mut self.asked) {
                        asked.has_begun = true;
                    }
                    Change::Stay.into()
                }
                Group::Opens if const { has::<C>(Group::Opens) } => match told {
                    Told::Over(Ending::Failed(code)) => self.fail(Broken::Outside(code)),
                    _ => Change::Stay.into(),
                },
                Group::Reads if const { has::<C>(Group::Reads) } => self.hear_reads(work, told),
                Group::Knows if const { has::<C>(Group::Knows) } => self.hear_knows(told),
                Group::Tells if const { has::<C>(Group::Tells) } => self.hear_inside(told),
                Group::Facts if const { has::<C>(Group::Facts) } => self.hear_facts(told),
                Group::Shows if const { has::<C>(Group::Shows) } => self.hear_shows(work, told),
                Group::Throws if const { has::<C>(Group::Throws) } => {
                    self.is_throwing &= !matches!(told, Told::Over(_));
                    Change::Stay.into()
                }
                Group::Drafts if const { has::<C>(Group::Drafts) } => self.hear_drafts(told),
                Group::Saves if const { has::<C>(Group::Saves) } => self.hear_saves(work, told),
                Group::Changes if const { has::<C>(Group::Changes) } => self.hear_changes(work, told),
                Group::Acts if const { has::<C>(Group::Acts) } => self.hear_acts(work, told),
                Group::Log if const { has::<C>(Group::Log) } => self.hear_log(work, told),
                Group::Copies if const { has::<C>(Group::Copies) } => self.hear_copies(work, told),
                Group::Unlocks if const { has::<C>(Group::Unlocks) } => self.hear_unlocks(work, told),
                Group::Scans if const { has::<C>(Group::Scans) } => self.hear_scans(told),
                Group::Talks if const { has::<C>(Group::Talks) } => self.hear_talks(work, told),
                _ => Change::Stay.into(),
            },
        }
    }

    /// A card on the back.
    fn hear_reads(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            // Nothing was read before Back, or before the card left.
            (Work::Sum, Told::Found(Found::NoCard)) => self.back(),
            // Only who wants it opened does not wait for as long as it takes.
            (Work::Read { .. }, Told::Found(Found::NoCard)) => self.turn_screen(Screen::Unlocked(Unlocked::Nobody)),
            (Work::Read { .. }, Told::Found(Found::Near(family))) => {
                self.reads = family;
                Change::Progress.into()
            }
            (Work::Read { .. }, Told::Found(Found::Hearing(new))) => {
                if let Screen::Read { hearing, .. } = &mut self.screen {
                    *hearing = new;
                }
                Change::Progress.into()
            }
            // It takes long enough for a person to want to see how far it is.
            (Work::Read { .. }, Told::Progress { done: now, total: all }) => match &mut self.screen {
                Screen::Read { .. } => {
                    self.leave_behind();
                    self.turn_screen(Screen::Reading {
                        goes_on: false,
                        place: Where::Here,
                        done: now,
                        total: all,
                        is_over: false,
                    });
                    Change::Progress.into()
                }
                Screen::Reading { done, total, place, .. } => {
                    (*done, *total, *place) = (now, all, Where::Here);
                    Change::Progress.into()
                }
                _ => Change::Stay.into(),
            },
            _ => Change::Stay.into(),
        }
    }

    /// What the card in hand says.
    fn hear_knows(&mut self, told: Told<Found>) -> Step {
        let known = match told {
            Told::Found(Found::Title(title)) => {
                if let Some(hand) = self.hand.card_mut() {
                    hand.title = title;
                }
                return Change::Stay.into();
            }
            Told::Found(Found::Known(known)) => known,
            _ => return Change::Stay.into(),
        };
        self.is_known = true;
        if let Some(hand) = self.hand.card_mut() {
            hand.known = known;
        }
        self.go_on_with_it()
    }

    /// All that it says, for a program.
    fn hear_facts(&mut self, told: Told<Found>) -> Step {
        if let (Told::Found(Found::Facts(facts)), Some(asked)) = (told, &mut self.asked) {
            (asked.told, asked.is_told) = (facts, true);
        }
        Change::Stay.into()
    }

    /// What is in the memory of the card in hand.
    fn hear_shows(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (Work::Contents { from, .. }, Told::Found(Found::Within(data, window))) => {
                let scroll = Scroll::at(*from as usize);
                self.turn_screen(Screen::Data { data, window: Some(window), scroll, is_text: false })
            }
            (Work::Contents { .. }, Told::Found(Found::Parts { level, lines, next, total })) => {
                if let Some(asked) = &mut self.asked {
                    (asked.told, asked.total) = (Facts { facts: lines, next, ..Facts::default() }, total);
                }
                self.turn(Place::Contents(level, 0))
            }
            (Work::Bytes { .. }, Told::Found(Found::Bytes(new))) => {
                if let Screen::Data { window, .. } = &mut self.screen {
                    let is_first = window.is_none();
                    *window = Some(new);
                    if is_first {
                        return Change::Keys.into();
                    }
                }
                Change::Stay.into()
            }
            (_, told) => self.hear_inside(told),
        }
    }

    /// The rows and the lines on the screens about the inside of a card, from either of the parts that have them.
    fn hear_inside(&mut self, told: Told<Found>) -> Step {
        match told {
            Told::Found(Found::Lines(some)) => {
                let Screen::Part { lines, is_asking, .. } = &mut self.screen else { return Change::Stay.into() };
                *is_asking = !some.is_last;
                lines.add(some);
                if *is_asking { Change::Stay } else { Change::Keys }.into()
            }
            Told::Found(Found::Row { at, entry }) => {
                if let Screen::Contents(rows) = &mut self.screen {
                    rows.put(at.into(), entry);
                }
                Change::Stay.into()
            }
            Told::Found(Found::Count(count)) => {
                if let Screen::Contents(rows) = &mut self.screen {
                    (rows.count, rows.is_asking) = (Some(count.into()), false);
                    rows.select(rows.selected.min(usize::from(count).saturating_sub(1)));
                }
                Change::Keys.into()
            }
            _ => Change::Stay.into(),
        }
    }

    /// The files of a card.
    fn hear_saves(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (Work::Names { .. }, Told::Found(Found::Free(free))) => {
                if let Screen::Naming { naming, .. } = &mut self.screen {
                    naming.know(free);
                }
                Change::Corrected.into()
            }
            (Work::Names { .. }, Told::Over(_)) => {
                if let Screen::Naming { is_known, .. } = &mut self.screen {
                    *is_known = true;
                }
                Change::Stay.into()
            }
            (Work::Save { .. }, Told::Found(Found::Taken(free))) => {
                let Screen::Naming { naming, saving, .. } = &mut self.screen else { return Change::Stay.into() };
                *saving = None;
                naming.is_taken(&free).into()
            }
            (
                Work::Save { .. } | Work::Store { .. } | Work::Keep { .. },
                Told::Found(Found::Saved { path, revision }),
            ) => {
                let name = name_of(&path);
                self.kept = Kept::Never;
                if let Some(hand) = self.hand.card_mut() {
                    (hand.path, hand.is_unkept, hand.revision) = (Some(path), false, revision);
                    // Only that one goes next to the file, and not into it.
                    hand.is_changed = matches!(work, Work::Keep { .. });
                }
                self.turn_screen(Screen::Saved { name, problem: None })
            }
            (Work::Store { path, .. }, Told::Over(Ending::Failed(code))) => {
                self.turn_screen(Screen::Saved { name: name_of(path), problem: Some(code) })
            }
            (Work::Save { name }, Told::Over(Ending::Failed(code))) => {
                self.turn_screen(Screen::Saved { name: name.clone(), problem: Some(code) })
            }
            _ => Change::Stay.into(),
        }
    }

    /// The draft of the card in hand.
    fn hear_drafts(&mut self, told: Told<Found>) -> Step {
        match told {
            Told::Found(Found::Drafted(is_there)) => {
                self.kept = if is_there { Kept::There } else { Kept::Out };
                Change::Stay.into()
            }
            Told::Over(_) => {
                // It ended before it could say anything.
                if self.kept == Kept::Wanted {
                    self.kept = Kept::Out;
                }
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }

    /// A card that was made here, or gets other numbers.
    fn hear_changes(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (Work::Undo { path }, Told::Over(Ending::Done)) => {
                self.hand = Hand::File(path.clone());
                self.turn_screen(Screen::Undoing(Undoing::Opening));
                Change::Stay.into()
            }
            (Work::TakeAny { .. }, Told::Over(ending)) => {
                if let Screen::Inside { is_saving, .. } = &mut self.screen {
                    *is_saving = false;
                }
                match ending {
                    Ending::Failed(code) => {
                        self.leave_behind();
                        self.fail(Broken::Outside(code))
                    }
                    Ending::Done => {
                        if let Some(hand) = self.hand.card_mut() {
                            hand.is_changed |= hand.path.is_some();
                            hand.is_unkept = false;
                        }
                        self.keep_again();
                        Change::Keys.into()
                    }
                    Ending::Stopped => Change::Stay.into(),
                }
            }
            (Work::Change { .. }, Told::Over(Ending::Failed(code))) => {
                self.leave_behind();
                self.fail(Broken::Outside(code))
            }
            (Work::Undo { .. }, Told::Over(Ending::Failed(code))) => {
                self.turn_screen(Screen::Undoing(Undoing::Failed(code)))
            }
            _ => Change::Stay.into(),
        }
    }

    /// The device in the place of the card.
    fn hear_acts(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            // It said how long, and that is over.
            (Work::Use { .. }, Told::Over(Ending::Done)) => self.first_screen(),
            (Work::Use { .. }, Told::Over(Ending::Failed(code))) => match self.hand.card() {
                Some(hand) if hand.kind.acts() == Acts::Never => self.saved_one(),
                _ if matches!(self.screen, Screen::Failed { .. }) => Change::Stay.into(),
                _ => self.fail(Broken::Outside(code)),
            },
            (Work::Listen { .. }, Told::Over(Ending::Failed(code)))
                if !matches!(self.screen, Screen::Failed { .. } | Screen::Broken { .. }) =>
            {
                if self.hand.card().is_some() { self.first_screen() } else { self.fail(Broken::Outside(code)) }
            }
            (Work::Use { .. } | Work::Listen { .. }, Told::Found(Found::Spoke(count))) => {
                self.frames = count;
                if let Screen::Use { reader, .. } = &mut self.screen
                    && *reader != Reader::Asked
                {
                    *reader = Reader::Asked;
                    return Change::Heard(Signal::Done).into();
                }
                Change::Progress.into()
            }
            (Work::Use { .. }, Told::Found(Found::Log(window))) => {
                if let Screen::Use { log, .. } = &mut self.screen {
                    *log = window;
                }
                Change::Progress.into()
            }
            (Work::Use { .. }, Told::Found(Found::Wrote { is_kept })) => {
                if let Some(hand) = self.hand.card_mut() {
                    (hand.is_changed, hand.is_unkept) = (true, !is_kept);
                }
                self.keep_again();
                if let Screen::Use { wrote, .. } = &mut self.screen {
                    *wrote = is_kept;
                }
                Change::Progress.into()
            }
            (Work::Listen { .. }, Told::Found(Found::Said(password))) => {
                self.method = Method::Reader(password);
                self.turn(Place::OpenReady)
            }
            (Work::Listen { .. }, Told::Found(Found::SaysNothing)) => {
                if let Screen::Listening { says_nothing, .. } = &mut self.screen {
                    *says_nothing = true;
                }
                Change::Progress.into()
            }
            _ => Change::Stay.into(),
        }
    }

    /// What they said to each other.
    fn hear_log(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (Work::Log { .. }, Told::Found(Found::Log(new))) => {
                if let Screen::Log { window, .. } = &mut self.screen {
                    *window = Some(new);
                }
                Change::Stay.into()
            }
            (Work::SaveLog { .. }, Told::Over(ending)) => self.turn_screen(Screen::SaveLog(match ending {
                Ending::Done => SaveLog::Done,
                Ending::Failed(code) => SaveLog::Failed(code),
                Ending::Stopped => SaveLog::Asked,
            })),
            _ => Change::Stay.into(),
        }
    }

    /// Another tag.
    fn hear_copies(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (Work::Look, Told::Found(Found::There(there))) => self.see(there),
            (Work::CopyTo { .. }, Told::Found(Found::There(Some(there)))) => {
                if let Screen::Copying { to, .. } = &mut self.screen {
                    *to = there;
                }
                Change::Progress.into()
            }
            (Work::Copy { .. } | Work::CopyTo { .. }, Told::Progress { done: now, total: all }) => {
                if let Screen::Copying { done, total, place, .. } = &mut self.screen {
                    (*done, *total, *place) = (now, all, Where::Here);
                }
                Change::Progress.into()
            }
            (Work::Copy { .. } | Work::CopyTo { .. }, Told::Found(Found::Copied(copied))) => {
                let Screen::Copying { over, .. } = &mut self.screen else { return Change::Stay.into() };
                *over = Some(copied);
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    /// What is behind a password or a key.
    fn hear_unlocks(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (Work::OpenIt { .. }, Told::Found(Found::Prepared { secret, risk })) => {
                if let Some(asked) = &mut self.asked {
                    asked.prepared = Some((secret, risk));
                }
                Change::Progress.into()
            }
            (Work::Unlock { .. } | Work::OpenIt { .. }, Told::Progress { .. }) => {
                if let Screen::Unlocking { is_here, .. } = &mut self.screen {
                    *is_here = true;
                }
                Change::Progress.into()
            }
            (Work::Prepare { .. }, Told::Found(Found::Prepared { secret, risk })) => {
                if let Screen::OpenReady { prepared, is_asking } = &mut self.screen {
                    (*prepared, *is_asking) = (Some((secret, risk)), false);
                }
                Change::Corrected.into()
            }
            (
                Work::Unlock { .. } | Work::Prepare { .. } | Work::OpenIt { .. },
                Told::Found(Found::Unlocked(unlocked)),
            ) => self.turn_screen(Screen::Unlocked(unlocked)),
            (Work::Prepare { .. }, Told::Found(Found::Hearing(_))) => Change::Progress.into(),
            _ => Change::Stay.into(),
        }
    }

    /// Every way in which a card answers.
    fn hear_scans(&mut self, told: Told<Found>) -> Step {
        match told {
            Told::Found(Found::NoCard) => self.turn_screen(Screen::NoTag),
            Told::Found(Found::Scanned(now)) => {
                if let Screen::Read { scanned, .. } = &mut self.screen {
                    *scanned = now;
                }
                Change::Progress.into()
            }
            Told::Found(Found::Speaks(speaks)) => {
                if let Some(asked) = &mut self.asked {
                    asked.told.facts = speaks.text();
                }
                self.turn_screen(Screen::Speaks { lines: speaks.lines(), scroll: Scroll::default() })
            }
            _ => Change::Stay.into(),
        }
    }

    /// What only a program asks of a card.
    fn hear_talks(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (_, Told::Found(Found::Talked(uid, answers, talked))) => {
                let Screen::Talking { over, .. } = &mut self.screen else { return Change::Stay.into() };
                *over = Some((uid, answers, talked));
                Change::Opened.into()
            }
            (_, Told::Found(Found::Paged(uid, paged))) => {
                let Screen::Page { over, .. } = &mut self.screen else { return Change::Stay.into() };
                *over = Some((uid, paged));
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }
}
