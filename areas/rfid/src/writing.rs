// SPDX-License-Identifier: GPL-3.0-only

//! The part that copies a card to a blank and takes the password off one, and has the tools: cards that are typed in, and
//! recordings. What is in hand stays in the area while the code changes, and so do the screens under this one.

use oxiflipper_design::{Alphabet, Dial, Key, Keyboard, Line, Text, Touch, Typing, leap, step};
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request, TagCopyResultEnd};
use oxiflipper_rfid::{Card as Badge, t5577};
use oxiflipper_tags::{Broken, Chosen, Copied, Copying, Doors, Menu, Menus, Tag as _, There};
use oxiflipper_ui::{
    Area as _, Around, Both, Change, Choice, Door, Ending, Nature, Returned, Route, Shown, Sight, Spot, Step, To, Told,
};

use crate::{
    Done, First, Found, Half, InHand, Kind, Options, Recording, Rfid, Unlocked, Ways, Work, Written, bytes_of,
    card::{numbers, with_number, wrong},
    pick_card,
    screen::{Hand, Place, Purpose, Screen},
};

mod asked;
mod view;

pub(crate) struct Writing;

/// What a row of the menu of a recording does that only it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Plays {
    Send(Half),
    WhichCard,
}

impl Rfid {
    /// To the question before a copy. From there Back leads to the menu of the card, and never to a list of passwords.
    fn ask_to_copy(&mut self) -> Step {
        self.way.cut(|place| matches!(place, Place::Locks | Place::CopyReady));
        self.turn(Place::CopyReady)
    }

    /// What is typed is a type of card, whose numbers come next.
    fn begin_new(&mut self, kind: Kind) -> Step {
        self.draft = kind.blank();
        self.hand = Hand::Nothing;
        self.go(Place::Numbers(0))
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

    fn touch_numbers(&mut self, selected: usize) -> Step {
        let Some(draft) = self.draft else { return Change::Stay.into() };
        let rows = numbers(&draft).count();
        if let Some(number) = numbers(&draft).nth(selected) {
            let digits = decimal(number.most).count();
            let text = Line::from_format(format_args!("{:0digits$}", number.value));
            return self.open_screen(Screen::Dial { dial: Dial::new(text.as_str()), at: selected });
        }
        match selected - rows {
            0 => self.open_screen(bytes_of(&draft)),
            _ if selected + 1 < number_rows(&draft) => Change::Stay.into(),
            _ if self.is_saved() => {
                self.screen = Screen::Numbers { selected, is_saving: true };
                Change::Moved.into()
            }
            _ => self.found(InHand::new(draft)),
        }
    }

    /// What was typed is the new draft, and its numbers are on again.
    fn take_draft(&mut self, card: Option<Badge>, selected: usize) -> Step {
        let Some(card) = card else { return Change::Stay.into() };
        self.draft = Some(card);
        self.way.cut(|place| matches!(place, Place::Numbers(_)));
        self.screen = Screen::Numbers { selected, is_saving: false };
        Change::Returned.into()
    }

    fn typed(&mut self, purpose: Purpose, password: u32, options: &mut Options) -> Step {
        match purpose {
            Purpose::Lock => self.lock_with(password, options),
            Purpose::Copy => {
                self.old = Some(password);
                self.ask_to_copy()
            }
            Purpose::Unlock => {
                self.old = Some(password);
                self.way.cut(|place| place == Place::UnlockReady);
                self.turn(Place::UnlockReady)
            }
        }
    }

    fn ask_password(&mut self, purpose: Purpose) -> Step {
        let keyboard = Keyboard::new(Alphabet::Hex, 8).with_lengths(&[8]);
        self.open_screen(Screen::Password { keyboard, purpose, is_warned: false })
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
        }
        let Screen::Copying { there, .. } = self.screen else { return Change::Stay.into() };
        self.screen = Screen::Copying { copying: Copying::Over(copied), there };
        Change::Opened.into()
    }

    /// Something else is on the back now. What OK acts on is not the same any more, so no key from before counts.
    fn see(&mut self, card: Option<Badge>) -> Step {
        let wanted = self.hand.card().and_then(|hand| hand.card.as_written());
        match &mut self.screen {
            Screen::CopyReady { ready, heard, .. } if *heard != card || ready.there == There::Another => {
                *heard = card;
                ready.there = match card {
                    // It says so until there is one that can be named.
                    None if ready.there == There::Another => return Change::Stay.into(),
                    None => There::Silent,
                    card if card == wanted => There::Same,
                    Some(card) => There::One(Text::of(card.protocol().name())),
                };
            }
            Screen::UnlockReady { heard, .. } if *heard != card => *heard = card,
            _ => return Change::Stay.into(),
        }
        Change::Corrected.into()
    }

    fn touch_place(&mut self, place: Place, around: &mut Around<'_, '_, Options>) -> Step {
        match place {
            Place::Doors(doors, row) => {
                let door = doors.open(around.menu()).nth(row);
                match door.map(|door| (door.screen, door.about)) {
                    Some(("rfid.new", _)) => self.go(Place::Doors(Doors::New, 0)),
                    Some(("rfid.unlock.list", _)) => self.go(Place::Doors(Doors::Unlock, 0)),
                    Some(("rfid.recordings", _)) => self.go(Place::Recordings(0)),
                    Some(("rfid.add.type", _)) => self.go(types(around.options.kind)),
                    Some(("rfid.unlock.ready", _)) => {
                        self.old = None;
                        self.go(Place::UnlockReady)
                    }
                    Some((screen, about)) => Step::Go(Route::Spot(Spot::new(screen).about(Line::of(about)))),
                    None => Change::Stay.into(),
                }
            }
            Place::Types(row) => {
                let Some(kind) = Kind::ALL.get(row).copied() else { return Change::Stay.into() };
                around.options.kind = kind;
                self.begin_new(kind)
            }
            Place::RecordReady => self.open_screen(Screen::Record { percent: 0 }),
            Place::Recording(row) => {
                let Some(recording) = self.hand.recording() else { return Change::Stay.into() };
                match recording_menu(recording).at(row) {
                    Some(Chosen::Area(Plays::Send(half))) => self.open_screen(Screen::Sending { half, skips: false }),
                    Some(Chosen::Area(Plays::WhichCard)) => self.open_screen(Screen::Analyzing),
                    Some(chosen) => self.touch_file(chosen, around),
                    None => Change::Stay.into(),
                }
            }
            _ => Change::Stay.into(),
        }
    }

    fn select_place(&self, place: Place, touch: Touch, around: &Around<'_, '_, Options>) -> Option<Place> {
        Some(match place {
            Place::Doors(doors, row) => Place::Doors(doors, step(row, doors.open(around.menu()).count(), touch)),
            Place::Types(row) => Place::Types(leap(row, Kind::ALL.len(), touch)),
            Place::Recording(row) => {
                let count = self.hand.recording().map_or(0, |recording| recording_menu(recording).count());
                Place::Recording(step(row, count, touch))
            }
            _ => return None,
        })
    }

    /// The same as [`Rfid::measured`], for what this part writes, sends and records.
    fn written_down(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, &told) {
            (Work::Copy { .. }, Told::Found(found)) => self.copied_fact(found),
            (Work::Unlock { .. }, Told::Found(found)) => self.unlocked_fact(found),
            (Work::Record { .. }, Told::Found(Found::Pulses(pulses))) => self.done = Done::Recorded { pulses: *pulses },
            (Work::Record { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording.clone());
            }
            (Work::Send { .. }, Told::Found(Found::Played { ms, holes })) => {
                self.done = Done::Sent { played: *ms, holes: *holes };
            }
            (Work::Analyze { .. }, Told::Found(Found::Looked(looked))) => self.done = Done::Looked(*looked),
            _ => {}
        }
        self.goes_on(told)
    }

    fn written(&self) -> Written {
        if let Done::Written(written) = self.done { written } else { Written::default() }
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
}

/// The list of types, on this one.
pub(crate) fn types(kind: Kind) -> Place {
    Place::Types(Kind::ALL.iter().position(|other| *other == kind).unwrap_or(0))
}

/// The digits of a number, one by one.
fn decimal(number: u64) -> impl Iterator<Item = u64> {
    core::iter::successors(Some(number), |left| Some(left / 10).filter(|left| *left > 0))
}

/// The numbers, the bytes, what looks wrong and Done.
fn number_rows(card: &Badge) -> usize {
    numbers(card).count() + 2 + usize::from(wrong(card).is_some())
}

/// What was typed, with the type that the card has.
fn card_of(old: &Badge, digits: &str) -> Option<Badge> {
    let mut bytes = [0; 12];
    let bytes = bytes.get_mut(..old.data().len())?;
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(digits.get(2 * at..2 * at + 2)?, 16).ok()?;
    }
    Badge::new(old.protocol(), bytes)
}

fn password_of(text: &str) -> Option<u32> {
    (text.len() == 8).then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

fn recording_menu(recording: &Recording) -> Menus<Plays> {
    use oxiflipper_tags::Extra;

    const FIRST: Extra<Plays> =
        Extra { words: Both("Send 1", "Enviar 1"), note: "", sends: true, does: Plays::Send(Half::First) };
    const SECOND: Extra<Plays> =
        Extra { words: Both("Send 2", "Enviar 2"), note: "", sends: true, does: Plays::Send(Half::Second) };
    const WHICH: Extra<Plays> =
        Extra { words: Both("Which card?", "Qual cartão?"), note: "", sends: false, does: Plays::WhichCard };
    let extra: &'static [Extra<Plays>] = match recording.has {
        [true, true] => &[FIRST, SECOND, WHICH],
        [true, false] => &[FIRST, WHICH],
        [false, true] => &[SECOND, WHICH],
        [false, false] => &[],
    };
    Menus::new(Menu::File, extra)
}

impl Door<Rfid> for Writing {
    fn open(&self, to: To<'_>, into: &mut Option<Rfid>, around: &mut Around<'_, '_, Options>) {
        *into = Rfid::open(to, around);
    }

    fn ask(
        &self,
        request: &Request<'_>,
        into: &mut Option<Rfid>,
        _: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        *into = Some(asked::asked(request)?);
        Ok(())
    }

    fn nature(&self, area: &Rfid) -> Nature {
        area.nature()
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        area.touch_writing(touch, is_ok, around)
    }

    fn end(&self, area: &mut Rfid, around: &mut Around<'_, '_, Options>) -> Step {
        area.end(around)
    }

    fn stop(&self, area: &mut Rfid, around: &mut Around<'_, '_, Options>) -> Step {
        area.stop(around)
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        area.work_writing()
    }

    fn begins(&self, area: &mut Rfid, work: &Work) {
        area.begins(work);
    }

    fn heard(&self, area: &mut Rfid, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        area.heard_writing(work, told)
    }

    fn returned(&self, area: &mut Rfid, with: Returned<'_>, around: &mut Around<'_, '_, Options>) -> Step {
        area.returned(with, around)
    }

    fn fold(&self, area: &Rfid) -> Option<Spot> {
        area.fold()
    }

    fn is_unsaved(&self, area: &Rfid) -> bool {
        area.is_unsaved()
    }

    fn found<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        area.gives_writing()
    }
}

impl Rfid {
    fn touch_writing(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let (turn, now) = (around.settings().turn, around.now);
        let last = password_of(around.options.password.as_str());
        self.is_touched(touch, around);
        // Those that type have a Back of their own.
        match &mut self.screen {
            Screen::Password { keyboard, purpose, is_warned } => {
                let purpose = *purpose;
                return match keyboard.touch(touch, is_ok, turn, now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.back(),
                    Typing::Saved => {
                        let Some(password) = password_of(keyboard.text()) else { return Change::Stay.into() };
                        if purpose == Purpose::Lock && !*is_warned && t5577::PASSWORDS.contains(&password) {
                            *is_warned = true;
                            let typed = Line::of(keyboard.text());
                            keyboard.offer(typed.as_str());
                            return Change::Corrected.into();
                        }
                        self.typed(purpose, password, around.options)
                    }
                };
            }
            Screen::Bytes { keyboard } => {
                return match keyboard.touch(touch, is_ok, turn, now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.back(),
                    Typing::Saved => {
                        let card = self.draft.and_then(|old| card_of(&old, keyboard.text()));
                        let row = card.map_or(0, |card| numbers(&card).count());
                        // On "Done", as nothing is left to type.
                        let last = card.map_or(row, |card| number_rows(&card) - 1);
                        self.take_draft(card, last)
                    }
                };
            }
            _ => {}
        }
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        if is_ok {
            return match &self.screen {
                Screen::At(place) => self.touch_place(*place, around),
                Screen::Locks { selected, offered } => {
                    let row = Self::locks(*offered, last).into_iter().flatten().nth(*selected);
                    match row {
                        Some((password, _)) => self.lock_with(password, around.options),
                        None => self.ask_password(Purpose::Lock),
                    }
                }
                Screen::CopyReady { ready, heard, .. } if ready.may(InHand::SORT) => {
                    let there = *heard;
                    self.screen = Screen::Copying { copying: Copying::Going, there };
                    Change::Opened.into()
                }
                Screen::Copying { copying: Copying::Over(copied), .. } => {
                    if matches!(copied, Copied::Done { .. } | Copied::WriteDown { .. }) {
                        self.old = None;
                    }
                    self.ask_to_copy()
                }
                Screen::Numbers { selected, .. } => {
                    let selected = *selected;
                    self.touch_numbers(selected)
                }
                Screen::Dial { dial, at } => {
                    let (at, number) = (*at, dial.text().parse().ok());
                    let card = self.draft.zip(number).and_then(|(card, number)| with_number(&card, at, number));
                    self.take_draft(card, at)
                }
                Screen::UnlockReady { heard, .. } => {
                    let there = *heard;
                    self.way.cut(|place| place == Place::UnlockReady);
                    self.screen = Screen::Unlocking { there, last, done: 0, total: 0 };
                    Change::Opened.into()
                }
                Screen::Unlocked(Unlocked::Opened { .. } | Unlocked::Already) => pick_card(),
                Screen::Unlocked(Unlocked::NoneOpened) => self.ask_password(Purpose::Unlock),
                Screen::Unlocked(_) => self.turn(Place::UnlockReady),
                Screen::Recordings(recordings) => match recordings.selected.checked_sub(1) {
                    None => self.go(Place::RecordReady),
                    Some(at) => {
                        let Some(recording) = recordings.window.get(at).cloned() else { return Change::Stay.into() };
                        self.leave_behind();
                        self.hand = Hand::Recording(recording);
                        self.turn(Place::Recording(0))
                    }
                },
                Screen::Recorded { problem: Some(_) } => {
                    self.screen = Screen::Record { percent: 0 };
                    Change::Opened.into()
                }
                _ => Change::Stay.into(),
            };
        }
        // Down stops what goes on, and says more of it.
        if touch == Touch::Press(Key::Down) {
            match &self.screen {
                Screen::Copying { copying: Copying::Over(Copied::NoChange | Copied::Locked), .. } => {
                    return self.ask_password(Purpose::Copy);
                }
                Screen::UnlockReady { .. } => return self.ask_password(Purpose::Unlock),
                _ => {}
            }
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        if let Screen::At(place) = self.screen {
            let Some(place) = self.select_place(place, touch, around) else { return Change::Stay.into() };
            self.screen = Screen::At(place);
            return Change::Moved.into();
        }
        match &mut self.screen {
            Screen::Locks { selected, offered } => {
                let count = Self::locks(*offered, last).iter().flatten().count() + 1;
                *selected = step(*selected, count, touch);
            }
            Screen::Numbers { selected, .. } => {
                let count = self.draft.as_ref().map_or(0, number_rows);
                *selected = step(*selected, count, touch);
            }
            Screen::Dial { dial, .. } => {
                if let Touch::Press(key) | Touch::Repeat(key) = touch {
                    dial.press(key);
                }
            }
            Screen::Recordings(recordings) => {
                recordings.select(leap(recordings.selected, recordings.rows(), touch));
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn work_writing(&self) -> Option<Work> {
        let hand = self.hand.card();
        Some(match &self.screen {
            Screen::Opening { .. } => {
                let Hand::File(path) = &self.hand else { return None };
                Work::Open { path: path.clone() }
            }
            Screen::Locks { offered: None, .. } => Work::Suggest,
            Screen::CopyReady { is_looking: true, .. } | Screen::UnlockReady { is_looking: true, .. } => Work::Look,
            Screen::Copying { copying: Copying::Going, there } => {
                let InHand { card, path, .. } = hand?.clone();
                Work::Copy { card, there: *there, old: self.old, new: self.new, path, from: None }
            }
            Screen::Numbers { is_saving: true, .. } => Work::Keep { path: hand?.path.clone()?, card: self.draft? },
            Screen::Unlocking { there, last, .. } => {
                let first = First::of([self.old, *last].into_iter().flatten());
                Work::Unlock { there: *there, first, and_known: true }
            }
            Screen::Recordings(recordings) => Work::Recordings { first: recordings.wants()? },
            Screen::Record { .. } => Work::Record { stem: None, seconds: 0, ways: Ways::Both },
            Screen::Sending { half, .. } => Work::Send { path: self.hand.recording()?.file(*half), seconds: 0 },
            Screen::Analyzing => Work::Analyze { recording: self.hand.recording()?.clone() },
            Screen::Running { work, done: false } => work.clone(),
            Screen::Kinds { is_over: false, .. } => Work::Kinds,
            _ => return None,
        })
    }

    fn heard_writing(&mut self, work: &Work, told: Told<Found>) -> Step {
        if let Some(step) = self.hear_trouble(work, &told) {
            return step;
        }
        if self.is_measured() {
            return self.written_down(work, told);
        }
        match (work, told) {
            (Work::Open { path }, Told::Found(Found::Card { card, password })) => {
                self.hand = Hand::Card(InHand { password, path: Some(path.clone()), ..InHand::new(card) });
                (self.old, self.new) = (None, None);
                self.turn(Place::CopyReady)
            }
            (Work::Open { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording);
                self.turn(Place::Recording(0))
            }
            (
                Work::Open { .. }
                | Work::Send { .. }
                | Work::Copy { .. }
                | Work::Unlock { .. }
                | Work::Recordings { .. }
                | Work::Analyze { .. },
                Told::Over(Ending::Failed(code)),
            ) => self.did_not(code),
            (Work::Look, Told::Over(Ending::Failed(code))) => self.fail(Broken::Elsewhere(code)),
            (Work::Look, Told::Found(Found::There(card))) => self.see(card),
            (Work::Keep { card, .. }, Told::Over(Ending::Done)) => {
                if let Hand::Card(hand) = &mut self.hand {
                    (hand.card, hand.country) = (*card, Text::default());
                }
                self.back()
            }
            (Work::Keep { .. }, Told::Over(Ending::Failed(code))) => {
                if let Screen::Numbers { is_saving, .. } = &mut self.screen {
                    *is_saving = false;
                }
                self.leave_behind();
                self.did_not(code)
            }
            (Work::Suggest, Told::Found(Found::Password(password))) => {
                if let Screen::Locks { offered, .. } = &mut self.screen {
                    *offered = Some(password);
                }
                Change::Corrected.into()
            }
            (Work::Copy { .. }, Told::Found(Found::Copied(copied))) => self.copied(copied),
            (Work::Copy { .. }, Told::Found(Found::Another)) => {
                self.screen = self.copy_ready(There::Another);
                Change::Opened.into()
            }
            (Work::Unlock { .. }, Told::Progress { done: now, total: all }) => {
                if let Screen::Unlocking { done, total, .. } = &mut self.screen {
                    (*done, *total) = (now, all);
                }
                Change::Progress.into()
            }
            (Work::Unlock { .. }, Told::Found(Found::Unlocked(unlocked))) => {
                self.screen = Screen::Unlocked(unlocked);
                Change::Opened.into()
            }
            (Work::Recordings { .. }, Told::Found(Found::Row { at, recording })) => {
                if let Screen::Recordings(recordings) = &mut self.screen {
                    recordings.window.put(at, recording);
                }
                Change::Stay.into()
            }
            (Work::Recordings { .. }, Told::Found(Found::Count(count))) => {
                if let Screen::Recordings(recordings) = &mut self.screen {
                    recordings.window.ends(count);
                    recordings.selected = recordings.selected.min(count.into());
                }
                Change::Keys.into()
            }
            (Work::Record { .. }, Told::Progress { done, total }) => {
                if let Screen::Record { percent } = &mut self.screen {
                    *percent = (u64::from(done) * 100 / u64::from(total.max(1))).min(100) as u8;
                }
                Change::Progress.into()
            }
            (Work::Record { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording);
                self.screen = Screen::Recorded { problem: None };
                Change::Opened.into()
            }
            (Work::Record { .. }, Told::Over(Ending::Failed(code))) => {
                self.screen = Screen::Recorded { problem: Some(code) };
                Change::Opened.into()
            }
            (Work::Send { .. }, Told::Found(Found::Skips)) => {
                if let Screen::Sending { skips, .. } = &mut self.screen {
                    *skips = true;
                }
                Change::Progress.into()
            }
            (Work::Analyze { .. }, Told::Found(Found::Card { card, .. })) => self.found(InHand::new(card)),
            (Work::Analyze { .. }, Told::Found(Found::NoCard)) => {
                self.screen = Screen::NoCard;
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }
}
