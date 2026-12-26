// SPDX-License-Identifier: GPL-3.0-only

//! The rows of dots that an ESP32-CAM sends, and the letters that it obeys.
//!
//! A row is `Y`, `:`, its number, and 16 bytes with 128 dots, the first in the highest bit. A set bit is a dot of the
//! display, which is dark. The board sends the rows over and over and does not say when a picture is whole.

use crate::{Settings, Way};

/// How many dots a row has.
pub const WIDTH: usize = 128;
/// How many bytes they take.
pub const BYTES: usize = WIDTH / 8;

/// How long a board of Camera Suite needs after each letter, in milliseconds.
const PAUSE: u16 = 50;

/// One row of a picture, as it came.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Row {
    pub number: u8,
    pub dots: [u8; BYTES],
}

/// Finds the rows in what comes from the board.
#[derive(Clone, Debug, Default)]
pub struct Rows {
    at: At,
}

#[derive(Clone, Debug, Default)]
enum At {
    #[default]
    Start,
    Colon,
    Number,
    Dots {
        row: Row,
        count: usize,
    },
}

impl Rows {
    pub const fn new() -> Self {
        Self { at: At::Start }
    }

    /// Takes the next byte, and gives the row that it ends.
    pub fn feed(&mut self, byte: u8) -> Option<Row> {
        match &mut self.at {
            // What should have been the colon may be the start of the next row.
            At::Start | At::Colon if byte == b'Y' => self.at = At::Colon,
            At::Colon if byte == b':' => self.at = At::Number,
            At::Start | At::Colon => self.at = At::Start,
            At::Number => self.at = At::Dots { row: Row { number: byte, dots: [0; BYTES] }, count: 0 },
            At::Dots { row, count } => {
                if let Some(place) = row.dots.get_mut(*count) {
                    *place = byte;
                }
                *count += 1;
                if *count == BYTES {
                    let row = *row;
                    self.at = At::Start;
                    return Some(row);
                }
            }
        }
        None
    }
}

/// How the picture of Camera Suite is turned before it is shown. The values are those of its file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Orientation {
    #[default]
    Upright = 0,
    Quarter = 1,
    Half = 2,
    ThreeQuarters = 3,
}

impl Orientation {
    pub const ALL: [Self; 4] = [Self::Upright, Self::Quarter, Self::Half, Self::ThreeQuarters];

    pub const fn degrees(self) -> u16 {
        90 * self as u16
    }
}

/// The last row that came for each place. A Mayhem board sends 64 of them, and one of Camera Suite 128.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picture<const ROWS: usize> {
    rows: [[u8; BYTES]; ROWS],
}

impl<const ROWS: usize> Default for Picture<ROWS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const ROWS: usize> Picture<ROWS> {
    /// With no dot in it.
    pub const fn new() -> Self {
        Self { rows: [[0; BYTES]; ROWS] }
    }

    /// Puts a row in its place. It is false, and nothing changes, for a row that the picture does not have, which is how a
    /// byte that was lost on the line looks.
    pub fn put(&mut self, row: &Row) -> bool {
        let place = self.rows.get_mut(usize::from(row.number));
        place.map(|place| *place = row.dots).is_some()
    }

    /// Whether there is a dark dot. There is none outside of the picture.
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        let byte = self.rows.get(y).and_then(|row| row.get(x / 8));
        byte.is_some_and(|byte| byte & (0x80 >> (x % 8)) != 0)
    }
}

impl Picture<WIDTH> {
    /// Whether the display has a dark dot there when the picture is turned like this. Of the 128 rows it has room for the 64
    /// in the middle, and the board sends them from the bottom.
    pub fn is_shown_dark(&self, orientation: Orientation, x: usize, y: usize) -> bool {
        const LAST: usize = WIDTH - 1;
        if x > LAST || y >= 64 {
            return false;
        }
        let y = 95 - y;
        match orientation {
            Orientation::Upright => self.is_dark(x, y),
            Orientation::Quarter => self.is_dark(LAST - y, x),
            Orientation::Half => self.is_dark(LAST - x, LAST - y),
            Orientation::ThreeQuarters => self.is_dark(y, LAST - x),
        }
    }
}

/// What a camera is told, in one byte.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    /// Camera Suite: to send the picture.
    Stream,
    /// Camera Suite: to stop.
    Stop,
    /// Camera Suite: whether the grey is dithered at all.
    Dithering(bool),
    /// Camera Suite: how it is.
    Way(Way),
    /// Camera Suite: light as dark.
    Inverted(bool),
    /// Camera Suite: the strong light beside the lens. It stays on until it is told to go off.
    Flash(bool),
    /// Camera Suite: a photo in colors on the card of the board. Momentum's app has it and does not send it yet.
    Photo,
    /// Both kinds of board know the contrast.
    MoreContrast,
    LessContrast,
    /// Mayhem: the board got a Left. What it does for it is up to its firmware.
    Left,
    /// Mayhem: the board got a Right.
    Right,
}

impl Command {
    pub const fn byte(self) -> u8 {
        match self {
            Self::Stream => b'S',
            Self::Stop => b's',
            Self::Dithering(true) => b'D',
            Self::Dithering(false) => b'd',
            Self::Way(way) => way as u8,
            Self::Inverted(true) => b'I',
            Self::Inverted(false) => b'i',
            Self::Flash(true) => b'F',
            Self::Flash(false) => b'f',
            Self::Photo => b'P',
            Self::MoreContrast => b'C',
            Self::LessContrast => b'c',
            Self::Left => b'<',
            Self::Right => b'>',
        }
    }
}

/// What the camera of a Mayhem board does after it starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// It sends the picture.
    Camera,
    /// It shows the picture to whoever joins its Wi-Fi, and says as text how to.
    Nanny,
    /// It says as text what a QR code says.
    Code,
    /// It says as text when something moves, with an [`ALARM`](crate::ALARM).
    Motion,
    /// It flashes the lines of text that it is sent in Morse code, as one of [`MESSAGES`](crate::MESSAGES).
    Morse,
}

impl Mode {
    pub const fn byte(self) -> u8 {
        match self {
            Self::Camera => b'c',
            Self::Nanny => b'n',
            Self::Code => b'q',
            Self::Motion => b'm',
            Self::Morse => b'.',
        }
    }
}

/// What to do to bring a board to work, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// Both the 3.3 V and the 5 V of the header.
    Power(bool),
    Send(u8),
    /// Milliseconds.
    Wait(u16),
}

/// Starts a Mayhem board again, which is when it takes a mode. The letter goes twice, for a board that is slow to start.
pub const fn start(mode: Mode) -> [Step; 8] {
    let letter = Step::Send(mode.byte());
    [
        Step::Power(false),
        Step::Wait(200),
        Step::Power(true),
        Step::Wait(500),
        letter,
        Step::Wait(500),
        letter,
        Step::Wait(1),
    ]
}

/// Asks a board of Camera Suite for its picture, in the way that the person chose. It starts dithered and not inverted.
pub const fn wake(settings: &Settings) -> [Step; 8] {
    let pause = Step::Wait(PAUSE);
    [
        Step::Send(Command::Stream.byte()),
        pause,
        Step::Send(Command::Way(settings.way).byte()),
        pause,
        Step::Send(Command::Inverted(false).byte()),
        pause,
        Step::Send(Command::Flash(settings.flash).byte()),
        pause,
    ]
}
