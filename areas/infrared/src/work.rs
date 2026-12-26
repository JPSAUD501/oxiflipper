// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and the part of it that needs no hardware.

use oxiflipper_ui::Stays;
use oxiflipper_design::{Line, Text};
use oxiflipper_files::{Header, Place, Reader};
use oxiflipper_infrared::{File, KINDS, name};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::Needs;

use crate::Heard;

/// The longest name of a button that a program can ask for, in bytes.
pub(crate) const NAME: usize = 32;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Work {
    /// Finds the keys of a remote, and gives each one as [`Found::Key`]. See [`Opening`].
    Open { path: Line },
    /// Listens with a [`Hearing`](crate::Hearing), and gives what it says, also when the same signal comes again.
    Learn,
    /// It says after each time how many there were.
    Send { what: What, how: How },
}

/// A signal, and where it is.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum What {
    Saved {
        path: Line,
        place: Place,
    },
    /// The first one with this name. Without a name it is the only one there.
    Named {
        path: Line,
        name: Text<NAME>,
    },
    /// [`Held`](crate::Held) has it.
    Learned(Heard),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum How {
    /// For as long as the key is down, and at least once.
    Held,
    Times(u32),
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Open { .. } => Effect::Reads,
            Self::Learn => Effect::Listens,
            Self::Send { .. } => Effect::Sends,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Learn | Self::Send { .. } => Needs::INFRARED,
            Self::Open { .. } => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Open { .. } => "infrared.open",
            Self::Learn => "infrared.learn",
            Self::Send { .. } => "infrared.send",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the name in")]
pub enum Found {
    Key {
        name: Line,
        place: Place,
    },
    Heard(Heard),
    /// It had more lengths than any signal may have, as when somebody holds the button.
    TooLong,
    /// There is no room for another one that no protocol knows.
    Full,
}

/// Goes through the file of a remote, in pieces of any size.
#[derive(Debug)]
pub struct Opening {
    reader: Reader,
    header: Header<File>,
}

impl Default for Opening {
    fn default() -> Self {
        Self { reader: Reader::new(), header: Header::new(KINDS) }
    }
}

impl Opening {
    /// Takes from the start of `text` up to the next key. When there is none, it took everything and waits for more.
    ///
    /// The file of a library is not a remote, because the same key is there many times.
    pub fn read(&mut self, text: &mut &[u8]) -> Result<Option<Found>, ProblemCode> {
        while let Some(part) = self.reader.next(text) {
            match self.header.read(&part) {
                Err(_) => return Err(ProblemCode::Unsupported),
                Ok(Some((File::Library, _))) => return Err(ProblemCode::Unsupported),
                Ok(_) => {}
            }
            if self.header.missing().is_none()
                && let Some(name) = name(&part)
            {
                return Ok(Some(Found::Key { name: Line::of(name), place: part.place }));
            }
        }
        Ok(None)
    }

    /// The file is over. It has to have said what it is.
    pub fn finish(&mut self) -> Result<(), ProblemCode> {
        if let Some(part) = self.reader.finish() {
            self.header.read(&part).map_err(|_| ProblemCode::Unsupported)?;
        }
        self.header.missing().map_or(Ok(()), |_| Err(ProblemCode::Unsupported))
    }
}
