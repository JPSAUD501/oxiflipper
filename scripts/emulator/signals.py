# SPDX-License-Identifier: GPL-3.0-only
"""What the trials share that play the other side of a card or of a key: captures, what a timer did, and a reader of 1-Wire."""

import re
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

Pulses = list[int]
"""Lengths, which are negative while the pin is low or the light is off."""


def joined(pulses: Pulses) -> Pulses:
    row: Pulses = []
    for pulse in pulses:
        if row and (row[-1] > 0) == (pulse > 0):
            row[-1] += pulse
        elif pulse:
            row.append(pulse)
    return row


def without_ends(pulses: Pulses) -> Pulses:
    """From the first high pulse to the last one. Nobody can tell how long the lows around them are."""
    row = joined(pulses)
    first = 0 if row and row[0] > 0 else 1
    return row[first : len(row) - (row[-1] < 0)] if len(row) > first else []


def golden(name: str) -> Iterator[tuple[str, list[tuple[str, str]]]]:
    text = (ROOT / f"crates/golden/recorded/{name}.golden").read_text()
    for part in re.split(r"^\[", text, flags=re.M)[1:]:
        head, *lines = part.splitlines()
        yield head[:-1], [tuple(line.split(": ", 1)) for line in lines if ": " in line]


def unpack(text: str) -> Pulses:
    """As crates/golden/src/pulses.rs has it."""
    lengths, _, order = text.partition(" / ")
    numbers = [int(word) for word in lengths.split()]
    if not order:
        return numbers
    order = re.sub(r"\((\w+)\)(\d+)( |$)", lambda found: found[1] * int(found[2]), order)
    digits = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
    return [numbers[digits.index(digit)] for digit in order]


def whole_round(text: str) -> Pulses:
    """Of a card, which goes from its end to its start."""
    round_ = joined(unpack(text))
    if (round_[0] > 0) == (round_[-1] > 0):
        round_[0] += round_.pop()
    return round_


def off_round(heard: Pulses, round_: Pulses) -> int | None:
    """How far the pulses are off at most from a signal that goes round and round, wherever it began."""
    if len(heard) < 2 * len(round_):
        return None
    best = None
    for start in range(len(round_)):
        if (heard[0] > 0) != (round_[start] > 0):
            continue
        off = 0
        for at, pulse in enumerate(heard):
            off = max(off, abs(pulse - round_[(start + at) % len(round_)]))
            if off > 1:
                break
        else:
            best = off if best is None else min(best, off)
    return best


class Turn:
    """What a timer does from one time that it goes around to the next, in beats of the clock or in ticks from outside."""

    def __init__(self, line: str):
        timer, self.what, at, *registers = line.split()
        self.timer, self.at = int(timer), int(at)
        words = [int(word, 16) for word in registers]
        self.cr1, self.ccmr1, self.ccmr2, self.ccer, self.psc, self.arr, self.rcr, self.rep, *compare, self.bdtr = words
        self.compare = compare

    @property
    def is_on(self) -> bool:
        return bool(self.cr1 & 1)

    @property
    def wave(self) -> int:
        return (self.arr + 1) * (self.psc + 1)

    @property
    def length(self) -> int:
        return self.wave * (self.rep + 1)

    def carrier(self, channel: int) -> int:
        """All of it on or off, by the mode of the channel: PWM 2 or forced off."""
        mode = (self.ccmr2 if channel == 3 else self.ccmr1) >> 4 & 7
        assert mode in (0b111, 0b100), f"a mode that nobody asked for: {mode}"
        return self.length if mode == 0b111 else -self.length

    def level(self, channel: int, is_low_at_rest: bool) -> Pulses:
        rest = min(self.compare[channel - 1], self.arr + 1) * (self.psc + 1)
        sign = -1 if is_low_at_rest else 1
        return [sign * rest, -sign * (self.wave - rest)]


def played(turns: list[Turn]) -> list[Turn]:
    """The turns of one timer while it ran. The one that it starts with was put there by hand before."""
    row, now, is_on = [], None, False
    for turn in turns:
        if turn.what == "u":
            now = turn
            if turn.is_on:
                row.append(turn)
        elif turn.is_on and not is_on and now:
            now.at = turn.at
            row.append(now)
        is_on = turn.is_on
    return row


def written(byte: int, one: Pulses, zero: Pulses) -> Pulses:
    return [part for bit in range(8) for part in (one if byte >> bit & 1 else zero)]


@dataclass(frozen=True)
class Speed:
    """How a reader of 1-Wire works, in microseconds."""

    before: Pulses
    """What is on the wire before its first reset."""
    reset: int
    rest: int
    """After the reset, in which it hears who is there."""
    one: Pulses
    zero: Pulses
    look: int
    """How long after it pulled the wire it looks at a bit."""
    presence: int
    """The same after a reset, for who is there."""


# The shortest and the longest that a reader may take: a reset, a one, a zero, and the start of a bit it reads. Then one at
# overdrive speed, with the times of upstream's own, which looks at a bit 2 us after it pulled the wire.
SPEEDS = {
    "a fast reader": Speed([100], 480, 480, [-1, 60], [-60, 1], 15, 68),
    "a slow one": Speed([100], 960, 480, [-15, 55], [-120, 10], 15, 68),
    "one at overdrive speed": Speed(
        [100, -480, 480, *written(0x3C, [-6, 64], [-60, 10])], 70, 49, [-1, 8], [-8, 3], 2, 9
    ),
}


class Reader:
    """One that asks by the clock: a reset, and then a command that is sent and how many bytes it reads after it, again and
    again. `None` is another reset."""

    def __init__(self, speed: Speed, *steps: tuple[list[int], int] | None):
        self.speed = speed
        self.line = list(speed.before)
        self.resets, self.bits = [], []
        for step in (None, *steps):
            if step is None:
                self.line += [-speed.reset, speed.rest]
                self.resets.append(self._at(len(self.line) - 1))
                continue
            sent, count = step
            for byte in sent:
                self.line += written(byte, speed.one, speed.zero)
            for _ in range(8 * count):
                self.bits.append(len(self.line))
                self.line += speed.one

    def _at(self, pulse: int) -> int:
        return sum(map(abs, self.line[:pulse]))

    @property
    def signal(self) -> str:
        """As the emulator takes it."""
        return ",".join(map(str, self.line))

    def hear(self, said: str) -> None:
        """`said` is when the device pulled the wire and let it go, as the emulator has it."""
        moves = [(int(at) / 1000, level == "1") for at, level in (part.split() for part in said.split(",") if part)]
        pulls = [(moves[at][0], moves[at + 1][0]) for at in range(0, len(moves) - 1, 2)]
        self.here = [
            [(low - reset, high - reset) for low, high in pulls if reset <= low < reset + self.speed.rest]
            for reset in self.resets
        ]
        """How long after each reset it said that it is there, and until when."""
        bits, self.latest, self.shortest = [], 0.0, 1e9
        for first in self.bits:
            at, low, high = self._at(first), self.line[first], self.line[first + 1]
            mine = [pull for pull in pulls if at <= pull[0] < at + abs(low) + high]
            bits.append(0 if any(pull[0] <= at + self.speed.look < pull[1] for pull in mine) else 1)
            for pull in mine:
                self.latest, self.shortest = max(self.latest, pull[0] - at), min(self.shortest, pull[1] - at)
        self.read = bytes(sum(bit << place for place, bit in enumerate(bits[at : at + 8])) for at in range(0, len(bits), 8))

    @property
    def is_told(self) -> bool:
        """After each reset somebody is there, once, while it looks."""
        return all(len(here) == 1 and here[0][0] <= self.speed.presence < here[0][1] for here in self.here)

    @property
    def presence(self) -> str:
        return ", ".join(f"after {low:.1f} us, for {high - low:.1f} us" for here in self.here for low, high in here)
