# SPDX-License-Identifier: GPL-3.0-only
"""What crates/kept writes, for trials that look into the flash or damage it: a ring of pages, and in them one part after the
other. A value is one part, or several where a page ended in the middle of it."""

import re
import struct
import zlib
from collections.abc import Iterable
from pathlib import Path
from typing import NamedTuple

PAGE = 4096
BLANK = b"\xff" * 8
MEMORY = (Path(__file__).resolve().parents[2] / "firmware/memory.x").read_text()


def region(name: str) -> slice:
    """Where it is in the flash."""
    found = re.search(rf"^ *{name} *: *ORIGIN = 0x08(\w+), LENGTH = (\d+)K$", MEMORY, re.MULTILINE)
    assert found, name
    start = int(found[1], 16)
    return slice(start, start + int(found[2]) * 1024)


STORE = region("STORE")
COUNT = (STORE.stop - STORE.start) // PAGE


class Part(NamedTuple):
    """One that is whole, and where it is in the flash."""

    at: int
    number: int
    """Of the value, as in firmware/src/ports/store/table.rs."""
    bytes: bytes
    """The first one of a value is its version."""
    head: int

    @property
    def end(self) -> int:
        return self.at + 8 + -(-len(self.bytes) // 8) * 8


def part(head: int, value: bytes) -> bytes:
    rest = struct.pack("<I", head) + value + bytes(-len(value) % 8)
    return struct.pack("<I", zlib.crc32(rest)) + rest


def whole(number: int, value: bytes) -> bytes:
    """A value in one part, with its version."""
    return part(3 << 30 | number << 25 | 1 << 24 | len(value), value)


def name(page: int, back: int) -> bytes:
    """What a page starts with, twice: its number, and how many before it count too."""
    word = struct.pack("<I", page << 8 | back)
    return word + struct.pack("<I", zlib.crc32(b"OXK2" + word))


def counting(flash: bytes) -> list[int]:
    """Where the pages start that count, the oldest first."""
    found = [(0, 0)]
    for start in range(STORE.start, STORE.stop, PAGE):
        for at in start, start + 8:
            word = struct.unpack_from("<I", flash, at)[0]
            if flash[at : at + 8] == name(word >> 8, word & 0xFF):
                found.append((word >> 8, word & 0xFF))
    page, back = max(found)
    return [STORE.start + number % COUNT * PAGE for number in range(page - back, page + 1)] if page else []


def parts(flash: bytes, starts: Iterable[int] | None = None) -> list[Part]:
    """All that is whole in these pages, the oldest first, also what does not count anymore. Without any it is for those that
    count."""
    found = []
    for start in counting(flash) if starts is None else starts:
        at = start + 16
        while at < start + PAGE:
            total, head = struct.unpack_from("<II", flash, at)
            one = Part(at, head >> 25 & 31, flash[at + 8 : at + 8 + (head & 0xFFF)], head)
            if head >> 30 == 3 and one.end <= start + PAGE and zlib.crc32(flash[at + 4 : one.end]) == total:
                found.append(one)
                at = one.end
            else:
                at += 8
    return found


def end_of(flash: bytes) -> int:
    """The first piece behind all that was written."""
    start = counting(flash)[-1]
    pieces = range(start, start + PAGE, 8)
    return next(at + 8 for at in reversed(pieces) if flash[at : at + 8] != BLANK)
