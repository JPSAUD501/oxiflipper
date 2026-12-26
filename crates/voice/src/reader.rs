// SPDX-License-Identifier: GPL-3.0-only

//! Goes through a text and gives it one phrase at a time: the words by the rules of their language, digits and signs by
//! the words they stand for, and marks as pauses.

use crate::phrase::{End, Phrase};
use crate::rules::{Rules, fitting, is_vowel, plain};
use crate::sounds::Sound;
use crate::{LONGEST, Tongue, english, portuguese};

/// How strong the vowel is that carries a word.
const STRESS: u8 = 4;

pub(crate) struct Reader {
    /// Latin-1, in capitals.
    text: [u8; LONGEST],
    length: usize,
    at: usize,
    /// The word goes on in the next phrase, as it had no room in the last.
    is_inside: bool,
    tongue: Tongue,
}

impl Reader {
    pub(crate) fn new(text: &str, tongue: Tongue) -> Option<Self> {
        if text.len() > LONGEST {
            return None;
        }
        let mut reader = Self { text: [0; LONGEST], length: 0, at: 0, is_inside: false, tongue };
        for (place, letter) in reader.text.iter_mut().zip(text.chars()) {
            *place = simple(letter, tongue);
            reader.length += 1;
        }
        Some(reader)
    }

    pub(crate) fn length(&self) -> usize {
        self.length
    }

    /// Fills the phrase with what comes next. `false` when nothing is left to say.
    pub(crate) fn phrase(&mut self, into: &mut Phrase) -> bool {
        into.clear();
        while self.at < self.length {
            let letter = self.text[self.at];
            let end = match letter {
                b'.' if self.is_before_digit() => None,
                b',' if self.is_before_digit() && self.tongue == Tongue::Portuguese => None,
                b'.' | b'!' | b':' | b';' => Some(End::Stop),
                b'?' => Some(End::Question),
                b',' => Some(End::Comma),
                b'-' if self.is_apart() => Some(End::Dash),
                _ => None,
            };
            if let Some(end) = end {
                self.at += 1;
                if !into.is_empty() {
                    into.finish(end, self.tongue);
                    return true;
                }
                continue;
            }
            if !into.takes_word() {
                into.finish(End::Open, self.tongue);
                return true;
            }
            self.word(into);
            if self.is_inside {
                into.finish(End::Open, self.tongue);
                return true;
            }
        }
        if into.is_empty() {
            return false;
        }
        into.finish(End::Stop, self.tongue);
        true
    }

    fn before(&self) -> Option<u8> {
        self.at.checked_sub(1).map(|at| self.text[at])
    }

    fn letter(&self, at: usize) -> Option<u8> {
        self.text[..self.length].get(at).copied()
    }

    fn is_before_digit(&self) -> bool {
        self.letter(self.at + 1).is_some_and(|next| next.is_ascii_digit())
    }

    /// A dash is heard only when it stands by itself.
    fn is_apart(&self) -> bool {
        self.before().is_none_or(|last| last == b' ') && self.letter(self.at + 1).is_none_or(|next| next == b' ')
    }

    fn word(&mut self, into: &mut Phrase) {
        let letter = self.text[self.at];
        if self.is_inside || plain(letter).is_some() {
            self.letters(into);
        } else if letter.is_ascii_digit() {
            self.number(into);
        } else {
            let name = self.sign(letter);
            self.name(name, self.at, into);
            self.at += 1;
        }
    }

    fn letters(&mut self, into: &mut Phrase) {
        let length = self.text[self.at..self.length]
            .iter()
            .position(|&letter| letter != b'\'' && plain(letter).is_none())
            .unwrap_or(self.length - self.at);
        let mut word = [0; LONGEST];
        let word = &mut word[..length];
        word.copy_from_slice(&self.text[self.at..self.at + length]);
        let is_short = is_short_form(word, self.tongue);
        let is_name = match word {
            [letter] => !is_a_word(*letter, self.tongue),
            _ => !is_short && !word.iter().any(|&letter| is_vowel(letter)),
        };
        let letter = self.at;
        if self.is_inside || !is_name {
            let next = self.text[..self.length][letter + length..].iter().find(|&&next| next != b' ');
            let is_the = self.tongue == Tongue::English && word == b"THE" && next.is_some_and(|&next| is_vowel(next));
            let said = if is_the {
                self.say(b"THEE", |_| letter, into);
                length
            } else {
                self.say(word, |at| letter + at, into)
            };
            self.at += said;
            self.is_inside = said < length;
        } else {
            for (place, &letter) in word.iter().enumerate() {
                if !into.takes_word() {
                    self.at += place;
                    return;
                }
                let names = match self.tongue {
                    Tongue::English => &ENGLISH_LETTERS,
                    Tongue::Portuguese => &PORTUGUESE_LETTERS,
                };
                if let Some(plain) = plain(letter) {
                    self.name(names[usize::from(plain - b'A')], self.at + place, into);
                }
            }
            self.at += length;
        }
        if is_short && !self.is_inside && self.letter(self.at) == Some(b'.') {
            self.at += 1;
        }
    }

    /// Digits are said one by one, but for a few that are words.
    fn number(&mut self, into: &mut Phrase) {
        let rest = &self.text[self.at..self.length];
        let digits = rest.iter().take_while(|digit| digit.is_ascii_digit()).count();
        let letters = rest[digits..].iter().take_while(|&&letter| plain(letter).is_some()).count();
        if self.tongue == Tongue::English && self.before().is_none_or(|last| !last.is_ascii_digit()) {
            let whole = &rest[..digits + letters];
            if let Some(&(_, name)) = WHOLE.iter().find(|(written, _)| written.as_bytes() == whole) {
                self.name(name, self.at, into);
                self.at += digits + letters;
                return;
            }
        }
        let names = match self.tongue {
            Tongue::English => &ENGLISH_DIGITS,
            Tongue::Portuguese => &PORTUGUESE_DIGITS,
        };
        self.name(names[usize::from(self.text[self.at] - b'0')], self.at, into);
        self.at += 1;
    }

    fn sign(&self, sign: u8) -> &'static str {
        let (english, portuguese) = match sign {
            b'#' => ("NUMBER", "CERQUILHA"),
            b'$' => ("DOLLAR", "CIFRÃO"),
            b'%' => ("PERCENT", "POR CENTO"),
            b'&' => ("AND", "E"),
            b'*' => ("ASTERISK", "ASTERISCO"),
            b'+' => ("PLUS", "MAIS"),
            b'/' => ("SLASH", "BARRA"),
            b'<' => ("LESS THAN", "MENOR QUE"),
            b'=' => ("EQUALS", "IGUAL A"),
            b'>' => ("GREATER THAN", "MAIOR QUE"),
            b'@' => ("AT", "ARROBA"),
            b'^' => ("CARET", "CIRCUNFLEXO"),
            b'~' => ("TILDA", "TIL"),
            b'`' => ("BACK QUOTE", "CRASE"),
            // Only a mark right before a digit comes this far.
            b'.' => ("POINT", "PONTO"),
            b',' => ("", "VÍRGULA"),
            b'"' if self.letter(self.at + 1).is_none_or(|next| next == b' ') => ("UNQUOTE", "FECHA ASPAS"),
            b'"' => ("QUOTE", "ABRE ASPAS"),
            _ => ("", ""),
        };
        match self.tongue {
            Tongue::English => english,
            Tongue::Portuguese => portuguese,
        }
    }

    /// Says words of our own, by the same rules.
    fn name(&self, words: &str, at: usize, into: &mut Phrase) {
        for word in words.split_ascii_whitespace() {
            let mut letters = [0; 16];
            let mut length = 0;
            for (place, letter) in letters.iter_mut().zip(word.chars()) {
                *place = simple(letter, self.tongue);
                length += 1;
            }
            self.say(&letters[..length], |_| at, into);
        }
    }

    /// Adds the sounds of a word, and returns how many of its letters had room. `place` tells where in the text a letter
    /// of the word is.
    fn say(&self, word: &[u8], place: impl Fn(usize) -> usize, into: &mut Phrase) -> usize {
        let rules: &Rules = match self.tongue {
            Tongue::English => &english::RULES,
            Tongue::Portuguese => &portuguese::RULES,
        };
        let start = into.len();
        let mut accent = None;
        let mut at = 0;
        while at < word.len() && into.takes_letter() {
            let (taken, sounds) = fitting(rules, self.tongue, word, at).unwrap_or((1, ""));
            let taken = taken.max(1);
            let first = into.len();
            let letter = u8::try_from(place(at)).unwrap_or(u8::MAX);
            for sound in sounds.split('-').filter_map(Sound::named) {
                into.push(sound, letter, start);
            }
            let has_accent = word[at..(at + taken).min(word.len())].iter().any(|&letter| letter > b'Z');
            if self.tongue == Tongue::Portuguese && has_accent {
                let vowel = into.units()[first..].iter().position(|unit| unit.sound.is_vowel());
                let is_tilde = word[at..].first().is_some_and(|&letter| matches!(letter, 0xC3 | 0xD5));
                // A tilde carries the word only when no other accent does.
                accent = vowel.map(|vowel| first + vowel).filter(|_| !is_tilde || accent.is_none()).or(accent);
            }
            at += taken;
        }
        let vowel = match self.tongue {
            Tongue::English => english_stress(word, into, start),
            Tongue::Portuguese => accent.or_else(|| portuguese_stress(word, into, start)),
        };
        if let Some(vowel) = vowel {
            into.stress(vowel, STRESS);
        }
        into.part_from_last(start);
        at.min(word.len())
    }
}

/// One letter in capitals of Latin-1. Marks of print are the plain ones, and what cannot be said is a space.
fn simple(letter: char, tongue: Tongue) -> u8 {
    let letter = match letter {
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{201C}' | '\u{201D}' | '\u{AB}' | '\u{BB}' => '"',
        '\u{2013}' | '\u{2014}' => '-',
        '\u{2026}' => '.',
        // Its capital is not in Latin-1.
        'ÿ' => 'Y',
        _ => letter.to_uppercase().next().unwrap_or(letter),
    };
    let byte = u8::try_from(letter).unwrap_or(b' ');
    match byte {
        // An underscore would be the edge of a word to a rule.
        b'(' | b')' | b'[' | b']' | b'{' | b'}' | b'|' | b'\\' | b'_' => b' ',
        b'!'..=b'~' => byte,
        _ => match (plain(byte), tongue) {
            (Some(plain), Tongue::English) => plain,
            (Some(_), Tongue::Portuguese) => byte,
            (None, _) => b' ',
        },
    }
}

/// Written without its vowels, and often with a point that ends nothing.
fn is_short_form(word: &[u8], tongue: Tongue) -> bool {
    match tongue {
        Tongue::English => matches!(word, b"DR" | b"MR" | b"MRS" | b"MS" | b"PROF"),
        Tongue::Portuguese => matches!(word, b"DR" | b"DRA" | b"SR" | b"SRA" | b"PROF"),
    }
}

fn is_a_word(letter: u8, tongue: Tongue) -> bool {
    match tongue {
        Tongue::English => letter == b'A',
        Tongue::Portuguese => is_vowel(letter) && letter != b'Y',
    }
}

/// The place of the nth vowel of the word that starts at `start`, from the end.
fn vowel_from_end(phrase: &Phrase, start: usize, back: usize) -> Option<usize> {
    let units = phrase.units();
    (start..units.len()).rev().filter(|&at| units[at].sound.is_vowel()).nth(back)
}

fn english_stress(word: &[u8], phrase: &Phrase, start: usize) -> Option<usize> {
    const WEAK: [&[u8]; 40] = [
        b"A", b"AM", b"AN", b"AND", b"ARE", b"AS", b"AT", b"BE", b"BUT", b"BY", b"CAN", b"DO", b"FOR", b"FROM", b"HAD",
        b"HAS", b"HAVE", b"HE", b"HER", b"HIS", b"IF", b"IN", b"IS", b"IT", b"ITS", b"MY", b"OF", b"ON", b"OR", b"SHE",
        b"THAN", b"THAT", b"THE", b"THEE", b"TO", b"US", b"WAS", b"WE", b"WILL", b"WITH",
    ];
    const BEFORE_LAST: [&[u8]; 8] = [b"TION", b"TIONS", b"SION", b"SIONS", b"CIAN", b"CIANS", b"IC", b"ICS"];
    const TWO_BEFORE_LAST: [&[u8]; 7] = [b"ITY", b"ITIES", b"ICAL", b"OGY", b"GRAPHY", b"IOUS", b"ETY"];
    const PREFIXES: [&[u8]; 8] = [b"RE", b"DE", b"BE", b"PRE", b"EX", b"EN", b"UN", b"IN"];
    let ends_in = |endings: &[&[u8]]| endings.iter().any(|ending| word.ends_with(ending));
    if WEAK.contains(&word) {
        return None;
    }
    let vowels = (start..phrase.len()).filter(|&at| phrase.units()[at].sound.is_vowel()).count();
    let back = if vowels >= 2 && ends_in(&BEFORE_LAST) {
        Some(1)
    } else if vowels >= 3 && ends_in(&TWO_BEFORE_LAST) {
        Some(2)
    } else {
        None
    };
    if let Some(back) = back {
        return vowel_from_end(phrase, start, back);
    }
    let skipped = usize::from(vowels == 2 && word.len() > 5 && PREFIXES.iter().any(|prefix| word.starts_with(prefix)));
    let full = |&at: &usize| phrase.units()[at].sound.is_vowel() && phrase.units()[at].sound != Sound::Ax;
    (start..phrase.len())
        .filter(full)
        .nth(skipped)
        .or_else(|| (start..phrase.len()).find(full))
        .or_else(|| vowel_from_end(phrase, start, 0))
}

fn portuguese_stress(word: &[u8], phrase: &Phrase, start: usize) -> Option<usize> {
    const WEAK: [&[u8]; 35] = [
        b"A", b"AO", b"AOS", b"AS", b"COM", b"DA", b"DAS", b"DE", b"DO", b"DOS", b"E", b"EM", b"LHE", b"ME", b"NA",
        b"NAS", b"NO", b"NOS", b"O", b"OS", b"OU", b"PARA", b"PELA", b"PELO", b"POR", b"QUE", b"SE", b"SEM", b"SUA",
        b"SEU", b"TE", b"UM", b"UMA", b"MEU", b"MAS",
    ];
    if WEAK.contains(&word) {
        return None;
    }
    let ending = word.strip_suffix(b"S").unwrap_or(word);
    let ending = ending.strip_suffix(b"M").or_else(|| ending.strip_suffix(b"N")).unwrap_or(ending);
    let is_nasal = ending.len() < word.strip_suffix(b"S").unwrap_or(word).len();
    // -IM and -UM carry the word, as -I and -U do.
    let is_light = match ending {
        [.., b'A' | b'E' | b'I' | b'O' | b'U', b'I' | b'U'] => false,
        [.., b'A' | b'E'] => true,
        [.., b'O'] => !is_nasal,
        _ => false,
    };
    vowel_from_end(phrase, start, usize::from(is_light)).or_else(|| vowel_from_end(phrase, start, 0))
}

/// Numbers that are more than their digits.
const WHOLE: [(&str, &str); 13] = [
    ("64", "SIXTY FOUR"),
    ("1ST", "FIRST"),
    ("2ND", "SECOND"),
    ("3RD", "THIRD"),
    ("4TH", "FOURTH"),
    ("5TH", "FIFTH"),
    ("6TH", "SIXTH"),
    ("7TH", "SEVENTH"),
    ("8TH", "EIGHTH"),
    ("9TH", "NINTH"),
    ("10TH", "TENTH"),
    ("11TH", "ELEVENTH"),
    ("12TH", "TWELFTH"),
];

const ENGLISH_DIGITS: [&str; 10] = ["ZERO", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE"];
const PORTUGUESE_DIGITS: [&str; 10] = ["ZERO", "UM", "DOIS", "TRÊS", "QUATRO", "CINCO", "SEIS", "SETE", "OITO", "NOVE"];

const ENGLISH_LETTERS: [&str; 26] = [
    "AY",
    "BEE",
    "SEE",
    "DEE",
    "EE",
    "EFF",
    "JEE",
    "AITCH",
    "I",
    "JAY",
    "KAY",
    "ELL",
    "EM",
    "EN",
    "OH",
    "PEE",
    "CUE",
    "AR",
    "ESS",
    "TEE",
    "YOU",
    "VEE",
    "DOUBLE YOU",
    "EX",
    "WHY",
    "ZEE",
];
const PORTUGUESE_LETTERS: [&str; 26] = [
    "Á", "BÊ", "CÊ", "DÊ", "É", "ÉFE", "GÊ", "AGÁ", "Í", "JÓTA", "CÁ", "ÉLE", "ÊME", "ÊNE", "Ó", "PÊ", "QUÊ", "ÉRRE",
    "ÉSSE", "TÊ", "Ú", "VÊ", "DÁBLIU", "XIS", "ÍPSILON", "ZÊ",
];
