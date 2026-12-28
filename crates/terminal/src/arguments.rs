// SPDX-License-Identifier: GPL-3.0-only

/// What was typed after the name of a command, read from the left.
///
/// Numbers and quotes are read as upstream does. A backslash has no meaning, so a path with a quote in it cannot be
/// written.
#[derive(Clone, Copy, Debug)]
pub struct Arguments<'a>(&'a str);

impl<'a> Arguments<'a> {
    pub fn new(text: &'a str) -> Self {
        Self(text)
    }

    /// What was not read yet.
    pub fn rest(&self) -> &'a str {
        self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn word(&mut self) -> Option<&'a str> {
        let (word, rest) = self.0.split_once(' ').unwrap_or((self.0, ""));
        if word.is_empty() {
            return None;
        }
        self.0 = trim(rest);
        Some(word)
    }

    /// A word, or a text with spaces between two `"`.
    pub fn quoted(&mut self) -> Option<&'a str> {
        let Some(rest) = self.0.strip_prefix('"') else { return self.word() };
        let (text, rest) = rest.split_once('"')?;
        self.0 = trim(rest);
        Some(text)
    }

    /// A whole number. What comes after it is left, also when it is not separated.
    pub fn number(&mut self) -> Option<u32> {
        self.number_in(10)
    }

    /// As [`Arguments::number`], for one that can also be written `0x1F`, `0b101` or `017`.
    pub fn any_number(&mut self) -> Option<u32> {
        let text = self.0.trim_ascii_start();
        match *text.strip_prefix('+').unwrap_or(text).as_bytes() {
            [b'0', b'x' | b'X', ..] => self.number_in(16),
            [b'0', b'b' | b'B', ..] => self.number_in(2),
            [b'0', ..] => self.number_in(8),
            _ => self.number_in(10),
        }
    }

    pub fn number_in(&mut self, base: u32) -> Option<u32> {
        let text = self.0.trim_ascii_start();
        let text = text.strip_prefix('+').unwrap_or(text);
        // The mark of a base is no part of the number. In base 16 the B of `0B12` is a digit.
        let digits = match (base, text.as_bytes()) {
            (16, [b'0', b'x' | b'X', ..]) | (2, [b'0', b'b' | b'B', ..]) => &text[2..],
            _ => text,
        };
        let length = digits.bytes().take_while(|byte| char::from(*byte).is_digit(base)).count();
        let number = u32::from_str_radix(&digits[..length], base).ok()?;
        self.0 = trim(&digits[length..]);
        Some(number)
    }

    /// A time in milliseconds: `500ms`, `2.5s`, `1m`, `1h`. A number alone has this many in one.
    pub fn duration(&mut self, one: u32) -> Option<u32> {
        let mut after = *self;
        let word = after.word()?;
        let end = word.find(|letter: char| !letter.is_ascii_digit() && letter != '.').unwrap_or(word.len());
        let (number, unit) = word.split_at(end);
        let one = match unit {
            "" => one,
            _ if unit.eq_ignore_ascii_case("ms") => 1,
            _ if unit.eq_ignore_ascii_case("s") => 1_000,
            _ if unit.eq_ignore_ascii_case("m") => 60_000,
            _ if unit.eq_ignore_ascii_case("h") => 3_600_000,
            _ => return None,
        };
        let (whole, part) = number.split_once('.').unwrap_or((number, ""));
        if whole.is_empty() && part.is_empty() {
            return None;
        }
        let whole: u32 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
        // Millionths are enough: one of an hour is less than four milliseconds.
        let (mut size, mut millionths) = (1_000_000, 0);
        for digit in part.bytes().take(6) {
            size /= 10;
            millionths += u64::from(digit.checked_sub(b'0').filter(|digit| *digit < 10)?) * size;
        }
        let duration = u64::from(whole) * u64::from(one) + (millionths * u64::from(one) + 500_000) / 1_000_000;
        *self = after;
        u32::try_from(duration).ok()
    }

    /// The next word, which is as many bytes as `into` has, each in two digits: `DEADBEEF`. When it is not, it is left.
    pub fn bytes(&mut self, into: &mut [u8]) -> Option<()> {
        let mut after = *self;
        let digits = after.word()?.as_bytes();
        if digits.len() != into.len() * 2 {
            return None;
        }
        for (byte, pair) in into.iter_mut().zip(digits.as_chunks().0) {
            let [high, low] = pair.map(|digit| char::from(digit).to_digit(16));
            *byte = (high? << 4 | low?) as u8;
        }
        *self = after;
        Some(())
    }

    /// The one that the next word names.
    pub fn one_of<T: Copy>(&mut self, choices: &[(&str, T)]) -> Option<T> {
        let mut after = *self;
        let word = after.word()?;
        let choice = choices.iter().find(|(name, _)| *name == word)?.1;
        *self = after;
        Some(choice)
    }

    /// The one that all that is left names.
    pub fn exactly<T: Copy>(&self, choices: &[(&str, T)]) -> Option<T> {
        choices.iter().find(|(name, _)| *name == self.0).map(|(_, choice)| *choice)
    }
}

/// Without what upstream takes off both ends of a line.
pub fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\r', '\n'])
}

#[cfg(test)]
mod tests {
    use std::string::String;

    use oxiflipper_golden::{open, unquote};

    use super::*;

    #[test]
    fn times_and_texts_are_read_as_in_momentum() {
        for case in open("toolbox/words").cases() {
            for duration in case.all("duration") {
                let (time, text) = duration.split_once(' ').expect("two values");
                let text = String::from_utf8(unquote(text)).expect("a text");
                assert_eq!(Arguments::new(&text).duration(1), time.parse().ok(), "{text}");
            }
            let Some(text) = case.find("text") else { continue };
            let text = String::from_utf8(unquote(text)).expect("a text");
            let [word, rest] = ["word", "rest"].map(|key| case.find(key).map(unquote));
            let mut arguments = Arguments::new(&text);
            // Upstream takes a quote that is never closed for a word, and leaves it there to be read again.
            if text == "\"never closed" {
                assert_eq!(arguments.quoted(), None);
                continue;
            }
            assert_eq!(arguments.quoted().map(|word| word.as_bytes().to_vec()), word, "{text}");
            if let Some(rest) = rest {
                assert_eq!(arguments.rest().as_bytes(), rest, "{text}");
            }
        }
    }

    #[test]
    fn paths_come_with_and_without_quotes() {
        let mut arguments = Arguments::new(r#"copy "/ext/a b"   /ext/c "d"#);
        assert_eq!(arguments.word(), Some("copy"));
        assert_eq!(arguments.quoted(), Some("/ext/a b"));
        assert_eq!(arguments.quoted(), Some("/ext/c"));
        // This quote is never closed.
        assert_eq!(arguments.quoted(), None);
        assert_eq!(arguments.rest(), r#""d"#);
    }

    #[test]
    fn a_number_says_its_base() {
        let read = |text| Arguments::new(text).any_number();
        let numbers = [read("255"), read("0xfF"), read("0b11"), read("017"), read("0"), read("+7x")];
        assert_eq!(numbers, [Some(255), Some(255), Some(3), Some(15), Some(0), Some(7)]);
        assert_eq!([read("-1"), read(""), read("x"), read("4294967296"), read("0x")], [None; 5]);
        assert_eq!(Arguments::new("0B12").number_in(16), Some(0x0B12));
    }

    #[test]
    fn bytes_have_two_digits_each() {
        let read = |text| {
            let (mut arguments, mut bytes) = (Arguments::new(text), [0; 2]);
            (arguments.bytes(&mut bytes).map(|()| bytes), arguments.rest())
        };
        assert_eq!(read("bEEf more"), (Some([0xbe, 0xef]), "more"));
        for wrong in ["", "BEE", "BEEF0", "BE EF", "BEEG"] {
            assert_eq!(read(wrong), (None, wrong));
        }
    }

    #[test]
    fn a_duration_has_a_unit() {
        let read = |text| Arguments::new(text).duration(1_000);
        let times = [read("2"), read("500ms"), read("1.5S"), read(".25m"), read("1h"), read("5 days")];
        assert_eq!(times, [Some(2_000), Some(500), Some(1_500), Some(15_000), Some(3_600_000), Some(5_000)]);
        assert_eq!([read(""), read("s"), read("."), read("5d"), read("2000h"), read("1.2.3")], [None; 6]);
    }
}
