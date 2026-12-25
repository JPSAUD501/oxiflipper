// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Display, Write};

use oxiflipper_files::Decimal;

/// A value to send. It is written as JSON, on one line, and a text in it can have any letter: a quote in a message or in a
/// password does not end it.
#[derive(Clone, Copy)]
pub enum Json<'a> {
    Text(&'a dyn Display),
    Number(i64),
    /// With this many digits after the point, up to six.
    Decimal(Decimal, u8),
    Switch(bool),
    Object(&'a [(&'a str, Json<'a>)]),
    List(&'a [Json<'a>]),
    /// JSON that a person wrote. [`Board::ask`](crate::Board::ask) refuses what is none.
    Written(&'a str),
}

impl Json<'_> {
    pub const NOTHING: Self = Self::Object(&[]);

    pub(crate) fn is_object(&self) -> bool {
        match self {
            Self::Object(_) => true,
            Self::Written(text) => text.trim_start().starts_with('{'),
            _ => false,
        }
    }
}

impl Display for Json<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => quoted(text, f),
            Self::Number(number) => write!(f, "{number}"),
            Self::Decimal(number, digits) => decimal(*number, *digits, f),
            Self::Switch(is_on) => write!(f, "{is_on}"),
            Self::Object(fields) => {
                f.write_char('{')?;
                for (at, (key, value)) in fields.iter().enumerate() {
                    f.write_str(if at == 0 { "" } else { "," })?;
                    quoted(key, f)?;
                    write!(f, ":{value}")?;
                }
                f.write_char('}')
            }
            Self::List(values) => {
                f.write_char('[')?;
                for (at, value) in values.iter().enumerate() {
                    write!(f, "{}{value}", if at == 0 { "" } else { "," })?;
                }
                f.write_char(']')
            }
            // Between two values the end of a line is as good as a space, and inside a text it may not be. The board would
            // take what follows it for another command.
            Self::Written(text) => {
                text.chars().try_for_each(|letter| f.write_char(if letter.is_control() { ' ' } else { letter }))
            }
        }
    }
}

fn quoted(text: impl Display, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_char('"')?;
    write!(Escape(f), "{text}")?;
    f.write_char('"')
}

fn decimal(Decimal(millionths): Decimal, digits: u8, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let digits = digits.min(6);
    let one = 10u64.pow(u32::from(digits));
    let unit = 1_000_000 / one;
    let number = (millionths.unsigned_abs() + unit / 2) / unit;
    let sign = if millionths < 0 && number > 0 { "-" } else { "" };
    write!(f, "{sign}{}", number / one)?;
    if digits == 0 { Ok(()) } else { write!(f, ".{:0width$}", number % one, width = usize::from(digits)) }
}

struct Escape<'a, 'b>(&'a mut fmt::Formatter<'b>);

impl Write for Escape<'_, '_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.chars().try_for_each(|letter| match letter {
            '"' | '\\' => write!(self.0, "\\{letter}"),
            '\n' => self.0.write_str("\\n"),
            letter if letter.is_ascii_control() => write!(self.0, "\\u{:04x}", u32::from(letter)),
            letter => self.0.write_char(letter),
        })
    }
}

/// A word inside an address, such as what a person looks for. A space, `&` or `/` in it does not change the address.
pub struct Encoded<T>(pub T);

impl<T: Display> Display for Encoded<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(Percent(f), "{}", self.0)
    }
}

struct Percent<'a, 'b>(&'a mut fmt::Formatter<'b>);

impl Write for Percent<'_, '_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.bytes().try_for_each(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => self.0.write_char(char::from(byte)),
            _ => write!(self.0, "%{byte:02X}"),
        })
    }
}
