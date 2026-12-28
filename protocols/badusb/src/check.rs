// SPDX-License-Identifier: GPL-3.0-only

use crate::command::{Command, Parsed, Way, is_space};
use crate::hands::Pose;
use crate::reader::{Piece, Reader};
use crate::run::Delays;
use crate::{Doubt, Identity, Layout, Place, Problem, Trouble};
use oxiflipper_stays::Stays;

/// Reads a script from its start to its end without running it.
pub struct Check<'a> {
    layout: &'a Layout,
    reader: Reader,
    held: Pose,
    has_command: bool,
    /// What `REPEAT` repeats.
    last: Option<Command>,
    identity: Option<Identity>,
    can_finish: bool,
    text: TextCheck,
    delays: Delays,
    length: Length,
    awaits_person: bool,
    /// How long the command takes that `REPEAT` repeats.
    last_length: Length,
}

/// How long a script takes: all that it waits, and how many keys go down and up. How long one of those takes is for who
/// has the computer to know. A script that asks the person for a key waits for that too, and this does not have it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Length {
    pub waits_ms: u64,
    pub strokes: u64,
}

impl Length {
    const fn wait(milliseconds: u32) -> Self {
        Self { waits_ms: milliseconds as u64, strokes: 0 }
    }

    fn add(&mut self, other: Self, times: u32) {
        self.waits_ms = self.waits_ms.saturating_add(other.waits_ms.saturating_mul(times.into()));
        self.strokes = self.strokes.saturating_add(other.strokes.saturating_mul(times.into()));
    }
}

/// The text that is being read, and the first letter of it that cannot be typed.
#[derive(Clone, Copy)]
struct TextCheck {
    way: Way,
    place: Place,
    lost: Option<char>,
    ends_with_space: bool,
    /// How many of the spaces read last have a key. They are only typed when something follows.
    spaces: u64,
    /// Around each letter.
    delay: u32,
    /// The same when it is typed again, because `STRING_DELAY` is only for the first time.
    delay_again: u32,
    then_enter: bool,
}

impl TextCheck {
    const fn new(place: Place, way: Way) -> Self {
        Self { way, place, lost: None, ends_with_space: false, spaces: 0, delay: 0, delay_again: 0, then_enter: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Summary {
    /// Zero for a file that is empty. Momentum calls that an error, and a [`crate::Run`] of it is over at once.
    pub lines: u32,
    /// Who the device should say it is. It has to be so before the computer sees the device, so a script does not do this
    /// by itself when it runs.
    pub identity: Option<Identity>,
    /// Whether there is no [`Trouble::Fault`].
    pub can_finish: bool,
    pub length: Length,
    /// Whether it waits for a key of the person somewhere, so that nobody knows how long it takes.
    pub awaits_person: bool,
}

impl<'a> Check<'a> {
    pub fn new(layout: &'a Layout) -> Self {
        Self {
            layout,
            reader: Reader::new(),
            held: Pose::default(),
            has_command: false,
            last: None,
            identity: None,
            can_finish: true,
            text: TextCheck::new(Place { line: 1, offset: 0 }, Way::Keys),
            delays: Delays::default(),
            length: Length::default(),
            awaits_person: false,
            last_length: Length::default(),
        }
    }

    /// Takes the next part of the file, of any length.
    pub fn read(&mut self, part: &[u8], mut found: impl FnMut(Problem)) {
        for byte in part {
            if let Some(piece) = self.reader.push(*byte, self.layout) {
                self.take(piece, &mut found);
            }
        }
    }

    /// Call it when the file has no more.
    pub fn finish(mut self, mut found: impl FnMut(Problem)) -> Summary {
        let lines = self.reader.lines();
        if let Some(piece) = self.reader.finish(self.layout) {
            self.take(piece, &mut found);
        }
        let Self { identity, can_finish, length, awaits_person, .. } = self;
        Summary { lines, identity, can_finish, length, awaits_person }
    }

    fn take(&mut self, piece: Piece, found: &mut impl FnMut(Problem)) {
        match piece {
            Piece::Byte(byte) => {
                self.text.ends_with_space = is_space(char::from(byte));
                let can_type = self.can_type(byte);
                self.text.spaces += u64::from(can_type);
                if !self.text.ends_with_space {
                    let strokes = core::mem::take(&mut self.text.spaces);
                    self.types(strokes, strokes);
                }
                if self.text.lost.is_none() && byte.is_ascii() && !can_type {
                    self.text.lost = Some(char::from(byte));
                }
            }
            Piece::TextEnd(other) => {
                let lost = self.text.lost.or(other).map(Doubt::NotTyped);
                let spaces = self.text.ends_with_space.then_some(Doubt::SpacesAtEnd);
                for doubt in lost.into_iter().chain(spaces) {
                    found(Problem { place: self.text.place, what: Trouble::Doubt(doubt) });
                }
                let enter = u64::from(self.text.then_enter);
                self.types(1 + enter, enter);
            }
            Piece::Command(place, parsed) => {
                if let Ok(Parsed { command: Command::Text(text), .. }) = parsed {
                    self.text = TextCheck::new(place, text.way);
                    self.text.then_enter = text.then_enter;
                    if text.way == Way::Keys {
                        self.text.delay = self.delays.next_text.take().unwrap_or(self.delays.text);
                        self.text.delay_again = self.delays.text;
                    }
                }
                let mut tell = |what| found(Problem { place, what });
                let done = parsed.and_then(|parsed| {
                    parsed.doubt.into_iter().for_each(|doubt| tell(Trouble::Doubt(doubt)));
                    // Once stands for any number of times, because to hold or let go of the same again changes nothing.
                    let does = match (parsed.command, self.last) {
                        (Command::Repeat(1..), Some(last)) => last,
                        (command, _) => command,
                    };
                    self.held.after(&does).map(|(held, doubt)| (parsed.command, held, doubt))
                });
                match done {
                    Ok((command, held, doubt)) => {
                        self.held = held;
                        self.time(command);
                        doubt.or(self.note(command)).into_iter().for_each(|doubt| tell(Trouble::Doubt(doubt)));
                        self.has_command |= command != Command::Nothing;
                    }
                    Err(fault) => {
                        self.can_finish = false;
                        self.has_command = true;
                        tell(Trouble::Fault(fault));
                    }
                }
            }
        }
    }

    /// What was read last takes so long, and once more each time that it is repeated.
    fn takes(&mut self, length: Length) {
        self.length.add(length, 1);
        self.last_length.add(length, 1);
    }

    /// A part of a text, with how many times it waits.
    fn types(&mut self, waits: u64, strokes: u64) {
        let length = |delay: u32| Length { waits_ms: waits.saturating_mul(delay.into()), strokes };
        self.length.add(length(self.text.delay), 1);
        self.last_length.add(length(self.text.delay_again), 1);
    }

    fn time(&mut self, command: Command) {
        let before = Length::wait(self.delays.command);
        self.length.add(before, 1);
        match command {
            Command::Nothing | Command::Identity(_) => return,
            Command::Repeat(times) => {
                self.length.add(before, times);
                return self.length.add(self.last_length, times);
            }
            _ => self.last_length = Length::default(),
        }
        match command {
            Command::Delay(time) => self.takes(Length::wait(time)),
            Command::DefaultDelay(time) => self.delays.command = time,
            Command::TextDelay(time) => self.delays.next_text = Some(time),
            Command::DefaultTextDelay(time) => self.delays.text = time,
            // Its letters come next.
            Command::Text(_) => {}
            Command::WaitForButton => self.awaits_person = true,
            _ => self.takes(Length { waits_ms: 0, strokes: 1 }),
        }
    }

    fn can_type(&self, letter: u8) -> bool {
        match self.text.way {
            Way::Keys => self.layout.stroke(char::from(letter)).is_some(),
            Way::Codes => matches!(letter, b' '..=b'~'),
        }
    }

    fn note(&mut self, command: Command) -> Option<Doubt> {
        match command {
            Command::Nothing => {}
            Command::Identity(_) if self.has_command => return Some(Doubt::IdentityTooLate),
            Command::Identity(identity) => self.identity = Some(identity),
            Command::Repeat(_) => return self.last.is_none().then_some(Doubt::NothingToRepeat),
            command => self.last = Some(command),
        }
        None
    }
}
