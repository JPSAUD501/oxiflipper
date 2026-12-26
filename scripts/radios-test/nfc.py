#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/nfc_radio_test.rs in the emulator, and is the cards and the readers around its ST25R3916.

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
READER_V = ["field on", "wait 6000", f"v {frame('v', WHO_V)}", f"v256 {frame('v', WHO_V)}", "field off"]


def times(trial: Trial, state: str) -> int:
    """How often the chip was in it."""
    return sum(line.endswith(f" {state}") for line in trial.look_at("nfc", "states").splitlines())


def said(trial: Trial) -> list[str]:
    """What was said since the last time, without when and by whom."""
    lines = trial.look_at("nfc", "talk").splitlines()
    trial.give("nfc", "talk", "none")
    return [line.split(" ", 2)[2] for line in lines]


def others(trial: Trial) -> Iterator[tuple[str, object, object] | None]:
    while not times(trial, "ready"):
        yield
    trial.give("nfc", "cards", "\n".join(CARDS))
    yield "fields that came on before OK", times(trial, "field"), 0
    trial.press()
    while not times(trial, "waits"):
        yield
    yield "questions that the cards heard", len(said(trial)), 8

    # A reader for each kind of card that the chip can be. It comes when the chip waits for one.
    for turn, (kind, asks) in enumerate({"a": READER_A, "f": READER_F, "v": READER_V}.items(), start=1):
        # After each one it waits once more, until the example looks.
        while times(trial, "waits") < 2 * turn - 1:
            yield
        trial.give("nfc", "asks", "\n".join(asks))
        while trial.look_at("nfc", "asks"):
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
            for got in lines:
                line, moment = got.split(" @")
                yield "what ISO15693's reader heard", line, CARDS[-1]
                late = int(moment) - 4352
                yield "how late, where a reader takes 32 cycles", late if abs(late) > 32 else 0, 0

    yield "what the data sheet forbids", trial.look_at("nfc", "misuse"), ""


if __name__ == "__main__":
    sys.exit(judge(__doc__, others))
