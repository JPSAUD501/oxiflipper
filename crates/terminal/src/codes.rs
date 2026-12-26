// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

/// What a program tells the terminal to do. Rows and columns are counted from 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Code {
    /// Ends the colors, and what [`Bold`](Self::Bold) and the like began.
    Plain,
    Bold,
    Faint,
    /// The color of the letters and the one behind them change places.
    Inverted,
    Text(Color),
    Behind(Color),
    Up(u16),
    Down(u16),
    Right(u16),
    Left(u16),
    /// So many rows down, to the first column.
    LinesDown(u16),
    LinesUp(u16),
    Column(u16),
    Place {
        row: u16,
        column: u16,
    },
    EraseScreen(Part),
    EraseLine(Part),
    /// The rows that went out of the screen.
    EraseHistory,
    /// Whether new letters push away those after them, or take their place.
    Inserting(bool),
}

/// All but the last look as the person chose for their terminal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
    BrightBlack,
    BrightRed,
    BrightGreen,
    BrightYellow,
    BrightBlue,
    BrightMagenta,
    BrightCyan,
    BrightWhite,
    /// Red, green and blue. Not every terminal has them all.
    Exact(u8, u8, u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// From the cursor to the end.
    After,
    /// From the start to the cursor.
    Before,
    All,
}

impl Color {
    /// The one of the Flipper.
    pub const ORANGE: Self = Self::Exact(255, 130, 0);

    fn write(self, f: &mut fmt::Formatter<'_>, first: u8) -> fmt::Result {
        const BRIGHT: u8 = 60;
        let number = match self {
            Self::Black => 0,
            Self::Red => 1,
            Self::Green => 2,
            Self::Yellow => 3,
            Self::Blue => 4,
            Self::Magenta => 5,
            Self::Cyan => 6,
            Self::White => 7,
            Self::BrightBlack => BRIGHT,
            Self::BrightRed => BRIGHT + 1,
            Self::BrightGreen => BRIGHT + 2,
            Self::BrightYellow => BRIGHT + 3,
            Self::BrightBlue => BRIGHT + 4,
            Self::BrightMagenta => BRIGHT + 5,
            Self::BrightCyan => BRIGHT + 6,
            Self::BrightWhite => BRIGHT + 7,
            Self::Exact(red, green, blue) => return write!(f, "\x1b[{};2;{red};{green};{blue}m", first + 8),
        };
        write!(f, "\x1b[{}m", first + number)
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Plain => f.write_str("\x1b[0m"),
            Self::Bold => f.write_str("\x1b[1m"),
            Self::Faint => f.write_str("\x1b[2m"),
            Self::Inverted => f.write_str("\x1b[7m"),
            Self::Text(color) => color.write(f, 30),
            Self::Behind(color) => color.write(f, 40),
            Self::Up(rows) => write!(f, "\x1b[{rows}A"),
            Self::Down(rows) => write!(f, "\x1b[{rows}B"),
            Self::Right(columns) => write!(f, "\x1b[{columns}C"),
            Self::Left(columns) => write!(f, "\x1b[{columns}D"),
            Self::LinesDown(rows) => write!(f, "\x1b[{rows}E"),
            Self::LinesUp(rows) => write!(f, "\x1b[{rows}F"),
            Self::Column(column) => write!(f, "\x1b[{column}G"),
            Self::Place { row, column } => write!(f, "\x1b[{row};{column}H"),
            Self::EraseScreen(part) => write!(f, "\x1b[{}J", part.number()),
            Self::EraseLine(part) => write!(f, "\x1b[{}K", part.number()),
            Self::EraseHistory => f.write_str("\x1b[3J"),
            Self::Inserting(true) => f.write_str("\x1b[4h"),
            Self::Inserting(false) => f.write_str("\x1b[4l"),
        }
    }
}

impl Part {
    const fn number(self) -> u8 {
        match self {
            Self::After => 0,
            Self::Before => 1,
            Self::All => 2,
        }
    }
}
