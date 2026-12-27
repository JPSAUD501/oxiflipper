# SPDX-License-Identifier: GPL-3.0-only
"""Writes frames as the properties `cards` and `asks` of the emulator's NFC chip want them: how many bits, and their bytes
in hexadecimal, with the checksum that the technology has."""

from collections.abc import Iterator


def checksum(technology: str, data: bytes) -> bytes:
    """ISO14443-3 for `a` and `b`, ISO15693-3 for `v`, which has the one of `b`, and JIS X 6319-4 for `f`."""
    if technology == "f":
        crc = 0
        for byte in data:
            crc ^= byte << 8
            for _ in range(8):
                crc = (crc << 1 ^ (0x1021 if crc & 0x8000 else 0)) & 0xFFFF
        return crc.to_bytes(2, "big")
    crc = 0x6363 if technology == "a" else 0xFFFF
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = crc >> 1 ^ (0x8408 if crc & 1 else 0)
    return (crc if technology == "a" else crc ^ 0xFFFF).to_bytes(2, "little")


def bits(data: bytes, first: int = 0, last: int | None = None) -> str:
    """Some of the bits, from the lowest one of the first byte on, and nothing after them."""
    last = len(data) * 8 if last is None else last
    number = int.from_bytes(data, "little") >> first & (1 << last - first) - 1
    count = last - first
    return f"{count} {number.to_bytes((count + 7) // 8, 'little').hex().upper()}"


def frame(technology: str, data: bytes) -> str:
    """Whole bytes, with the checksum after them."""
    return bits(data + checksum(technology, data))


def choosing(*numbers: bytes, atqa: bytes, sak: int, level: int = 0x93) -> Iterator[str]:
    """What cards of type A with these numbers of four bytes answer until one is chosen, whichever way a reader goes. All
    of them answer at once, so they collide where they differ. None remembers what was said to it: a card that was sent to
    sleep answers again. `level` is what the reader asks with: a number of seven bytes has a second half, at 0x95."""
    for question in ("7 26", "7 52"):
        yield f"a {question} > {bits(atqa)}"
    whole = []
    for number in numbers:
        check = number[0] ^ number[1] ^ number[2] ^ number[3]
        whole.append(number + bytes([check]))
    for known in range(33):
        starts = {bits(each, 0, known) if known else "" for each in whole}
        for start in sorted(starts):
            there = [each for each in whole if (bits(each, 0, known) if known else "") == start]
            count = bytes([0x20 + known // 8 * 0x10 + known % 8])
            question = bytes([level]) + count + there[0][: (known + 7) // 8]
            answers = " + ".join(bits(each, known) for each in there)
            yield f"a {bits(question, 0, 16 + known)} > {answers}"
    for each in whole:
        yield f"a {frame('a', bytes([level, 0x70]) + each)} > {frame('a', bytes([sak]))}"
