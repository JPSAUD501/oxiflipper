// SPDX-License-Identifier: GPL-3.0-only

use crate::{LONGEST, Line, cut};

/// What tells a new file from the others of its kind, when nobody typed a name for it. Which of the two is up to the
/// person, for the whole device.
#[derive(Clone, Copy, Debug)]
pub enum NewName {
    /// When it was made: the day, the month and the year in the order in which the person reads them, and the hour and
    /// the minute. The seconds are not said, because [`free_name`](crate::free_name) tells two of the same minute apart.
    /// Who does not know the time has no date to give, and gives words.
    Date([u16; 3], [u8; 2]),
    /// Two words, for two numbers at random.
    Words(&'static NameWords, [u32; 2]),
}

/// Words for names. Any of the first goes with any of the second.
#[derive(Debug)]
pub struct NameWords {
    firsts: &'static str,
    seconds: &'static str,
}

impl NameWords {
    pub const ENGLISH: Self = Self {
        firsts: "\
            blue red green gold silver pink gray black white bright brave calm clever cool cozy crisp early \
            fast fair fresh gentle glad happy kind late light little lucky mellow merry mild neat new nice \
            noble old proud quick quiet round sharp shy silent soft solid sunny swift tall tiny warm wild wise \
            young",
        seconds: "\
            fox owl bear wolf hawk otter whale dolphin seal crane finch robin raven tiger lion panda koala \
            gecko turtle rabbit badger beaver river lake ocean island forest meadow valley canyon garden harbor \
            bridge tower castle comet planet moon star cloud storm breeze maple cedar willow acorn pebble \
            lantern",
    };
    /// The second words are written the same behind "rio" and behind "lua".
    pub const PORTUGUESE: Self = Self {
        firsts: "\
            rio lago mar ilha serra vale praia campo jardim bosque ponte torre castelo farol barco trem lua sol \
            cometa planeta estrela nuvem vento brisa chuva raposa coruja lobo urso baleia golfinho foca tigre \
            panda coala lagarto tartaruga coelho castor tucano arara capivara palmeira cedro pinheiro folha \
            pedra lanterna",
        seconds: "\
            azul verde rosa cinza laranja violeta marrom bege sul norte alegre feliz forte leve livre veloz \
            doce suave grande gentil valente brilhante breve jovem simples quente elegante contente distante \
            fiel real radiante paciente prudente sorridente reluzente confiante celeste campestre silvestre \
            nobre firme gigante vibrante polar tropical natural cintilante constante sagaz audaz",
    };
}

impl NewName {
    /// "Gate 25-12-2026 14.32" or "Gate blue fox" for the word "Gate", and with the word at the end when it is not to be
    /// first. Without a word it is only the rest. The card takes it whatever the word is, and it is at most [`LONGEST`].
    pub fn of(self, word: &str, is_first: bool) -> Line {
        let rest = match self {
            Self::Date([first, second, third], [hour, minute]) => {
                let [first, second, third, hour, minute] =
                    [first, second, third, hour.into(), minute.into()].map(|part: u16| u32::from(part));
                Line::from_format(format_args!("{first:02}-{second:02}-{third:02} {hour:02}.{minute:02}"))
            }
            Self::Words(words, [one, two]) => {
                Line::from_format(format_args!("{} {}", pick(words.firsts, one), pick(words.seconds, two)))
            }
        };
        let mut clean = Line::default();
        let is_refused = |letter: char| {
            letter.is_control() || matches!(letter, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        };
        // The card refuses a dot or a space at the end, and hides what starts with a dot.
        for letter in trim(word).chars().take(LONGEST.saturating_sub(rest.count() + 1)) {
            clean.push(if is_refused(letter) { '-' } else { letter });
        }
        // It may have been cut short right after one of them, and it begins with none.
        let clean = trim(clean.as_str());
        match (clean, is_first) {
            ("", _) => rest,
            (word, true) => Line::from_format(format_args!("{word} {}", rest.as_str())),
            (word, false) => Line::from_format(format_args!("{} {word}", rest.as_str())),
        }
    }
}

/// Each of them is as likely as the others.
fn pick(words: &'static str, number: u32) -> &'static str {
    let is_space = |(_, byte): &(usize, u8)| *byte == b' ';
    let count = words.bytes().enumerate().filter(is_space).count() as u64 + 1;
    let mut left = (u64::from(number) * count) >> 32;
    let mut from = 0;
    for (at, _) in words.bytes().enumerate().filter(is_space) {
        if left == 0 {
            return cut(words, from..at);
        }
        (left, from) = (left - 1, at + 1);
    }
    cut(words, from..)
}

/// Without the dots and the spaces at both ends.
fn trim(text: &str) -> &str {
    let is_kept = |byte: u8| !matches!(byte, b' ' | b'.');
    let Some(from) = text.bytes().position(is_kept) else { return "" };
    let end = text.bytes().rposition(is_kept).map_or(from, |at| at + 1);
    cut(text, from..end)
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;

    const DATE: NewName = NewName::Date([5, 12, 2026], [4, 32]);

    #[test]
    fn a_word_comes_before_or_after_the_rest() {
        assert_eq!(DATE.of("Gate", true).as_str(), "Gate 05-12-2026 04.32");
        assert_eq!(DATE.of("Portão", false).as_str(), "05-12-2026 04.32 Portão");
        assert_eq!(DATE.of("", true).as_str(), "05-12-2026 04.32");
        assert_eq!(NewName::Words(&NameWords::ENGLISH, [0, 0]).of("Gate", true).as_str(), "Gate blue fox");
        let last = NewName::Words(&NameWords::PORTUGUESE, [u32::MAX; 2]);
        assert_eq!(last.of("Portão", false).as_str(), "lanterna audaz Portão");
    }

    #[test]
    fn the_card_takes_it_whatever_the_word_is() {
        assert_eq!(DATE.of(" a/b: \"c\"\n. ", false).as_str(), "05-12-2026 04.32 a-b- -c--");
        assert_eq!(DATE.of("...", true).as_str(), "05-12-2026 04.32");
        for is_first in [true, false] {
            let long = DATE.of("ã. ".repeat(40).as_str(), is_first);
            assert!(long.count() <= LONGEST && !long.as_str().ends_with([' ', '.']), "{long:?}");
            assert!(long.as_str().contains("05-12-2026 04.32"), "{long:?}");
        }
    }
}
