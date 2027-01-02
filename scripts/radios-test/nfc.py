#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/nfc_radio_test.rs in the emulator, is the cards and the readers around its ST25R3916, and breaks
it. Then it holds a tag to the parts of the area, pulls it away while they read and write it, and reads the one that they
are. At last they scan a card that leaves before the second part of that is there. It says how long an answer took.

    cargo modules --example nfc_radio_test
    nfc.py target/thumbv7em-none-eabihf/release/examples/nfc_radio_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It ends with 0 when all is right, 1 when something is not,
and 4 when the emulator did not run. Nothing here is a radio: what is said are lines that this writes and reads.
docs/architecture/emulator.md has all that the chip there can be told and asked.
"""

import sys
import time
from collections.abc import Iterator
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(SCRIPTS / "nfc-test"), str(SCRIPTS / "emulator")]
from frames import bits, choosing, frame  # noqa: E402
from run import answers, given, made  # noqa: E402
from trial import PATIENCE, NoEmulator, Trial, judge  # noqa: E402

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
"""It asks once in each of the two ways."""
READERS = {"a": ("type A", READER_A), "f": ("FeliCa", READER_F), "v": ("ISO15693", READER_V)}
LATE = 32
"""In cycles, what a reader of ISO15693 takes."""
NO_ANSWER = "the edges on the data line are no answer\n"
DROPS = 60
"""How many cards the example drops, each a little later than the one before."""

TAG, OTHER = bytes.fromhex("04112233445566"), bytes.fromhex("04A1B2C3D4E5F6")
"""The NTAG215 that is read, and the one that gets what is on it."""
FREE = range(4, 130)
"""The pages of one that are for whoever has it."""
WRITTEN = 20
"""After how many of them it is pulled away."""
COMES_AND_GOES = ["field on", "wait 6000", "a 7 26", f"a {bits(bytes([0x93, 0x20]))}", "field off"]
IN_TIME = 78
"""In microseconds. The first moment that ISO 14443-3 has for an answer is after 86. The rest is for what the emulator does
not count, such as a core that waits for its flash, and for the next change, which has to be seen before a reader sees it."""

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
    # Half of one is what a card leaves that is dropped while it answers by the wire.
    yield "what the data sheet forbids", trial.look_at("nfc", "misuse").replace(NO_ANSWER, ""), ""
    trial.give("nfc", "misuse", "none")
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
            for line, _, moment in (line.partition(" @") for line in lines):
                yield "what ISO15693's reader heard", line, CARDS[-1]
                yield f"after {moment} cycles, which is in time", abs(int(moment or 0) - 4352) <= LATE, True

    while not is_now(trial, "waits"):
        yield
    trial.give("nfc", "fault", "absent")
    while not trial.found("a chip that is gone while it is a card"):
        yield
    # Twice for each reader, to set the chip up and when the field came, and once for the last wait. A chip that waits for a
    # reader all day has nothing else on.
    yield "how often the oscillator started", states(trial).count("starts"), 2 * len(READERS) + 1
    yield "what the data sheet forbids", trial.look_at("nfc", "misuse"), ""
    trial.give("nfc", "fault", "none")
    trial.give("nfc", "cards", "none")
    yield from a_tag(trial)


def until(trial: Trial, what: str) -> Known:
    while not trial.found(what):
        yield


def with_pages(card: list[str], pages: dict[int, bytes]) -> list[str]:
    first = next(at for at, line in enumerate(card) if line.startswith("mem"))
    pages = {first + page: f"mem {data.hex(' ')}" for page, data in pages.items()}
    return [pages.get(at, line) for at, line in enumerate(card)]


def written(trial: Trial) -> dict[int, bytes]:
    """What the tag took since `talk` was emptied."""
    lines = [line.split(" ", 2)[2].partition(" > ") for line in trial.look_at("nfc", "talk").splitlines()]
    frames = [bytes.fromhex(asked.split()[-1]) for asked, _, answer in lines if answer.startswith("4 0A")]
    return {page: bytes(data[:4]) for command, page, *data in frames if command == 0xA2}


def a_tag(trial: Trial) -> Known:
    data = {page: bytes([page, 0xA5, page ^ 0xFF, 0x5A]) for page in FREE}
    tag, other = (made("ntag215", uid)[0].splitlines() for uid in (TAG, OTHER))
    tag = with_pages(tag, data)

    trial.give("nfc", "card", "\n".join(tag))
    trial.give("nfc", "talk", "none")
    trial.press()
    yield from until(trial, "a part reads a tag")
    lines = [line.partition(" @")[0] for line in said(trial)]
    trial.press()
    yield from until(trial, "many readings are stopped halfway")
    yield "and the chip rests", trial.look_at("nfc", "radio"), "idle"

    # From the middle of the same reading on, nothing answers.
    questions = [line.split(" > ")[0] for line in lines]
    gone = [f"{question} > -" for question in [*dict.fromkeys(questions), *["a 7 26", "a 7 52"] * 500]]
    trial.give("nfc", "card", "none")
    trial.give("nfc", "cards", "\n".join(lines[: len(lines) // 2] + gone))
    trial.press()
    yield from until(trial, "it is pulled away while a part reads it")
    trial.give("nfc", "cards", "none")
    trial.give("nfc", "card", "\n".join(tag))
    yield from until(trial, "and is read when it is back")

    trial.give("nfc", "card", "\n".join(other))
    trial.give("nfc", "talk", "none")
    trial.press()
    end = time.monotonic() + PATIENCE
    while len(written(trial)) < WRITTEN:
        if time.monotonic() > end:
            raise NoEmulator("nobody writes to the tag")
    trial.give("nfc", "card", "none")
    has = written(trial)
    yield from until(trial, "it is pulled away while a part writes it")
    yield f"it has {len(has)} pages of {len(FREE)} by then, which is not all", len(has) < len(FREE), True
    trial.give("nfc", "card", "\n".join(with_pages(other, has)))
    yield from until(trial, "a part reads what was written")
    yield "what the data sheet forbids", trial.look_at("nfc", "misuse"), ""

    trial.give("nfc", "card", "none")
    trial.give("nfc", "asks", "\n".join(COMES_AND_GOES * 200))
    trial.press()
    yield from until(trial, "many tags that a part is are stopped")
    trial.give("nfc", "asks", "\n".join(["field off", *COMES_AND_GOES]))
    while trial.look_at("nfc", "asks"):
        yield
    record = Path(trial.scratch.name) / "record"
    trial.give("nfc", "record", str(record))
    before = trial.look_at("nfc", "tx")
    trial.give("nfc", "reader", "ntag")
    while (file := trial.look_at("nfc", "tx")) == before:
        yield
    trial.give("nfc", "record", "off")
    trial.press()
    wanted = given("ntag", "\n".join(with_pages(other, data))).splitlines()[1:]
    yield "a reader reads the same of what a part is", read(Path(file)) == wanted, True
    (slowest, length), question = answers(record.read_text())[0]
    yield f"{slowest:.1f} us for {length} bytes to {question} at most, which is in time", slowest < IN_TIME, True
    yield from until(trial, "a part is that tag until OK")
    yield "and the chip rests", trial.look_at("nfc", "radio"), "idle"
    yield "what the data sheet forbids", trial.look_at("nfc", "misuse"), ""
    yield from a_scan(trial, "\n".join(tag))


def a_scan(trial: Trial, tag: str) -> Known:
    """Every way in which a card answers. With commands, a second part comes for the rest of them."""
    card = made("desfire", OTHER)[0]
    trial.give("nfc", "card", tag)
    trial.press()
    yield from until(trial, "one part finds all that a tag is")
    trial.give("nfc", "card", card)
    trial.press()
    yield from until(trial, "it is pulled away before the second one is there")
    trial.give("nfc", "card", "none")
    trial.press()
    yield from until(trial, "and the first one looks for it again")
    trial.give("nfc", "card", card)
    yield from until(trial, "until it is back")
    yield "what the data sheet forbids", trial.look_at("nfc", "misuse"), ""


def read(file: Path) -> list[str]:
    import fe_nfc

    return fe_nfc.describe(fe_nfc.parse_nfc_text(file.read_text())).splitlines()[1:]


if __name__ == "__main__":
    sys.exit(judge(__doc__, others))
