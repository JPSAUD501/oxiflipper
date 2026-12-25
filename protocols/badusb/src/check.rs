// SPDX-License-Identifier: GPL-3.0-only

use crate::command::{Command, Parsed, Way, is_space};
use crate::hands::Pose;
use crate::reader::{Piece, Reader};
use crate::{Doubt, Identity, Layout, Place, Problem, Trouble};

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
}

/// The text that is being read, and the first letter of it that cannot be typed.
#[derive(Clone, Copy)]
struct TextCheck {
    way: Way,
    place: Place,
    lost: Option<char>,
    ends_with_space: bool,
}

impl TextCheck {
    const fn new(place: Place, way: Way) -> Self {
        Self { way, place, lost: None, ends_with_space: false }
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
        Summary { lines, identity: self.identity, can_finish: self.can_finish }
    }

    fn take(&mut self, piece: Piece, found: &mut impl FnMut(Problem)) {
        match piece {
            Piece::Byte(byte) => {
                self.text.ends_with_space = is_space(char::from(byte));
                if self.text.lost.is_none() && byte.is_ascii() && !self.can_type(byte) {
                    self.text.lost = Some(char::from(byte));
                }
            }
            Piece::TextEnd(other) => {
                let lost = self.text.lost.or(other).map(Doubt::NotTyped);
                let spaces = self.text.ends_with_space.then_some(Doubt::SpacesAtEnd);
                for doubt in lost.into_iter().chain(spaces) {
                    found(Problem { place: self.text.place, what: Trouble::Doubt(doubt) });
                }
            }
            Piece::Command(place, parsed) => {
                if let Ok(Parsed { command: Command::Text(text), .. }) = parsed {
                    self.text = TextCheck::new(place, text.way);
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
