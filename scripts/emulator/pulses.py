# SPDX-License-Identifier: GPL-3.0-only
"""Pulses, and what crates/golden has recorded of them."""

import re
from collections.abc import Iterator
from pathlib import Path

RECORDED = Path(__file__).resolve().parents[2] / "crates/golden/recorded"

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
    text = (RECORDED / f"{name}.golden").read_text()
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
