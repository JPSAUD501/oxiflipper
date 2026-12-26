// SPDX-License-Identifier: GPL-3.0-only

//! The ciphers from before there were computers. They change letters or their places, and leave the rest as it is, unless
//! the cipher has no way to write it.

use core::iter;

use crate::{
    bytes::Bytes,
    method::{Method, Number, Phrase, Way},
    work::{Input, Wrong},
};

/// Where each letter goes, for a key that has the letter for its place: from 0 to 25, all three of them.
type Shift = fn(u8, u8) -> u8;

/// None for a method that is not here.
pub fn cipher(method: Method, input: &Input<'_>, out: &mut Bytes) -> Option<Result<(), Wrong>> {
    let Input { way, keys, text } = *input;
    let is_to = way == Way::To;
    let number = |number| usize::from(keys.number(number));
    let word = || keys.phrase(Phrase::Word).as_str();
    match method {
        Method::Affine => {
            let (factor, addend) = (number(Number::Factor), number(Number::Addend) % 26);
            // What multiplies with it to 1 undoes it.
            let undoes = (1..26).find(|other| factor * other % 26 == 1).unwrap_or(1);
            each_letter(text, out, |letter| {
                let place = usize::from(letter);
                let place = if is_to { factor * place + addend } else { undoes * (place + 26 - addend) };
                (place % 26) as u8
            });
        }
        Method::Atbash => each_letter(text, out, |letter| 25 - letter),
        Method::Baconian if is_to => to_bacon(text, out),
        Method::Baconian => from_bacon(text, out),
        Method::Beaufort => return Some(with_word(text, word(), out, |letter, key| (key + 26 - letter) % 26)),
        Method::Caesar | Method::Rot13 => {
            let by = if method == Method::Rot13 { 13 } else { keys.number(Number::Shift) % 26 };
            let by = if is_to { by } else { 26 - by };
            each_letter(text, out, |letter| (letter + by) % 26);
        }
        Method::Playfair => return Some(playfair(is_to, text, word(), out)),
        Method::Polybius if is_to => {
            for place in text.chars().filter_map(letter_of).map(without_j) {
                [place / 5, place % 5].into_iter().for_each(|digit| out.push(b'1' + digit));
            }
        }
        Method::Polybius => from_polybius(text, out),
        Method::Porta => return Some(with_word(text, word(), out, porta)),
        Method::RailFence => {
            let rails = number(Number::Rails);
            let last = rails - 1;
            // Down, and up again without the row at either end.
            let order = (0..2 * last).cycle().map(move |step| if step > last { 2 * last - step } else { step });
            if is_to { sort(text, rails, order, out) } else { unsort(text, order, out) }
        }
        Method::Scytale => {
            let (turns, count) = (number(Number::Turns), text.chars().count());
            // The text is on as many rows as go around the rod, and the strip goes from one to the next.
            let columns = count.div_ceil(turns);
            let places = (0..columns).flat_map(move |column| (0..turns).map(move |row| (row, row * columns + column)));
            let order = places.filter(move |(_, place)| *place < count).map(|(row, _)| row);
            if is_to { unsort(text, order, out) } else { sort(text, turns, order, out) }
        }
        Method::Vigenere => {
            let add: Shift = |letter, key| (letter + key) % 26;
            let take: Shift = |letter, key| (letter + 26 - key) % 26;
            return Some(with_word(text, word(), out, if is_to { add } else { take }));
        }
        _ => return None,
    }
    Some(Ok(()))
}

/// Which letter it is, without its accent: a cipher that only has room for letters would leave the whole letter out.
fn letter_of(letter: char) -> Option<u8> {
    let plain = match letter.to_lowercase().next()? {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        letter => letter,
    };
    plain.is_ascii_lowercase().then(|| plain as u8 - b'a')
}

/// The square of Playfair and that of Polybius have 25 places, so I and J share one. This is the place in the square.
const fn without_j(letter: u8) -> u8 {
    if letter > 8 { letter - 1 } else { letter }
}

/// The same way back.
const fn with_j(place: u8) -> u8 {
    if place > 8 { place + 1 } else { place }
}

/// Changes A to Z, and keeps them as large or as small as they were.
fn each_letter(text: &str, out: &mut Bytes, mut change: impl FnMut(u8) -> u8) {
    for byte in text.bytes() {
        let first = if byte.is_ascii_lowercase() { b'a' } else { b'A' };
        out.push(if byte.is_ascii_alphabetic() { first + change(byte - first) } else { byte });
    }
}

/// The word goes on again and again, one letter of it for each letter of the text.
fn with_word(text: &str, word: &str, out: &mut Bytes, shift: Shift) -> Result<(), Wrong> {
    let mut keys = word.chars().filter_map(letter_of).cycle().peekable();
    if keys.peek().is_none() {
        return Err(Wrong::KeyLetters);
    }
    each_letter(text, out, |letter| keys.next().map_or(letter, |key| shift(letter, key)));
    Ok(())
}

/// Two letters of the key do the same. Each pair turns the other half of the alphabet one further.
fn porta(letter: u8, key: u8) -> u8 {
    let by = key / 2;
    if letter < 13 { 13 + (letter + by) % 13 } else { (letter - by) % 13 }
}

/// Gives the letters of row 0, then of row 1, and so on. `order` is the row of each letter.
fn sort(text: &str, rows: usize, order: impl Iterator<Item = usize> + Clone, out: &mut Bytes) {
    for row in 0..rows {
        let letters = text.chars().zip(order.clone()).filter(|(_, other)| *other == row);
        letters.for_each(|(letter, _)| out.push_letter(letter));
    }
}

/// Puts back what [`sort`] did.
fn unsort(text: &str, order: impl Iterator<Item = usize> + Clone, out: &mut Bytes) {
    /// The most that a key gives.
    const ROWS: usize = 26;
    let mut lengths = [0; ROWS];
    text.chars().zip(order.clone()).for_each(|(_, row)| lengths[row] += 1);
    let mut rest = text.chars();
    let mut rows = lengths.map(|length| {
        let row = rest.clone();
        (0..length).for_each(|_| _ = rest.next());
        row
    });
    let letters = text.chars().zip(order).filter_map(|(_, row)| rows[row].next());
    letters.for_each(|letter| out.push_letter(letter));
}

/// Five letters, A for 0 and B for 1.
fn to_bacon(text: &str, out: &mut Bytes) {
    for byte in text.bytes() {
        if byte.is_ascii_alphabetic() {
            let place = byte.to_ascii_uppercase() - b'A';
            (0..5).rev().for_each(|bit| out.push(b'A' + (place >> bit & 1)));
        } else {
            out.push(byte);
        }
    }
}

/// Only letters count, wherever the spaces are. Five that are no letter, and what is left at the end, are a "?".
fn from_bacon(text: &str, out: &mut Bytes) {
    let bits = text.bytes().filter(u8::is_ascii_alphabetic).map(|byte| match byte.to_ascii_uppercase() {
        byte @ (b'A' | b'B') => Some(byte - b'A'),
        _ => None,
    });
    in_groups::<5>(bits, |bits| {
        let place = bits.into_iter().try_fold(0, |place, bit| Some(place << 1 | bit?));
        out.push(place.filter(|place| *place < 26).map_or(b'?', |place| b'A' + place));
    });
}

/// Only digits count.
fn from_polybius(text: &str, out: &mut Bytes) {
    let digits =
        text.bytes().filter(u8::is_ascii_digit).map(|digit| (b'1'..=b'5').contains(&digit).then(|| digit - b'1'));
    in_groups(digits, |pair| {
        out.push(if let [Some(row), Some(column)] = pair { b'A' + with_j(5 * row + column) } else { b'?' });
    });
}

/// What is missing in the last one is None.
fn in_groups<const SIZE: usize>(mut all: impl Iterator<Item = Option<u8>>, mut each: impl FnMut([Option<u8>; SIZE])) {
    while let Some(first) = all.next() {
        let mut group = [None; SIZE];
        group[0] = first;
        group[1..].iter_mut().for_each(|place| *place = all.next().flatten());
        each(group);
    }
}

fn playfair(is_to: bool, text: &str, word: &str, out: &mut Bytes) -> Result<(), Wrong> {
    /// What goes between two that are the same, and after a last one that is alone.
    const X: u8 = without_j(b'X' - b'A');
    let word = word.chars().filter_map(letter_of).map(without_j);
    if word.clone().next().is_none() {
        return Err(Wrong::KeyLetters);
    }
    let mut square = [0; 25];
    let mut count = 0;
    for place in word.chain(0..25) {
        if !square[..count].contains(&place) {
            square[count] = place;
            count += 1;
        }
    }
    let find = |letter: u8| square.iter().position(|other| *other == letter).map_or((0, 0), |at| (at / 5, at % 5));
    // One place to the right or down, or back again.
    let next = |place: usize| (place + if is_to { 1 } else { 4 }) % 5;
    let mut pair = |one: u8, other: u8| {
        let ((row, column), (other_row, other_column)) = (find(one), find(other));
        let places = if row == other_row {
            [(row, next(column)), (row, next(other_column))]
        } else if column == other_column {
            [(next(row), column), (next(other_row), column)]
        } else {
            [(row, other_column), (other_row, column)]
        };
        places.into_iter().for_each(|(row, column)| out.push(b'a' + with_j(square[5 * row + column])));
    };

    let mut letters = text.chars().filter_map(letter_of).map(without_j).peekable();
    if !is_to {
        let count = letters.clone().count();
        if count % 2 == 1 {
            return Err(Wrong::Alone(count));
        }
    }
    let pairs = iter::from_fn(|| {
        let one = letters.next()?;
        Some((one, if is_to { letters.next_if(|other| *other != one).unwrap_or(X) } else { letters.next()? }))
    });
    pairs.for_each(|(one, other)| pair(one, other));
    Ok(())
}
