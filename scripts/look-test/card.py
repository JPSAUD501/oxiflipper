# SPDX-License-Identifier: GPL-3.0-only
"""The card of run.py: a few small themes, and animations that are easy to tell apart."""

import os
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import NoEmulator

FULL, OUTLINE = "full", "outline"


class Animation(NamedTuple):
    """Its pictures are 128 by 64 dots. Picture N has a bar of 8 dots at column 8 * N, so the display says which it is."""

    order: tuple[int, ...]
    passive: int
    active: int
    per_second: int
    cycles: int = 0
    bubble: str = ""

    def meta(self) -> str:
        lines = [
            "Filetype: Flipper Animation",
            "Version: 1",
            "",
            "Width: 128",
            "Height: 64",
            f"Passive frames: {self.passive}",
            f"Active frames: {self.active}",
            f"Frames order: {' '.join(map(str, self.order))}",
            f"Active cycles: {self.cycles}",
            f"Frame rate: {self.per_second}",
            "Duration: 3600",
            "Active cooldown: 0",
            "",
            f"Bubble slots: {bool(self.bubble):d}",
        ]
        if self.bubble:
            lines += ["", "Slot: 0", "X: 60", "Y: 4", f"Text: {self.bubble}", "AlignH: Left", "AlignV: Bottom"]
            lines += [f"StartFrame: {self.passive}", f"EndFrame: {self.passive + self.active * self.cycles}"]
        return "\n".join(lines) + "\n"

    def files(self) -> dict[str, bytes]:
        pictures = {f"frame_{number}.bm": b"\0" + bar(number) for number in set(self.order)}
        return {"meta.txt": self.meta().encode(), **pictures}


def bar(number: int) -> bytes:
    """The lowest bit of a byte is its first dot."""
    return b"".join(bytes(0xFF * (column == number) for column in range(16)) for _ in range(64))


def animations(**them: Animation) -> dict[str, bytes]:
    manifest = "Filetype: Flipper Animation Manifest\nVersion: 1\n"
    files = {}
    for name, animation in them.items():
        manifest += f"\nName: {name}\nMin butthurt: 0\nMax butthurt: 14\nMin level: 1\nMax level: 30\nWeight: 3\n"
        files |= {f"{name}/{file}": inside for file, inside in animation.files().items()}
    return {"manifest.txt": manifest.encode(), **files}


def font(codes: range, width: int) -> bytes:
    """Letters in the format of u8g2, each a full box that is 7 dots high."""

    def letter(code: int) -> bytes:
        bits, at = 0, 0
        dark = width * 7
        for number, count in ((width, 6), (7, 6), (32, 6), (32, 6), (32 + width + 1, 6), (0, 8), (dark, 8), (0, 1)):
            bits |= number << at
            at += count
        dots = bits.to_bytes((at + 7) // 8, "little")
        return bytes((code, 2 + len(dots))) + dots

    letters = [letter(code) for code in codes]
    start = {first: sum(len(it) for it in letters[: codes.index(first)]) for first in (65, 97)}
    head = bytes((len(letters) & 255, 0, 8, 8, 6, 6, 6, 6, 6)) + bytes(8)
    return head + struct.pack(">HHH", start[65], start[97], 0) + b"".join(letters) + bytes(2)


def fonts(width: int, codes: range = range(32, 127)) -> dict[str, bytes]:
    """Ours stay wherever these need more room than ours."""
    return {"Fonts/Primary.u8f": font(codes, width + 1), "Fonts/Secondary.u8f": font(codes, width)}


def icon(width: int, height: int, kind: str) -> bytes:
    rows = [
        sum(1 << x for x in range(width) if kind == FULL or x in (0, width - 1) or y in (0, height - 1))
        for y in range(height)
    ]
    return struct.pack("<II", width, height) + b"\0" + b"".join(row.to_bytes((width + 7) // 8, "little") for row in rows)


def under(folder: str, files: dict[str, bytes]) -> dict[str, bytes]:
    return {f"{folder}/{name}": inside for name, inside in files.items()}


SHOWER = Animation(order=(0, 1, 2, 3, 13, 14), passive=4, active=2, per_second=4, cycles=8, bubble="Rain")
POND = Animation(order=(12, 13), passive=2, active=0, per_second=2)

THEMES: dict[str, dict[str, bytes]] = {
    "Rain": {
        **fonts(3),
        "Icons/Archive/dir_10px.bmx": icon(10, 10, FULL),
        **under("Anims", animations(Shower=SHOWER)),
    },
    # With the most letters that a file can have, so it takes the longest.
    "Snow": {**fonts(2, range(32, 256)), "Fonts/BigNumbers.u8f": font(range(32, 256), 8), "Icons/Archive/dir_10px.bmx": icon(10, 10, OUTLINE)},
    "Broken": {**fonts(2), "Icons/Archive/dir_10px.bmx": icon(10, 10, FULL)[:12]},
    "Card held": fonts(1),
    "Flash held": fonts(1),
}


def put(image: Path, name: str, inside: bytes) -> None:
    """Another file in the place of the one that is there. Nobody may have the card in the meantime.

    The device knows it by its size and its date, and a date on a card counts in steps of two seconds. A quick computer
    gets here sooner than that, so this file is a minute younger.
    """
    with tempfile.NamedTemporaryFile() as file:
        file.write(inside)
        file.flush()
        later = time.time() + 60
        os.utime(file.name, (later, later))
        call("mcopy", "-o", "-m", "-i", str(image), file.name, f"::{name}")


def call(*them: str) -> None:
    try:
        subprocess.run(them, check=True, capture_output=True)
    except (OSError, subprocess.CalledProcessError) as error:
        raise NoEmulator(f"{them[0]}, which makes the card, did not work: {error}") from None


def make(path: Path, code: Path) -> None:
    """`code` is the folder with the pieces of this firmware."""
    files = {f"asset_packs/{name}/{file}": inside for name, them in THEMES.items() for file, inside in them.items()}
    files |= under("dolphin", animations(Pond=POND))
    files |= under("oxiflipper/parts", {piece.name: piece.read_bytes() for piece in code.glob("*.piece")})
    with path.open("wb") as image:
        image.truncate(64 << 20)
    with tempfile.TemporaryDirectory() as scratch:
        for name, inside in files.items():
            place = Path(scratch) / name
            place.parent.mkdir(parents=True, exist_ok=True)
            place.write_bytes(inside)
        call("mkfs.vfat", str(path))
        call("mcopy", "-s", "-i", str(path), f"{scratch}/asset_packs", f"{scratch}/dolphin", f"{scratch}/oxiflipper", "::")
