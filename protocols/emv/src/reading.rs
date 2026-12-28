// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_nfc::apdu::{Command, Status, answer};
use oxiflipper_nfc::blocks::{Introduced, Message, Next, Talk};
use oxiflipper_nfc::{Bytes, Trouble};

use crate::tags::{self, Lengths, Values};
use crate::{Application, Card, Name, Payment};

/// The list of applications that a card with contactless payment has under this name.
const DIRECTORY: &[u8] = b"2PAY.SYS.DDF01";

/// How often the same question is asked when it ends in trouble, before it is left out.
const TRIES: u8 = 2;
/// How often a card is chosen again in all, before it is given up.
const WAKES: u8 = 6;

/// The files that can have the name of the holder or the number without saying so, and how many records of each are
/// looked at. Momentum does it with the last two, only for the name.
const HIDDEN_FILES: u8 = 3;
const HIDDEN_RECORDS: u8 = 5;

/// Reads all that a bank card says without a payment.
///
/// What the card refuses is left out and the reading goes on, so [`card`](Self::card) has what there is at any moment.
#[derive(Clone)]
pub struct Reading {
    card: Card,
    /// The number that it was chosen with.
    uid: Bytes<10>,
    stage: Stage,
    /// The application has to be opened again before the reading goes on.
    opens: Opens,
    /// Which application to open, when somebody chose.
    wish: Option<Bytes<16>>,
    /// Those that the card did not let us open, one bit for each.
    refused: u8,
    /// What the card wants to hear before it says where its files are.
    options: Bytes<64>,
    /// Where they are, four bytes for each.
    files: Bytes<64>,
    /// Whether the card said where they are.
    has_files: bool,
    /// Which records of the files that can hide something were read, one byte for each file.
    seen: [u8; HIDDEN_FILES as usize],
    /// The file with the payments, and how many it can have.
    log: Option<(u8, u8)>,
    format: Bytes<64>,
    tries: u8,
    wakes: u8,
    /// Whether something was left out because no good answer came.
    has_lost: bool,
    trouble: Option<Trouble>,
}

/// What to ask next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Directory,
    Open,
    Options,
    /// Which of the files, and which record of it.
    File(usize, u8),
    Counter,
    LastOnline,
    PinTries,
    LogFormat,
    Log(u8),
    Hidden(u8, u8),
    Over,
    /// It has no list of applications.
    NoBankCard,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Opens {
    No,
    Application,
    Options,
}

impl Reading {
    /// Reads the application that the card wants to be taken first.
    pub fn new() -> Self {
        Self {
            card: Card { is_cut: true, ..Card::default() },
            uid: Bytes::new(),
            stage: Stage::Directory,
            opens: Opens::No,
            wish: None,
            refused: 0,
            options: Bytes::new(),
            files: Bytes::new(),
            has_files: false,
            seen: [0; HIDDEN_FILES as usize],
            log: None,
            format: Bytes::new(),
            tries: 0,
            wakes: 0,
            has_lost: false,
            trouble: None,
        }
    }

    /// Reads another one of the [applications](Card::applications) that a card said it has.
    pub fn of(application: &Application) -> Self {
        Self { wish: Some(application.id.clone()), ..Self::new() }
    }

    pub fn card(&self) -> &Card {
        &self.card
    }

    pub fn into_card(self) -> Card {
        self.card
    }

    /// The step to ask now, which can be one that only brings the card back to where it was.
    fn now(&self) -> Stage {
        match self.opens {
            Opens::No => self.stage,
            Opens::Application => Stage::Open,
            Opens::Options => Stage::Options,
        }
    }

    /// The first application that was not refused, in the order that the card wants.
    fn best(&self) -> Option<usize> {
        let is_open = |at: &usize| self.refused >> at & 1 == 0;
        let all = self.card.applications().count();
        match &self.wish {
            Some(wish) => (0..all).filter(is_open).find(|at| self.card.applications[*at].id == *wish),
            // Zero is one that the card did not give a place.
            None => (0..all).filter(is_open).min_by_key(|at| match self.card.applications[*at].priority {
                None | Some(0) => u8::MAX,
                Some(place) => place,
            }),
        }
    }

    /// A question after which nothing is missing is left out.
    fn skip(&mut self) {
        loop {
            self.stage = match self.stage {
                Stage::Open => match self.best() {
                    Some(best) => {
                        self.card.chosen = best;
                        return;
                    }
                    None => Stage::Over,
                },
                Stage::File(at, record) => match self.files.get(at * 4..).and_then(<[u8]>::first_chunk) {
                    None => Stage::Counter,
                    Some(&[_, first, last, _]) if record.max(first) > last => Stage::File(at + 1, 0),
                    // No record is number 0.
                    Some(&[_, first, ..]) if record < first.max(1) => Stage::File(at, first.max(1)),
                    Some(_) => return,
                },
                Stage::Counter if self.card.counter.is_some() => Stage::LastOnline,
                Stage::LastOnline if self.card.last_online.is_some() => Stage::PinTries,
                Stage::PinTries if self.card.pin_tries.is_some() => Stage::LogFormat,
                Stage::LogFormat if self.log.is_none() => Stage::Hidden(1, 1),
                Stage::Log(record) if self.log.is_none_or(|(_, last)| record == 0 || record > last) => {
                    Stage::Hidden(1, 1)
                }
                Stage::Hidden(file, _) if file > HIDDEN_FILES => Stage::Over,
                Stage::Hidden(..) if self.card.number().is_some() && !self.card.holder.is_empty() => Stage::Over,
                Stage::Hidden(1, _) if self.card.number().is_some() => Stage::Hidden(2, 1),
                Stage::Hidden(file, record) if record > HIDDEN_RECORDS => Stage::Hidden(file + 1, 1),
                Stage::Hidden(file, record) if self.seen[usize::from(file - 1)] >> record & 1 != 0 => {
                    Stage::Hidden(file, record + 1)
                }
                _ => return,
            }
        }
    }

    /// Goes on after an answer. What was refused ends the file that it was in.
    fn go_on(&mut self, was_refused: bool) {
        self.tries = 0;
        self.stage = match self.stage {
            Stage::Directory => Stage::Open,
            Stage::Open if was_refused => {
                self.refused |= 1 << self.card.chosen;
                Stage::Open
            }
            Stage::Open => Stage::Options,
            Stage::Options => Stage::File(0, 0),
            Stage::File(at, record) if was_refused || record == u8::MAX => Stage::File(at + 1, 0),
            Stage::File(at, record) => Stage::File(at, record + 1),
            Stage::Counter => Stage::LastOnline,
            Stage::LastOnline => Stage::PinTries,
            Stage::PinTries => Stage::LogFormat,
            Stage::LogFormat if self.format.is_empty() => Stage::Hidden(1, 1),
            Stage::LogFormat => Stage::Log(1),
            Stage::Log(_) if was_refused => Stage::Hidden(1, 1),
            // Zero is the end, too.
            Stage::Log(record) => Stage::Log(record.wrapping_add(1)),
            Stage::Hidden(file, _) if was_refused => Stage::Hidden(file + 1, 1),
            Stage::Hidden(file, record) => Stage::Hidden(file, record + 1),
            Stage::Over | Stage::NoBankCard => return,
        };
    }

    fn learn_directory(&mut self, data: &[u8]) {
        let mut now = 0;
        for (tag, value) in Values(data) {
            // What is in an entry can come in any order, so it is the entry that starts a new application.
            if tag == tags::ENTRY && self.card.applications.get(now).is_some_and(|now| !now.id.is_empty()) {
                now += 1;
            }
            let Some(application) = self.card.applications.get_mut(now) else {
                self.has_lost = true;
                return;
            };
            match tag {
                tags::ENTRY => *application = Application::default(),
                tags::APPLICATION => self.has_lost |= !fill(&mut application.id, value),
                tags::LABEL => application.label = Name::of_application(value),
                tags::PRIORITY => application.priority = value.first().map(|priority| priority & 0x0F),
                _ => {}
            }
        }
    }

    fn learn_files(&mut self, files: &[u8]) {
        // The place where the reading is belongs to the list of before.
        if self.has_files && self.files[..] != *files {
            self.has_lost = true;
            return;
        }
        self.has_lost |= !fill(&mut self.files, files);
    }

    /// Forgets the card, but not how often one was woken up, so that this comes to an end.
    fn start_over(&mut self) {
        *self = Self { wish: self.wish.take(), wakes: self.wakes, ..Self::new() };
    }

    fn learn(&mut self, data: &[u8]) {
        for (tag, value) in Values(data) {
            match (tag, value) {
                (tags::OPTIONS, _) => self.has_lost |= !fill(&mut self.options, value),
                (tags::FILES, _) => self.learn_files(value),
                (tags::PLAIN_ANSWER, [first, second, files @ ..]) if self.now() == Stage::Options => {
                    self.card.learn(tags::PROFILE, &[*first, *second]);
                    self.learn_files(files);
                }
                (tags::LABEL, _) => self.card.applications[self.card.chosen].label = Name::of_application(value),
                (tags::LOG, &[file, last]) if (1..=30).contains(&file) => self.log = Some((file, last)),
                (tags::LOG_FORMAT, _) => self.has_lost |= !fill(&mut self.format, value),
                _ => self.card.learn(tag, value),
            }
        }
    }
}

/// Takes all of it or nothing, because half of a list says something else. It says whether there was room.
fn fill<const ROOM: usize>(place: &mut Bytes<ROOM>, value: &[u8]) -> bool {
    place.clear();
    let is_short = value.len() <= ROOM;
    if is_short {
        place.extend(value);
    }
    is_short
}

fn read_record(file: u8, record: u8) -> Command<'static> {
    Command { class: 0x00, instruction: 0xB2, parameters: [record, file << 3 | 0x04], data: &[], expects: Some(256) }
}

fn get_data(tag: u32) -> Command<'static> {
    let [.., high, low] = tag.to_be_bytes();
    Command { class: 0x80, instruction: 0xCA, parameters: [high, low], data: &[], expects: Some(256) }
}

/// Tells the card about a payment that nobody makes, so that it says where its files are.
fn ask_for_options(wanted: &[u8], command: &mut Message) {
    let mut told = Bytes::<252>::new();
    for (tag, length) in Lengths(wanted) {
        let value = tags::TERMINAL.iter().find(|known| known.0 == tag).map_or(&[][..], |known| known.1);
        told.extend(&value[..value.len().min(length)]);
        (value.len()..length).for_each(|_| told.push(0));
    }
    // It wants more than fits, so it hears nothing and refuses.
    if told.is_cut() {
        told.clear();
    }
    let mut data = Bytes::<254>::new();
    data.extend(&[0x83, told.len() as u8]);
    data.extend(&told);
    let ask = Command { class: 0x80, instruction: 0xA8, parameters: [0, 0], data: &data, expects: Some(256) };
    ask.write(command);
}

impl Talk for Reading {
    fn chosen(&mut self, card: Introduced<'_>) {
        if self.uid[..] != *card.uid() {
            // It may be another phone that made up its number too.
            self.start_over();
            self.uid.extend(card.uid());
        }
        self.opens = match self.stage {
            Stage::Directory | Stage::Open => Opens::No,
            _ => Opens::Application,
        };
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        if let Some(trouble) = self.trouble.take() {
            self.wakes += 1;
            return if self.wakes > WAKES { Next::Fail(trouble) } else { Next::Wake { turns_off: true } };
        }
        if self.opens == Opens::No {
            self.skip();
        }
        match self.now() {
            Stage::Directory => Command::select(DIRECTORY).write(command),
            Stage::Open => Command::select(&self.card.applications[self.card.chosen].id).write(command),
            Stage::Options => ask_for_options(&self.options, command),
            Stage::File(at, record) => {
                read_record(self.files.get(at * 4).map_or(0, |file| file >> 3), record).write(command);
            }
            Stage::Counter => get_data(tags::COUNTER).write(command),
            Stage::LastOnline => get_data(tags::LAST_ONLINE).write(command),
            Stage::PinTries => get_data(tags::PIN_TRIES).write(command),
            Stage::LogFormat => get_data(tags::LOG_FORMAT).write(command),
            Stage::Log(record) => read_record(self.log.unwrap_or_default().0, record).write(command),
            Stage::Hidden(file, record) => read_record(file, record).write(command),
            Stage::Over => {
                self.card.is_cut = self.has_lost;
                return Next::Over;
            }
            Stage::NoBankCard => return Next::Fail(Trouble::OtherKind),
        }
        Next::Send
    }

    fn told(&mut self, message: Result<&[u8], Trouble>) {
        let (data, status) = match message.and_then(|message| answer(message).ok_or(Trouble::Unexpected)) {
            Ok(answer) => answer,
            Err(trouble) => {
                self.trouble = Some(trouble);
                // Without the list there is nothing to go on with, and it is asked until the card is given up.
                if self.opens == Opens::No && self.stage != Stage::Directory {
                    self.tries += 1;
                    if self.tries == TRIES {
                        self.has_lost = true;
                        self.go_on(true);
                    }
                }
                return;
            }
        };
        let is_done = status == Status::DONE;
        let was_open = match self.opens {
            Opens::No => false,
            Opens::Application => true,
            Opens::Options => self.has_files,
        };
        if was_open && !is_done {
            // It did this before, so what it refuses now is no answer to the questions that come after.
            self.trouble = Some(Trouble::Unexpected);
            return;
        }
        match self.now() {
            Stage::Directory => {
                if is_done {
                    self.learn_directory(data);
                }
                if self.card.applications().next().is_none() {
                    self.stage = Stage::NoBankCard;
                    return;
                }
            }
            Stage::Log(_) => {
                let payment = if is_done { Payment::of_card(data, &self.format) } else { None };
                if let Some(payment) = payment {
                    self.card.add_payment(payment);
                }
            }
            now if is_done => {
                self.learn(data);
                if let Stage::File(at, record) = now
                    && let Some(file) = self.files.get(at * 4).map(|file| file >> 3)
                    && (1..=HIDDEN_FILES).contains(&file)
                    && record <= HIDDEN_RECORDS
                {
                    self.seen[usize::from(file - 1)] |= 1 << record;
                }
            }
            _ => {}
        }
        self.has_files |= is_done && self.now() == Stage::Options;
        match self.opens {
            Opens::No => self.go_on(!is_done),
            Opens::Application if self.stage != Stage::Options => self.opens = Opens::Options,
            Opens::Application | Opens::Options => self.opens = Opens::No,
        }
    }
}

impl Default for Reading {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Reading {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Reading").field("stage", &self.stage).finish_non_exhaustive()
    }
}
