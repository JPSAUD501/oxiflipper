#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/subghz_radio_test.rs in the emulator, and is what is on the air around its CC1101.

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

FREQUENCY = 433_920_000
# What both sides say, as in the example.
HEARD = "500,-1000,1500,-500,300,-700,2000"
SENT = "400,-800,1200,-400,400,-1600,800"
PACKET = b"from the other side"
ANSWER = b"and back to it"


def with_length(packet: bytes) -> str:
    return (bytes([len(packet)]) + packet).hex().upper()


def times(trial: Trial, state: str) -> int:
    """How often the chip was in it."""
    return sum(line.endswith(f" {state}") for line in trial.look_at("subghz", "states").splitlines())


def air(trial: Trial) -> Iterator[tuple[str, object, object] | None]:
    while not times(trial, "RX"):
        yield
    trial.give("subghz", "rx", f"@{FREQUENCY},{HEARD}")
    while times(trial, "RX") < 2:
        yield
    trial.give("subghz", "signal", "-62 33")
    # One with a wrong checksum, one for another frequency, and the one that it waits for.
    for wrong in ("bad,", "@868350000,"):
        trial.give("subghz", "packet", f"{wrong}{with_length(PACKET)}")
        while trial.look_at("subghz", "packet"):
            yield
    trial.give("subghz", "packet", f"@{FREQUENCY},{with_length(PACKET)}")

    while times(trial, "MANCAL") < 2 or trial.look_at("subghz", "packet"):
        yield
    yield "packets that went out before OK", times(trial, "TX"), 0
    trial.press()
    while times(trial, "TX_END") < 1:
        yield
    sent = trial.look_at("subghz", "sent").strip()
    yield "the packet that went out", sent.partition(",")[2], with_length(ANSWER)

    while times(trial, "MANCAL") < 3:
        yield
    yield "signals that went out before OK", times(trial, "TX"), 1
    trial.press()
    while times(trial, "TX_END") < 2:
        yield
    yield "the pulses that went out", trial.look_at("subghz", "tx").partition(",")[2], SENT

    while times(trial, "SLEEP") < 4:
        yield
    yield "what joins the antenna after it", trial.look_at("subghz", "antenna"), "isolated"
    yield "what the data sheet forbids", trial.look_at("subghz", "misuse"), ""


if __name__ == "__main__":
    sys.exit(judge(__doc__, air))
