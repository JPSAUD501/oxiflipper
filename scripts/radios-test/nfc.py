#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/nfc_radio_test.rs in the emulator, is the cards and the readers around its ST25R3916, and breaks
it.

    cargo firmware --example nfc_radio_test
    nfc.py target/thumbv7em-none-eabihf/release/examples/nfc_radio_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It ends with 0 when all is right, 1 when something is not,
and 4 when the emulator did not run. Nothing here is a radio: what is said are lines that this writes and reads.
docs/architecture/emulator.md has all that the chip there can be told and asked.
"""

import sys
from collections.abc import Iterator
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from frames import bits, choosing, frame
from trial import Trial, judge

# What both sides say, as in the example.
NUMBERS = bytes.fromhex("08123456"), bytes.fromhex("08123C56")
WHO_B, HERE_B = bytes.fromhex("050000"), bytes.fromhex("500102030400000000007185")
WHO_F = bytes.fromhex("0600FFFF0000")
HERE_F = bytes.fromhex("12010123456789ABCDEFFFFFFFFFFFFFFFFF")
WHO_V, HERE_V = bytes.fromhex("260100"), bytes.fromhex("0000785634120104E0")
LONG = bytes(range(150))
QUESTION, ANSWER = b"\x30from the reader", b"and back to it"
LETTER = b"\x05\xfetell"
REPLY = b"\x07\xffheard"

CARDS = [
    *choosing(*NUMBERS, atqa=bytes([0x04, 0x00]), sak=0x20),
    f"b {frame('b', WHO_B)} > {frame('b', HERE_B)}",
    f"f {frame('f', WHO_F)} > {frame('f', HERE_F)}",
    f"v {frame('v', LONG)} > {frame('v', LONG)}",
    f"v {frame('v', WHO_V)} > {frame('v', HERE_V)}",
]

NUMBER_A = bytes([0x08, 0x12, 0x34, 0x56, 0x78])
"""Of the card that the chip is, with the byte that checks it."""

READER_A = [
    "field on",
    "wait 6000",
    "a 7 26",
    f"a {bits(bytes([0x93, 0x20]))}",
    f"a {frame('a', bytes([0x93, 0x70]) + NUMBER_A)}",
    f"a {frame('a', QUESTION)}",
    f"a {frame('a', QUESTION)} bad",
    f"a {frame('a', bytes([0x50, 0x00]))}",
    "a 7 26",
    "a 7 52",
    "field off",
]
SAID_A = [
    f"a 7 26 > {bits(bytes([0x04, 0x00]))} @1172 itself",
    f"a {bits(bytes([0x93, 0x20]))} > {bits(NUMBER_A)} @1172 itself",
    f"a {frame('a', bytes([0x93, 0x70]) + NUMBER_A)} > {frame('a', bytes([0x20]))} @1172 itself",
    f"a {frame('a', QUESTION)} > {frame('a', ANSWER)}",
    f"a {frame('a', QUESTION)} > -",
    f"a {frame('a', bytes([0x50, 0x00]))} > -",
    "a 7 26 > -",
    f"a 7 52 > {bits(bytes([0x04, 0x00]))} @1172 itself",
]
READER_F = ["field on", "wait 6000", f"f {frame('f', WHO_F)}", f"f {frame('f', LETTER)}", "field off"]
READER_V = ["field on", "wait 6000", *[f"v {frame('v', WHO_V)}"] * 3, *[f"v256 {frame('v', WHO_V)}"] * 3, "field off"]
"""It asks more than once. The example hears of each pause in an interrupt, and while the clock of the tasks is being set
that one waits for up to 5 microseconds: then an answer is late, or a question is lost. The wires of the firmware capture
the pauses instead, and are not here."""
READERS = {"a": ("type A", READER_A), "f": ("FeliCa", READER_F), "v": ("ISO15693", READER_V)}
LATE = 32 + 68
"""In cycles, what a reader of ISO15693 takes, and those 5 microseconds."""
DROPS = 60
"""How many cards the example drops, each a little later than the one before."""



Known = Iterator[tuple[str, object, object] | None]


def states(trial: Trial) -> list[str]:
    """What the chip did."""
    return [line.split()[1] for line in trial.look_at("nfc", "states").splitlines()]


def is_now(trial: Trial, wanted: str) -> bool:
    return states(trial)[-1:] == [wanted]


def said(trial: Trial) -> list[str]:
    """What was said since the last time, without when and by whom."""
    lines = trial.look_at("nfc", "talk").splitlines()
    trial.give("nfc", "talk", "none")
    return [line.split(" ", 2)[2] for line in lines]


def others(trial: Trial) -> Known:
    while not trial.found("it is there, and is ready"):
        yield
    trial.give("nfc", "cards", "\n".join(CARDS))
    yield "fields that came on before OK", states(trial).count("field"), 0
    trial.press()
    while not trial.found("a long question to it, and a long answer"):
        yield
    yield "questions that the cards heard", len(said(trial)), 8

    while not trial.found("no field is there"):
        yield
    trial.give("nfc", "asks", "field on\nwait 200000\nfield off")
    while not trial.found("and goes"):
        yield
    trial.give("nfc", "fault", "absent")
    while not trial.found("and for the next job"):
        yield
    trial.give("nfc", "fault", "none")

    trial.give("nfc", "states", "none")
    trial.press()
    while not is_now(trial, "waits"):
        yield
    # Longer than all the cards that are dropped, after the first time that the field goes.
    trial.give("nfc", "asks", "\n".join((READER_A + READER_F + READER_V) * 200))
    while not trial.found("many cards are dropped"):
        yield
    yield "and the chip rests", states(trial)[-1], "rest"
    trial.give("nfc", "asks", "field off")
    while trial.look_at("nfc", "asks"):
        yield
    yield "the reader asked them", len(said(trial)) > DROPS / 2, True
    trial.give("nfc", "states", "none")
    trial.press()

    # A reader for each kind of card that the chip can be. It comes when the chip waits for one.
    for kind, (name, asks) in READERS.items():
        while not is_now(trial, "waits"):
            yield
        trial.give("nfc", "asks", "\n".join(asks))
        while not trial.found(f"choices as a card of {name}"):
            yield
        lines = said(trial)
        if kind == "a":
            line, _, moment = lines[3].partition(" @")
            lines[3] = line
            for got, wanted in zip(lines, SAID_A, strict=True):
                yield "what the reader heard", got, wanted
            # The chip answers at the first of the moments of type A that the firmware is ready for.
            yield "how far that was from such a moment", (int(moment) - 1172) % 128, 0
        elif kind == "f":
            chosen, answered = lines
            yield "what FeliCa's reader heard first", chosen.split(" @")[0], CARDS[-3]
            yield "in which slot", chosen.split(" @")[1], "32768 itself"
            yield "and then", answered.split(" @")[0], f"f {frame('f', LETTER)} > {frame('f', REPLY)}"
        else:
            answers = [line.split(" @") for line in lines if not line.endswith("> -")]
            yield "ISO15693's reader heard an answer to each kind of question", all(
                any(not line.endswith("> -") for line in kind) for kind in (lines[:3], lines[3:])
            ), True
            yield "and nothing else", {line for line, _ in answers}, {CARDS[-1]}
            late = [int(moment) - 4352 for _, moment in answers]
            yield "how many cycles late, when it is too many", [cycles for cycles in late if abs(cycles) > LATE], []

    while not is_now(trial, "waits"):
        yield
    trial.give("nfc", "fault", "absent")
    while not trial.found("a chip that is gone while it is a card"):
        yield
    # Twice for each reader, to set the chip up and when the field came, and once for the last wait. A chip that waits for a
    # reader all day has nothing else on.
    yield "how often the oscillator started", states(trial).count("starts"), 2 * len(READERS) + 1
    yield "what the data sheet forbids", trial.look_at("nfc", "misuse"), ""
    trial.press()


if __name__ == "__main__":
    sys.exit(judge(__doc__, others))
