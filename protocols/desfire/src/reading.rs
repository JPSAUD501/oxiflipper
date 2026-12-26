// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Trouble;
use oxiflipper_nfc::blocks::{Introduced, Message, Next, Talk};

use crate::facts::settings;
use crate::memory::{Command, Kind, Memory, Reason, Status};
use crate::{File, FileKind, Records, Version};

/// How often the same thing is asked when it ends in trouble, before it is left out.
const TRIES: u8 = 3;
/// How many things in a row are left out before the card is given up.
const MOST_LOST: u8 = 2;

/// The most data that is asked for at once, as Momentum does it. When a card is lifted, no more than this is read again.
const PIECE: u32 = 512;

/// Reads all that a card gives without a key.
///
/// The [`Memory`] has what was read at any moment. After trouble the reading goes on where it was, in the middle of a
/// long file too, and what the card refuses is left out without hiding the rest.
#[derive(Debug)]
pub struct Reading<'m> {
    memory: Memory<'m>,
    step: Step,
    /// The place in the list of the application that is being read. None is the card itself.
    application: Option<usize>,
    /// Whether the card is at that application, which it forgets when it is chosen again.
    is_open: bool,
    /// The card has more of the same answer.
    has_more: bool,
    /// How much the answer has to have.
    expected: usize,
    wakes: bool,
    tries: u8,
    lost: u8,
    failed: Option<Trouble>,
}

/// What is asked next. Files are counted by their place in the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Version,
    FreeMemory,
    KeySettings,
    KeyVersion(u8),
    Applications,
    Files,
    FileSettings(usize),
    Data(usize),
    Over,
}

impl<'m> Reading<'m> {
    /// Whatever was in the memory is gone.
    pub fn new(mut memory: Memory<'m>) -> Self {
        memory.clear();
        Self {
            memory,
            step: Step::Version,
            application: None,
            is_open: true,
            has_more: false,
            expected: 0,
            wakes: false,
            tries: 0,
            lost: 0,
            failed: None,
        }
    }

    pub fn memory(&self) -> &Memory<'m> {
        &self.memory
    }

    /// What was read, and where it stopped when the card left before the end.
    pub fn into_memory(mut self) -> Memory<'m> {
        self.memory.undo();
        if !matches!(self.step, Step::Over | Step::Version) {
            let reason = if self.memory.is_full() { Reason::NoRoom } else { Reason::Lost };
            self.memory.close(self.wanted(), reason, self.file_id());
        }
        self.memory
    }

    /// What the reading is after now.
    fn wanted(&self) -> Command {
        match self.step {
            Step::Version => Command::Version,
            Step::FreeMemory => Command::FreeMemory,
            Step::KeySettings => Command::KeySettings,
            Step::KeyVersion(_) => Command::KeyVersion,
            Step::Applications | Step::Over => Command::Applications,
            Step::Files => Command::Files,
            Step::FileSettings(_) => Command::FileSettings,
            Step::Data(_) => self.file().map_or(Command::Data, |file| file.command()),
        }
    }

    fn file_id(&self) -> Option<u8> {
        let (Step::FileSettings(at) | Step::Data(at)) = self.step else { return None };
        self.memory.now().find_kind(Kind::FileIds)?.get(at).copied()
    }

    /// The file that was read last.
    fn file(&self) -> Option<File<'_>> {
        File::last(self.memory.now())
    }

    fn application_id(&self) -> Option<[u8; 3]> {
        let ids = self.memory.entries().find_kind(Kind::ApplicationIds)?;
        ids.as_chunks().0.get(self.application?).copied()
    }

    fn put_gap(&mut self, reason: Reason) {
        let (command, file) = match (self.wanted(), reason) {
            // The first generation does not know its free memory, and nobody misses it. An answer that was lost is missed.
            (Command::FreeMemory, Reason::Refused(_)) => return,
            // The application would not open, so nothing else of it can be asked.
            (_, Reason::Refused(_)) if !self.is_open => (Command::Open, None),
            (wanted, _) => (wanted, self.file_id()),
        };
        // What comes after the last words is missing too, and it is the room that it is missing for.
        let reason = if self.memory.has_room_for(3) { reason } else { Reason::NoRoom };
        self.memory.put_gap(command, reason, file);
    }

    fn next_application(&mut self) {
        self.application = Some(self.application.map_or(0, |now| now + 1));
        self.step = Step::Over;
        if let Some(id) = self.application_id() {
            self.memory.put(Kind::Application, &id);
            self.is_open = false;
            // Without room for it, the list is what was not read to its end.
            self.step = if self.memory.is_full() { Step::Applications } else { Step::KeySettings };
        }
    }

    fn start_versions(&mut self) {
        if self.key_count() == 0 {
            return self.after_versions();
        }
        self.memory.put(Kind::KeyVersions, &[]);
        self.step = Step::KeyVersion(0);
    }

    /// A card that does not say how many it has always has the main one.
    fn key_count(&self) -> u8 {
        self.memory.now_keys().settings().map_or(1, |settings| settings.count())
    }

    fn after_versions(&mut self) {
        if self.application.is_some() {
            self.step = Step::Files;
            return;
        }
        self.step = Step::Applications;
        let is_list_open = match self.memory.now_keys().settings() {
            Some(settings) => settings.is_list_open(),
            None => !self.memory.are_settings_locked(),
        };
        if !is_list_open {
            self.put_gap(Reason::Refused(Status::NEEDS_KEY));
            self.step = Step::Over;
        }
    }

    fn next_file(&mut self, at: usize) {
        self.step = Step::FileSettings(at);
        if self.file_id().is_none() {
            self.next_application();
        }
    }

    fn start_data(&mut self, at: usize) {
        let total = self.file().filter(File::can_anyone_read).map_or(0, |file| file.size());
        if total == 0 {
            return self.next_file(at + 1);
        }
        self.step = Step::Data(at);
        if self.memory.has_room_for(usize::try_from(total).unwrap_or(usize::MAX)) {
            self.memory.put(Kind::Data, &[]);
        } else {
            self.put_gap(Reason::NoRoom);
            self.next_file(at + 1);
        }
    }

    /// Takes a whole answer, and goes on when it is one. One that did not fit is the last.
    fn learn(&mut self) {
        if self.memory.is_full() {
            return;
        }
        let is_good = match self.step {
            Step::Version => {
                // The kind of the chip: 1 is DESFire in every generation.
                if self.memory.open().len() != Version::SIZE || self.memory.open()[1] & 0x0F != 1 {
                    self.failed = Some(Trouble::OtherKind);
                    return;
                }
                true
            }
            Step::FreeMemory => {
                let is_number = self.memory.open().len() == 3;
                self.memory.add(&[0]);
                if !is_number {
                    self.memory.undo();
                    self.step = Step::KeySettings;
                    return;
                }
                true
            }
            Step::KeySettings => self.memory.open().len() == 2,
            Step::KeyVersion(_) => self.memory.news() == 1,
            Step::Applications => are_different::<3>(self.memory.open()),
            Step::Files => are_different::<1>(self.memory.open()),
            Step::FileSettings(_) => {
                let settings = settings(self.file_id().unwrap_or_default(), self.memory.open());
                if let Some(settings) = &settings {
                    self.memory.begin(Kind::File);
                    self.memory.add(settings);
                }
                settings.is_some()
            }
            Step::Data(_) => self.memory.news() == self.expected,
            Step::Over => true,
        };
        if !is_good {
            return self.lose(Trouble::Unexpected);
        }
        self.memory.keep();
        if self.memory.is_full() {
            return;
        }
        (self.tries, self.lost) = (0, 0);
        match self.step {
            Step::Version => self.step = Step::FreeMemory,
            Step::FreeMemory => self.step = Step::KeySettings,
            Step::KeySettings => self.start_versions(),
            Step::KeyVersion(key) if key + 1 < self.key_count() => self.step = Step::KeyVersion(key + 1),
            Step::KeyVersion(_) => self.after_versions(),
            Step::Applications => self.next_application(),
            Step::Files => self.next_file(0),
            Step::FileSettings(at) => self.start_data(at),
            Step::Data(at) => {
                let total = self.file().map_or(0, |file| file.size());
                if self.memory.open().len() as u32 >= total {
                    self.next_file(at + 1);
                }
            }
            Step::Over => {}
        }
    }

    /// Goes on without the answer.
    fn leave_out(&mut self, reason: Reason) {
        self.tries = 0;
        self.put_gap(reason);
        match self.step {
            Step::Version => self.failed = Some(Trouble::OtherKind),
            Step::FreeMemory => self.step = Step::KeySettings,
            _ if !self.is_open && reason != Reason::Lost => self.next_application(),
            // The main key has a version even when the rest is locked.
            Step::KeySettings if self.application.is_none() => self.start_versions(),
            Step::KeySettings | Step::Files => self.next_application(),
            Step::KeyVersion(_) => self.after_versions(),
            Step::FileSettings(at) | Step::Data(at) => self.next_file(at + 1),
            Step::Applications | Step::Over => self.step = Step::Over,
        }
    }

    fn lose(&mut self, trouble: Trouble) {
        self.memory.undo();
        (self.has_more, self.wakes) = (false, true);
        self.tries += 1;
        if self.tries < TRIES {
            return;
        }
        self.lost += 1;
        if self.step == Step::Version || self.lost == MOST_LOST {
            self.failed = Some(trouble);
        } else {
            self.leave_out(Reason::Lost);
        }
    }

    /// Asks for the next piece of a file, and says how much that is.
    fn ask_for_data(&self, command: &mut Message) -> usize {
        let Some(file) = self.file() else { return 0 };
        let have = self.memory.open().len() as u32;
        command.extend(&[file.command() as u8, file.id()]);
        let mut push = |number: u32| command.extend(&number.to_le_bytes()[..3]);
        match file.kind() {
            FileKind::Value(_) => file.size() as usize,
            FileKind::Linear(Records { size, count, .. }) | FileKind::Cyclic(Records { size, count, .. }) => {
                // The card counts from the newest one back, and sends those that were asked for with the oldest first.
                let left = count - have / size;
                let now = (PIECE / size).clamp(1, left);
                push(left - now);
                push(now);
                (now * size) as usize
            }
            _ => {
                let now = (file.size() - have).min(PIECE);
                push(have);
                push(now);
                now as usize
            }
        }
    }
}

/// Whether a list has only whole numbers, and each of them once.
fn are_different<const SIZE: usize>(list: &[u8]) -> bool {
    let (numbers, rest) = list.as_chunks::<SIZE>();
    rest.is_empty() && numbers.iter().enumerate().all(|(at, number)| !numbers[..at].contains(number))
}

impl Talk for Reading<'_> {
    fn chosen(&mut self, _: Introduced<'_>) {
        self.is_open = self.application.is_none();
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        if let Some(trouble) = self.failed {
            return Next::Fail(trouble);
        }
        if self.step == Step::Over || self.memory.is_full() || self.memory.is_closed() {
            return Next::Over;
        }
        if core::mem::take(&mut self.wakes) {
            return Next::Wake { turns_off: true };
        }
        if self.has_more {
            command.push(Status::MORE.0);
            return Next::Send;
        }
        let asks = if self.is_open { self.wanted() } else { Command::Open };
        if self.is_open && matches!(self.step, Step::Data(_)) {
            self.expected = self.ask_for_data(command);
            return Next::Send;
        }
        command.push(asks as u8);
        match (asks, self.step) {
            (Command::Open, _) => command.extend(&self.application_id().unwrap_or_default()),
            (_, Step::KeyVersion(key)) => command.push(key),
            (_, Step::FileSettings(_)) => command.push(self.file_id().unwrap_or_default()),
            _ => {}
        }
        let kind = match asks {
            Command::Version => Kind::Version,
            Command::FreeMemory => Kind::FreeMemory,
            Command::KeySettings => Kind::KeySettings,
            Command::Applications => Kind::ApplicationIds,
            Command::Files => Kind::FileIds,
            Command::FileSettings => Kind::File,
            // The versions grow in the entry that is already there.
            _ => return Next::Send,
        };
        self.memory.begin(kind);
        Next::Send
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        let (status, data) = match answer {
            Ok([status, data @ ..]) => (Status(*status), data),
            Ok([]) => return self.lose(Trouble::Unexpected),
            Err(trouble) => return self.lose(trouble),
        };
        self.has_more = false;
        match status {
            Status::DONE if !self.is_open => self.is_open = true,
            Status::DONE => {
                self.memory.add(data);
                self.learn();
            }
            // One that promises more and more without giving any would never end.
            Status::MORE if self.is_open && !data.is_empty() => {
                self.memory.add(data);
                self.has_more = true;
            }
            Status::MORE => self.lose(Trouble::Unexpected),
            _ => {
                self.memory.undo();
                self.leave_out(Reason::Refused(status));
            }
        }
    }
}
