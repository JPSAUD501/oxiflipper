#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/subghz_radio_test.rs in the emulator, is what is on the air around its CC1101, and breaks it.

    cargo firmware --example subghz_radio_test
    subghz.py target/thumbv7em-none-eabihf/release/examples/subghz_radio_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It ends with 0 when all is right, 1 when something is not,
and 4 when the emulator did not run. Nothing here is a radio: the signals are numbers that this writes and reads.
docs/architecture/emulator.md has all that the chip there can be told and asked.
"""

import sys
from collections.abc import Iterator
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import Trial, judge

FREQUENCY, ELSEWHERE = 433_920_000, 868_350_000
# What both sides say, as in the example.
HEARD = "500,-1000,1500,-500,300,-700,2000"
SENT, TIMES = [400, -800, 1200, -400, 400, -1600, 800, -1000], 400
PACKET, ANSWER, LONG = b"from the other side", b"and back to it", b"Z" * 61
DROPS = 60

FAULTS = "absent", "no-lock", "mute", "stuck"
# The chip only finds out that it cannot listen again when it has to, after a packet.
GOOD = "good"
BAD = "bad"
WHILE_LISTENING = {"absent": None, "no-lock": GOOD, "mute": BAD, "stuck": None}
WHILE_SENDING = "absent", "stuck"

Known = Iterator[tuple[str, object, object] | None]


def with_length(packet: bytes) -> str:
    return (bytes([len(packet)]) + packet).hex().upper()


def states(trial: Trial) -> list[tuple[int, str]]:
    """What the chip did, each with the nanosecond at which it began."""
    lines = (line.split() for line in trial.look_at("subghz", "states").splitlines())
    return [(int(at), state) for at, state in lines]


def times(trial: Trial, wanted: str) -> int:
    """How often the chip was in this state."""
    return [state for _, state in states(trial)].count(wanted)


def is_now(trial: Trial, wanted: str) -> bool:
    known = states(trial)
    return bool(known) and known[-1][1] == wanted


def say(trial: Trial, packet: str) -> Known:
    trial.give("subghz", "packet", packet)
    while trial.look_at("subghz", "packet"):
        yield


def air(trial: Trial) -> Known:
    while not is_now(trial, "RX"):
        yield
    trial.give("subghz", "rx", f"@{FREQUENCY},{HEARD}")
    while not trial.found("pulses that came as they were given") or not is_now(trial, "RX"):
        yield
    trial.give("subghz", "signal", "-62 33")
    # One with a wrong checksum, one for another frequency and one that is too long, and then the ones that it waits for.
    yield from say(trial, f"bad,{with_length(PACKET)}")
    yield from say(trial, f"@868350000,{with_length(PACKET)}")
    yield from say(trial, f"@{FREQUENCY},{with_length(LONG + LONG[:1])}")
    yield from say(trial, f"@{FREQUENCY},{with_length(PACKET)}")
    yield from say(trial, f"@{FREQUENCY},{with_length(LONG)}")
    yield from say(trial, f"@{ELSEWHERE},{with_length(ANSWER)}")

    while not trial.found("it waits before it sends packets"):
        yield
    yield "packets that went out before OK", trial.look_at("subghz", "sent"), ""
    trial.press()
    while not trial.found("it waits before it sends a signal"):
        yield
    for wanted in ANSWER, LONG, LONG[:1]:
        sent = trial.look_at("subghz", "sent").splitlines()
        yield "a packet that went out", f"@{FREQUENCY},{with_length(wanted)}" in [near(line) for line in sent], True
    yield "signals that went out before OK", times(trial, "TX") - 3, 0
    trial.press()
    while not trial.found("the chip had no trouble"):
        yield
    # The silence at the end is not on the air.
    wanted = (SENT * TIMES)[:-1]
    sent = [int(pulse) for pulse in trial.look_at("subghz", "tx").split(",")[1:]]
    yield "the pulses that went out", len(sent), len(wanted)
    yield "those that are off by more than one", sum(abs(a - b) > 1 for a, b in zip(sent, wanted)), 0
    yield "what joins the antenna after it", trial.look_at("subghz", "antenna"), "isolated"

    trial.give("subghz", "states", "none")
    trial.press()
    while not trial.found("a chip that nobody stopped is put to rest"):
        yield
    known = states(trial)
    rests = [end - start for (start, state), (end, _) in zip(known, known[1:]) if state == "SLEEP"]
    yield "how often the chip slept after a job was dropped", sum(rest > 4_500_000 for rest in rests), DROPS
    yield "and after nobody stopped it", known[-1][1], "SLEEP"
    yield "what joins the antenna after it", trial.look_at("subghz", "antenna"), "isolated"
    yield "what the data sheet forbids", trial.look_at("subghz", "misuse"), ""

    for fault in FAULTS:
        trial.give("subghz", "fault", fault)
        trial.press()
        while not trial.found(f"{fault}: check, listen, send, packet"):
            yield
        trial.give("subghz", "fault", "none")
        trial.press()
        while not trial.found(f"{fault}: over, and it listens"):
            yield
        yield "and it rests", states(trial)[-1][1], "SLEEP"
    for fault, packet in WHILE_LISTENING.items():
        trial.give("subghz", "states", "none")
        trial.press()
        while not is_now(trial, "RX"):
            yield
        trial.give("subghz", "fault", fault)
        if packet:
            what = "bad," if packet == BAD else ""
            trial.give("subghz", "packet", f"{what}{with_length(PACKET)}")
        elif fault == "stuck":
            trial.press()
        while not trial.found(f"{fault}: while it listens, and to stop"):
            yield
        if fault != "absent":
            yield "and it rests", states(trial)[-1][1], "SLEEP"
        trial.give("subghz", "fault", "none")
    for fault in WHILE_SENDING:
        trial.give("subghz", "states", "none")
        trial.press()
        while not is_now(trial, "TX"):
            yield
        trial.give("subghz", "fault", fault)
        if fault == "stuck":
            trial.press()
        while not trial.found(f"{fault}: while it sends"):
            yield
        if fault != "absent":
            yield "and it rests", states(trial)[-1][1], "SLEEP"
        trial.give("subghz", "fault", "none")
    yield "what the data sheet forbids of a broken chip", trial.look_at("subghz", "misuse"), ""


def near(line: str) -> str:
    """The chip has its frequency in steps of 397 Hz."""
    frequency, _, packet = line.removeprefix("@").partition(",")
    return f"@{FREQUENCY if abs(int(frequency) - FREQUENCY) < 400 else frequency},{packet}"


if __name__ == "__main__":
    sys.exit(judge(__doc__, air))
