// SPDX-License-Identifier: GPL-3.0-only

//! Rules that turn letters into sounds. One is written `left[LETTERS]right=SOUNDS`, with a space between two rules and a
//! dash between two sounds. The first that fits wins, and what stands around the letters is only looked at:
//!
//! | Sign | Stands for |
//! | --- | --- |
//! | `_` | the edge of the word |
//! | `#` | one vowel or more |
//! | `:` | any number of consonants, or none |
//! | `^` | one consonant |
//! | `.` | one consonant with voice |
//! | `+` | E, I or Y, with any accent |
//! | `%` | one of -E, -ER, -ES, -ED, -ELY, -ING in English, and the end or a last S in Portuguese |
//! | `@` | T, S, R, D, L, Z, N, J, TH, CH or SH |
//! | `&` | S, C, G, Z, X, J, CH or SH |

use crate::Tongue;

pub(crate) type Rules = [&'static str; 26];

/// The letter without its accent, or `None` for what is not a letter. The byte is one of Latin-1, in capitals.
pub(crate) fn plain(letter: u8) -> Option<u8> {
    Some(match letter {
        b'A'..=b'Z' => letter,
        0xC0..=0xC6 => b'A',
        0xC7 => b'C',
        0xC8..=0xCB => b'E',
        0xCC..=0xCF => b'I',
        0xD1 => b'N',
        0xD2..=0xD6 | 0xD8 => b'O',
        0xD9..=0xDC => b'U',
        0xDD => b'Y',
        _ => return None,
    })
}

pub(crate) fn is_vowel(letter: u8) -> bool {
    matches!(plain(letter), Some(b'A' | b'E' | b'I' | b'O' | b'U' | b'Y'))
}

fn is_consonant(letter: u8) -> bool {
    plain(letter).is_some() && !is_vowel(letter)
}

fn has_voice(letter: u8) -> bool {
    matches!(letter, b'B' | b'D' | b'V' | b'G' | b'J' | b'L' | b'M' | b'N' | b'R' | b'W' | b'Z')
}

fn is_front(letter: u8) -> bool {
    matches!(plain(letter), Some(b'E' | b'I' | b'Y'))
}

fn is_letter(letter: u8) -> bool {
    letter == b'\'' || plain(letter).is_some()
}

/// Finds the rule for the letters at `at`. Returns how many letters it takes, and its sounds.
pub(crate) fn fitting(rules: &Rules, tongue: Tongue, word: &[u8], at: usize) -> Option<(usize, &'static str)> {
    let letter = plain(*word.get(at)?)?;
    rules[usize::from(letter - b'A')].split_ascii_whitespace().find_map(|rule| {
        let (left, rest) = rule.split_once('[')?;
        let (letters, rest) = rest.split_once(']')?;
        let (right, sounds) = rest.split_once('=')?;
        let taken = letters.chars().count();
        let is_here = letters.chars().enumerate().all(|(place, wanted)| is(word, at + place, wanted));
        (is_here && fits_left(left, &word[..at]) && fits_right(right, &word[at + taken..], tongue))
            .then_some((taken, sounds))
    })
}

fn is(word: &[u8], at: usize, wanted: char) -> bool {
    word.get(at).is_some_and(|&letter| char::from(letter) == wanted)
}

fn fits_left(pattern: &str, mut word: &[u8]) -> bool {
    for sign in pattern.chars().rev() {
        let last = word.last().copied();
        let fits = match sign {
            '_' => !last.is_some_and(is_letter),
            '#' | ':' => {
                let wanted = if sign == '#' { is_vowel } else { is_consonant };
                let kept = word.iter().rposition(|&letter| !wanted(letter)).map_or(0, |place| place + 1);
                let any = kept < word.len();
                word = &word[..kept];
                any || sign == ':'
            }
            '@' | '&' => {
                let pair = word.last_chunk::<2>();
                let is_pair = pair.is_some_and(|pair| matches!(pair, b"CH" | b"SH") || (sign == '@' && pair == b"TH"));
                let singles: &[u8] = if sign == '@' { b"TSRDLZNJ" } else { b"SCGZXJ" };
                let taken = if is_pair { 2 } else { 1 };
                let fits = is_pair || last.is_some_and(|last| singles.contains(&last));
                word = &word[..word.len().saturating_sub(taken)];
                fits
            }
            _ => {
                word = &word[..word.len().saturating_sub(1)];
                last.is_some_and(|last| one(sign, last))
            }
        };
        if !fits {
            return false;
        }
    }
    true
}

fn fits_right(pattern: &str, mut word: &[u8], tongue: Tongue) -> bool {
    for sign in pattern.chars() {
        let first = word.first().copied();
        let fits = match sign {
            '_' => !first.is_some_and(is_letter),
            '#' | ':' => {
                let wanted = if sign == '#' { is_vowel } else { is_consonant };
                let taken = word.iter().position(|&letter| !wanted(letter)).unwrap_or(word.len());
                word = &word[taken..];
                taken > 0 || sign == ':'
            }
            '%' => {
                let endings: &[&[u8]] = match tongue {
                    Tongue::English => &[b"E", b"ER", b"ES", b"ED", b"ELY", b"ING"],
                    Tongue::Portuguese => &[b"", b"S"],
                };
                return endings.contains(&word);
            }
            _ => {
                word = word.get(1..).unwrap_or(&[]);
                first.is_some_and(|first| one(sign, first))
            }
        };
        if !fits {
            return false;
        }
    }
    true
}

fn one(sign: char, letter: u8) -> bool {
    match sign {
        '^' => is_consonant(letter),
        '.' => has_voice(letter),
        '+' => is_front(letter),
        _ => char::from(letter) == sign,
    }
}
