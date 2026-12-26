// SPDX-License-Identifier: GPL-3.0-only

//! The letters of u8g2, which its program `bdfconv` writes as a text in C.

use std::{fmt, iter::Peekable, slice::Iter};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoFont {
    /// Nothing in the file starts a font.
    NotThere,
    /// Something at this line is no text of C.
    Line(usize),
}

impl fmt::Display for NoFont {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotThere => write!(f, "there is no U8G2_FONT_SECTION in it"),
            Self::Line(line) => write!(f, "line {line} is no part of a font in C"),
        }
    }
}

/// The bytes of the first font of a `.c` file.
pub fn of_c(code: &[u8]) -> Result<Vec<u8>, NoFont> {
    const START: &[u8] = b"U8G2_FONT_SECTION";
    let at = code.windows(START.len()).position(|word| word == START).ok_or(NoFont::NotThere)?;
    let start = code[at..].iter().position(|byte| *byte == b'=').map(|equals| at + equals + 1);
    let mut rest = Code { bytes: code[start.ok_or(NoFont::NotThere)?..].iter().peekable() };
    let mut font = Vec::new();
    let mut has_text = false;
    // Several texts one after the other are one, up to the end of the line of code.
    let read = loop {
        match rest.bytes.next() {
            Some(b'"') => {
                has_text = true;
                if rest.text(&mut font).is_none() {
                    break false;
                }
            }
            Some(b';') => break has_text,
            Some(b'/') => {
                if rest.comment().is_none() {
                    break false;
                }
            }
            Some(byte) if byte.is_ascii_whitespace() => {}
            Some(_) | None => break false,
        }
    };
    if !read {
        let read = code.len() - rest.bytes.len();
        let before = code[..read].strip_suffix(b"\n").unwrap_or(&code[..read]);
        return Err(NoFont::Line(1 + before.iter().filter(|byte| **byte == b'\n').count()));
    }
    // Every text in C has it at its end.
    font.push(0);
    Ok(font)
}

struct Code<'a> {
    bytes: Peekable<Iter<'a, u8>>,
}

impl Code<'_> {
    /// A text up to its end. None when it has none, or has what cannot be a byte.
    fn text(&mut self, to: &mut Vec<u8>) -> Option<()> {
        loop {
            match *self.bytes.next()? {
                b'"' => return Some(()),
                b'\n' => return None,
                b'\\' => to.extend(self.escaped()?),
                byte => to.push(byte),
            }
        }
    }

    /// What comes after a backslash. A line that goes on in the next one gives nothing.
    fn escaped(&mut self) -> Option<Option<u8>> {
        let byte = match *self.bytes.next()? {
            first @ b'0'..=b'7' => {
                let mut number = u32::from(first - b'0');
                for _ in 0..2 {
                    let Some(digit) = self.digit(8) else { break };
                    number = number * 8 + digit;
                }
                u8::try_from(number).ok()?
            }
            b'x' => {
                let mut number = u8::try_from(self.digit(16)?).ok()?;
                while let Some(digit) = self.digit(16) {
                    number = u8::try_from(u32::from(number) * 16 + digit).ok()?;
                }
                number
            }
            b'a' => 7,
            b'b' => 8,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 11,
            b'f' => 12,
            b'r' => b'\r',
            other @ (b'"' | b'\\' | b'\'' | b'?') => other,
            b'\r' => return (*self.bytes.next()? == b'\n').then_some(None),
            b'\n' => return Some(None),
            _ => return None,
        };
        Some(Some(byte))
    }

    fn digit(&mut self, base: u32) -> Option<u32> {
        let digit = char::from(**self.bytes.peek()?).to_digit(base)?;
        self.bytes.next();
        Some(digit)
    }

    /// The rest of a comment, after its first letter.
    fn comment(&mut self) -> Option<()> {
        let is_long = match self.bytes.next()? {
            b'*' => true,
            b'/' => false,
            _ => return None,
        };
        loop {
            match self.bytes.next()? {
                b'\n' if !is_long => return Some(()),
                b'*' if is_long && self.bytes.next_if(|byte| **byte == b'/').is_some() => return Some(()),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_in_c_is_read_as_a_compiler_does() {
        let font = |text: &str| of_c(format!("/* = */\nuint8_t it[] U8G2_FONT_SECTION(\"it\") =\n{text}").as_bytes());
        let text = "  \"a\\1018\\x7F\" // a \"comment\"\n  \"\\\\\\\"\\0\" /* ; */ ;";
        assert_eq!(font(text), Ok(b"aA8\x7F\\\"\0\0".to_vec()));
        assert_eq!(font("\"a\"\n\"\\400\";"), Err(NoFont::Line(4)));
        assert_eq!(font("\"a\"\n\"b;\n"), Err(NoFont::Line(4)));
        assert_eq!(of_c(b"int main() {}"), Err(NoFont::NotThere));
    }
}
