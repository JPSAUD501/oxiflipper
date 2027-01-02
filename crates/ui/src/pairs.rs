// SPDX-License-Identifier: GPL-3.0-only

//! Written by `scripts/pairs.py`, which knows how to choose them.

use oxiflipper_packed::{Pairs, pairs};

/// The letters that the words in the firmware have most often beside each other, in both languages.
pub static PAIRS: Pairs = pairs![
    "\u{a}\u{a0}ÉÚáãçéêíóôõú";
    "e" " ", "a" "r", "o" " ", "t" " ", "s" " ", "e" "r", "i" "n", "a" " ", "s" "t", "t" "h", "o" "n", "a" "l", "d" "o",
    "a" "n", "o" "r", "ã" "o ", "c" "ar", "e" "m", "e" "n", "e" "t", "e" "l", "in" "g", "i" "r", "n" "o", "o" "u",
    "a" "g", "e" "d", "o" "m", "i" "t", "q" "u", "i" "s ", "er" " ", "e" "s", "ar" " ", "y" " ", "l" "i", "d" "e ",
    "r" "e", "th" "e ", "d" "i", "I" "t ", "a" "t", "v" "o", "a" "do", "i" "t ", "l" "o", "u" "m", "car" "d", "u" "s",
    "a" "v", "a" "b", "car" "t", "i" "l", "N" "o", "S" "D", "T" "h", "a" "s", "i" "s", "a" "d", "a" "in", "c" "o",
    "o" "p", "t" "r", "ã" "o", "e" "s ", "e" "st", " " "the ", "O" " ", "a" "s ", "qu" "i", "t" "er", "." " ",
    "N" "ão ", "p" "ar", "Th" "e ", "a" "c", "or" " ", "p" "p", " " "f", "d" "e", "e" "c", "c" "om", "in" " ",
    "no" "t ", "um" " ", "á" " ", "A" "l", "P" "ar", "ag" "ain", "d" " ", "i" "c", "a" "y", "em" " ", "li" "pp",
    "o" "l", "t" "e ", "t" "u", "d" "o ", "de " "no", "e" "t ", "g" "o", "l" " ", "p" "ag", "ar" "qui", "b" "r",
    "r" "i", "th" "ing", "v" "o ", " " "card", "F" "lipp", "No" "t ", "cart" "ão ", "e" "i", "el" "et", "n" "o ",
    "o" "f", "s" "co", "SD" " card", "a" "m", "ar" "t", "de no" "vo", "g" "o ", "i" "on", "w" " ", "C" "on",
    "Flipp" "er ", "c" "ab", "c" "h", "er" "e", "m" "a", "o" "th", "on" "e ", "r" "e ", "ó" "di", "I" "n", "R" "e",
    "T" "r", "as" "sco", "ay" "s ", "l" "e", "l" "u", "n" "ão ", "ou" " ", "par" "a ", "s" "e", "t" "o ",
];
