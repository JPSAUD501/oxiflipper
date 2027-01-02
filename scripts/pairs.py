#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Chooses the pairs of letters that the words in the firmware are written with: crates/packed/src/pairs.rs.

    scripts/pairs.py    writes the pairs of crates/ui and crates/console anew, from the words that the source has now

The words of a person and the help of the commands have pairs of their own: together they would take more. Nothing breaks
when nobody runs this after a change of words: they only take a few bytes more than they could. A letter that is in none
of them yet, such as "ü", does need it, and the compiler says so.
"""

import collections
import itertools
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
HEAD = """// SPDX-License-Identifier: GPL-3.0-only

//! Written by `scripts/pairs.py`, which knows how to choose them.

use oxiflipper_packed::{Pairs, pairs};

/// The letters that %s most often beside each other%s.
%s static PAIRS: Pairs = pairs![
"""
# As many as there are bytes for.
MOST = 160
# The console shows a pair at a time, and has room for this on the way.
LONGEST = 32
WIDTH = 120

TEXT = r'"((?:[^"\\]|\\.)*)"'
BOTH = re.compile(r"Both\(\s*" + TEXT + r",\s*" + TEXT + r",?\s*\)")
NAMED = re.compile(r"\bconst ([A-Z_0-9]+): Both =\s*(Both\([^;]*\));")
LIST = re.compile(r"\balways! \{\n(.*?)\n\}", re.S)
ENTRY = re.compile(r"([A-Z_0-9]+) =\s*(Both\(.*?\)|[\w:]+)(?:\.words)?,\n", re.S)


TEXTS = re.compile(TEXT, re.S)
CONSTANT = re.compile(r"\bconst ([A-Z_0-9]+): &str = (.*?);\n", re.S)
COMMANDS = re.compile(r"\bcommands!\[\n(.*?)\n\];", re.S)
ROW = re.compile(rf"\bRow::new\(\s*{TEXT},\s*(?:{TEXT}|(\w+)),\s*{TEXT},?\s*\)", re.S)
GREETING = re.compile(r"\.opens\(\s*\w+,\s*(?:" + TEXT + r"|(\w+)),?\s*\)", re.S)


def said(text):
    text = re.sub(r"\\\n\s*", "", text)
    text = re.sub(r"\\u\{([0-9a-f]+)\}|\\x([0-9a-f]{2})", lambda found: chr(int(found[1] or found[2], 16)), text)
    for letter, written in {"\n": "n", "\r": "r", "\t": "t", '"': '"', "\\": "\\"}.items():
        text = text.replace("\\" + written, letter)
    return text


def words(sources):
    """All that the lists say, as often as it is in the firmware."""
    named = {name: words for source in sources for name, words in NAMED.findall(source)}
    for source in sources:
        for words in LIST.findall(source):
            for _, entry in ENTRY.findall(words):
                both = BOTH.match(entry if entry.startswith("Both") else named.get(entry.split("::")[-1], ""))
                if both:
                    english, portuguese = said(both[1]), said(both[2])
                    yield english
                    if portuguese != english:
                        yield portuguese


def help_of_commands(sources):
    """What goes after a command, what it does, and what is said first in a command line that it opens."""

    def constants(source):
        return {name: "".join(map(said, TEXTS.findall(text))) for name, text in CONSTANT.findall(source)}

    shared = {name: text for source in sources for name, text in constants(source).items()}
    for source in sources:
        named = shared | constants(source)
        for commands in COMMANDS.findall(source):
            for _, usage, name, about in ROW.findall(commands):
                yield from (named[name] if name else said(usage), said(about))
            for text, name in GREETING.findall(commands):
                yield named[name] if name else said(text)


def choose(texts):
    """Always the two that are beside each other most often, which are one from then on."""
    texts = [list(text) for text in texts]
    letters = "".join(sorted({letter for text in texts for letter in text if not " " <= letter <= "~"}))
    pairs = {}

    def fits(pair):
        return pair not in pairs and len(pair) <= LONGEST

    while len(letters) + len(pairs) < MOST:
        beside = collections.Counter(pair for text in texts for pair in itertools.pairwise(text))
        (one, other), count = min(
            ((pair, count) for pair, count in beside.items() if fits("".join(pair))),
            key=lambda found: (-found[1], found[0]),
        )
        # It takes two bytes itself.
        if count < 4:
            break
        pairs[one + other] = one, other
        for text in texts:
            at = 0
            while at + 1 < len(text):
                if text[at] == one and text[at + 1] == other:
                    text[at : at + 2] = [one + other]
                at += 1
    return letters, pairs.values()


def quoted(text):
    letters = (letter if letter.isprintable() else f"\\u{{{ord(letter):x}}}" for letter in text)
    return '"' + "".join(letters).replace('"', '\\"') + '"'


def write(path, head, texts):
    letters, pairs = choose(texts)
    lines, line = [f"    {quoted(letters)};"], "   "
    for one, other in pairs:
        pair = f" {quoted(one)} {quoted(other)},"
        if len(line) + len(pair) > WIDTH:
            lines.append(line)
            line = "   "
        line += pair
    (ROOT / path).write_text(HEAD % head + "\n".join([*lines, line]) + "\n];\n")


def main():
    sources = [path.read_text() for folder in ("crates", "areas") for path in sorted(ROOT.glob(f"{folder}/*/src/**/*.rs"))]
    head = "the words in the firmware have", ", in both languages", "pub"
    write("crates/ui/src/pairs.rs", head, words(sources))
    head = "the help of the commands has", "", "pub(crate)"
    write("crates/console/src/pairs.rs", head, help_of_commands(sources))


if __name__ == "__main__":
    main()
