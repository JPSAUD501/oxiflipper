// SPDX-License-Identifier: GPL-3.0-only

//! Written by `scripts/pairs.py`, which knows how to choose them.

use oxiflipper_packed::{Pairs, pairs};

/// The letters that the help of the commands has most often beside each other.
pub(crate) static PAIRS: Pairs = pairs![
    "\u{a}\u{d}\u{1b}";
    " " " ", "  " "  ", "0" "0", "s" " ", "    " "    ", "00" "00", "e" " ", "t" "h", " " "0000", "th" "e ", " " "<",
    "o" "r", "a" "r", "\u{d}" "\u{a}", "        " "        ", "," " ", "    " " 0000", "n" "d", "or" " ", "t" " ",
    "o" "w", "    " "  ", ">" " <", "i" "n", "t" "e", "h" "ow", "s" ">", "s " "a", ", " "or ", "s " "the ", "t" "o",
    "      " "0000", " " "\u{d}\u{a}", "a" "t ", "s" "e", "s " "w", " " "the ", "  " " 0000", "<" "c", "<c" "m",
    "<cm" "d", "> <" "ar", "> <ar" "g", "> <arg" "s>", "[" "-", "i" "l", "r" "e", "  " " \u{d}\u{a}", "S" "how",
    "a" "d", "a" "nd", "d" "e", "h" "at ", "     0000" "0", "<cmd" "> <args>", "R" "e", "a" "l", "a" "y", "c" "o",
    "e" "m", "i" "s ", "s " "i", "\u{d}\u{a}" "                ", " " "[-", " " "a", "   \u{d}\u{a}" "   0000",
    "ar" "d", "de" "v", "dev" "i", "devi" "c", "e" "r", "e" "y", "k" "ey", "o" "f", "o" "n", "s w" "hat ", "u" "n",
    "    " " ", ">" "]", "and" " ", "c" "ard", "c" "h", "i" "s", " " "C", " " "f", "     " "00", "Re" "ad", "a" "c",
    "b" "l", "il" "e", "m" "m", "p" "e", "s" "t", "s " "th", "s i" "t", "s th" "em", "t" "r", "w" "r", " " "is ",
    "    " "0000", "      0000" "0", " <" "p", " C" "tr", " Ctr" "l", " Ctrl" "+", " Ctrl+" "C", ", or " "se", "." ".",
    "Read" "s a", "Show" "s what ", "[" "<", "a" "t", "devic" "e ", "e" "l", "f" "re", "i" "g", "i" "te",
    "il" " Ctrl+C", "r" "o", "s" "|", "t" "il Ctrl+C", "t" "s a", "te" "r", "un" "til Ctrl+C", "wr" "ite",
];
