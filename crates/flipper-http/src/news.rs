// SPDX-License-Identifier: GPL-3.0-only

use crate::Outside;

/// What came of what was asked, or by itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum News<'a> {
    /// The server answered, and this is how. A page that is not there is an answer too, so look at [`Answer::is_good`].
    Answer(Answer),
    /// The next bytes of the answer. They are given once, and whoever writes a file only believes in it after
    /// [`Done::Whole`].
    Body(Outside<'a>),
    /// All that the board says to a question.
    Text(Outside<'a>),
    IsJoined(bool),
    /// A network nearby.
    Network(Outside<'a>),
    /// The socket is open, and [`Board::say`](crate::Board::say) sends a message.
    Opened,
    /// A message of the server through the socket.
    Message(Outside<'a>),
    /// The board joined this network by itself, as it does when it starts.
    Joined(Outside<'a>),
    /// It started and joined none.
    NotJoined(Fault),
    /// It is over, and another thing can be asked. Nothing comes after it.
    End(Result<Done, Fault>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Answer {
    /// Such as 200, or 404 for a page that is not there.
    pub status: u16,
    /// How many bytes come. Many servers do not say it.
    pub length: Option<u32>,
}

impl Answer {
    pub const fn is_good(&self) -> bool {
        matches!(self.status, 200..=299)
    }
}

/// How something ended well.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Done {
    /// What was asked for is done.
    Done,
    /// Every byte came that the server said would come.
    Whole,
    /// The board says that this was all, and the server did not say how long it is. The board also says so when the server
    /// was silent for two seconds, so the end may be missing.
    Unmeasured,
    /// The server answered with nothing.
    Empty,
    /// It was in a network before, and still is.
    AlreadyJoined,
    /// The network is kept, and the board does not say if it joined it.
    Kept,
}

/// What went wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// Nobody answers. The board is missing or has no FlipperHTTP, or the pins are others.
    NoBoard,
    /// The board is there and says nothing to this. It does not know it, or it still waits for the server.
    Unanswered,
    /// The answer stopped before its end. `missing` is how many bytes did not come, when the server said how many there are.
    Cut {
        missing: Option<u32>,
    },
    /// Bytes were lost between the board and the Flipper, or the server sent more than it said.
    Damaged,
    /// The board is in no network.
    NoNetwork,
    /// The network is not there, or has another password.
    NotJoined,
    /// The same, and the board keeps the network anyway. Version 2.1.4 does.
    KeptNotJoined,
    /// It worked, and the board could not keep it for the next time.
    NotKept,
    /// The board knows no network.
    NoneKept,
    /// The server is not there, or did not answer.
    NoServer,
    /// The answer does not fit in the memory of the board.
    BoardMemory,
    /// The board cannot read what it was told.
    NotUnderstood,
    /// This kind of board cannot do it.
    NotOnThisBoard,
    /// The bytes of the file came too late for the board.
    UploadLate,
    UploadFailed,
    /// The memory in which the board keeps its networks does not work.
    BoardStorage,
    /// The board says that something went wrong, in words that are not known here.
    Unknown,
}

impl Fault {
    /// Reads a line of the board. None is that it tells of nothing that went wrong. The versions have other words for the
    /// same, so only what they share is looked at.
    pub(crate) fn read(line: &[u8]) -> Option<Self> {
        const WORDS: [(&[u8], Fault); 24] = [
            (b"Unable to connect to the server", Fault::NoServer),
            (b"Not connected to Wi", Fault::NoNetwork),
            (b"Failed to connect to Wifi", Fault::NotJoined),
            (b"Failed to connect to WiFi", Fault::NotJoined),
            (b"Failed to connect to any WiFi", Fault::NotJoined),
            (b"WiFi settings saved but failed to connect", Fault::KeptNotJoined),
            (b"Connected to WiFi but failed to save", Fault::NotKept),
            (b"Failed to save settings", Fault::NotKept),
            (b"LED enabled but failed to save", Fault::NotKept),
            (b"LED disabled but failed to save", Fault::NotKept),
            (b"No settings saved yet", Fault::NoneKept),
            (b"No WiFi networks saved", Fault::NoneKept),
            (b"Failed to connect to server for upload", Fault::NoServer),
            (b"Failed to connect WebSocket", Fault::NoServer),
            (b"WebSocket connection failed", Fault::NoServer),
            (b"Not enough memory to ", Fault::BoardMemory),
            (b"Failed to parse JSON", Fault::NotUnderstood),
            (b"JSON does not contain", Fault::NotUnderstood),
            (b"streamBytes not implemented", Fault::NotOnThisBoard),
            (b"Upload timed out", Fault::UploadLate),
            (b"File upload failed", Fault::UploadFailed),
            (b"Storage initialization failed", Fault::BoardStorage),
            // The name of the method comes first in these two.
            (b" Request Failed", Fault::NoServer),
            (NOTHING_CAME, Fault::NoServer),
        ];
        let line = line.strip_prefix(b"[ERROR] ")?;
        let is_method = |word: &[u8]| word.iter().all(u8::is_ascii_uppercase);
        let known = WORDS.iter().find(|(words, _)| match words {
            [b' ', ..] => {
                line.windows(words.len()).position(|here| here == *words).is_some_and(|at| is_method(&line[..at]))
            }
            _ => line.starts_with(words),
        });
        Some(known.map_or(Self::Unknown, |(_, fault)| *fault))
    }
}

const NOTHING_CAME: &[u8] = b" request failed or returned empty data";

/// After the server answered, these words mean that its answer has nothing in it.
pub(crate) fn is_nothing(line: &[u8]) -> bool {
    line.starts_with(b"[ERROR] ") && line.windows(NOTHING_CAME.len()).any(|here| here == NOTHING_CAME)
}
