#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/theme_test.rs in the emulator, takes its power away while it writes a theme, and says whether the
screens always have a whole theme or ours.

    cargo firmware --example theme_test
    run.py [--cuts N] [--seed N] target/thumbv7em-none-eabihf/release/examples/theme_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. The card has two themes, and somebody in the program chooses
one after the other. The power goes at any moment, N times (12). After each time it starts twice. Without the card the first
picture has the chosen theme when that is in the flash, and is ours when not. With the card the chosen theme comes back.
Then pieces are put into the flash that cannot be read, and one bit that is another one. It needs mkfs.vfat and mcopy.

It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import argparse
import random
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import PATIENCE, NoEmulator, Trial

MARK = b"oxi theme test1\0"
THEME, THEME_SIZE = 0xCC000, 5 * 4096
"""Where the pages of the theme are in the flash."""
PIECE = 8
BLANK = b"\xff"


class Wrong(Exception):
    pass


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    choice: int
    kept: int
    first: int
    looking_us: int
    now: int
    ours: int
    taken: int
    quickest_ms: int
    slowest_ms: int
    stood_still_ms: int
    wrong: int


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


def prepared(digest: int, fonts: dict[str, bytes], icons: dict[str, bytes]) -> bytes:
    """As crates/theme/src/prepared.rs has it."""
    file = b"OXTH\1" + bytes((len(fonts), len(icons), 0)) + bytes(4) + struct.pack("<I", digest)
    for kind, blocks in ((1, fonts), (2, icons)):
        for name, inside in blocks.items():
            file += struct.pack("<BBH", kind, len(name), len(inside)) + name.encode() + inside
    return file


def make_card(path: Path) -> None:
    folder = b"\x0a\x0a" + b"\xff\xc0" * 10
    themes = {
        "Small": prepared(1, {"Secondary": font(range(32, 127), 4), "Primary": font(range(32, 127), 5)}, {}),
        "Large": prepared(
            2,
            {name: font(range(32, 256), width) for name, width in (("Primary", 6), ("Secondary", 5), ("BigNumbers", 10))},
            {"Archive/dir_10px": folder},
        ),
    }
    with path.open("wb") as image:
        image.truncate(64 << 20)
    with tempfile.TemporaryDirectory() as scratch:
        for name, file in themes.items():
            place = Path(scratch) / "asset_packs" / name
            place.mkdir(parents=True)
            (place / ".oxi.theme").write_bytes(file)
        for call in (["mkfs.vfat", str(path)], ["mcopy", "-s", "-i", str(path), f"{scratch}/asset_packs", "::"]):
            try:
                subprocess.run(call, check=True, capture_output=True)
            except (OSError, subprocess.CalledProcessError) as error:
                raise NoEmulator(f"{call[0]}, which makes the card, did not work: {error}") from None


class Device:
    def __init__(self, given: argparse.Namespace, card: Path):
        self.given, self.card = given, card

    def run(self, flash: bytes | None, has_card: bool, is_over, torn: tuple[int, int] | None = None) -> tuple[Report, bytes]:
        """Starts it, and takes the power away when that is true for what it says."""
        parts = ("-global", f"stm32wb55-flash.torn={torn[0]}:{torn[1]}") if torn else ()
        card = self.card if has_card else None
        firmware, emulator = self.given.firmware.absolute(), self.given.emulator.absolute()
        with Trial(firmware, emulator, flash=flash, card=card, parts=parts) as trial:
            end, report = time.monotonic() + PATIENCE, None
            while True:
                if time.monotonic() > end:
                    raise Wrong(f"it does not get there: {report} {trial.fault()}")
                time.sleep(0.02)
                memory = trial.after(MARK)
                if memory is None:
                    continue
                report = Report(*struct.unpack_from("<11I", memory))
                if report.wrong:
                    raise Wrong(f"line {report.wrong} of the program does not hold: {report}")
                if report.first and is_over(report):
                    return report, trial.off()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("--cuts", type=int, default=12, help="how often the power goes (12)")
    parser.add_argument("--seed", type=int, default=1, help="chooses the moments (1)")
    given = parser.parse_args()
    random.seed(given.seed)
    with tempfile.TemporaryDirectory(prefix="theme-") as scratch:
        try:
            card = Path(scratch) / "card.img"
            make_card(card)
            try_all(given, Device(given, card))
        except Wrong as wrong:
            print(f"BAD {wrong}", file=sys.stderr)
            return 1
        except NoEmulator as failure:
            print(failure, file=sys.stderr)
            return 4
    return 0


def try_all(given: argparse.Namespace, device: Device) -> None:
    looks: dict[int, int] = {}
    report, _ = device.run(None, False, lambda report: report.choice)
    if report.first != report.ours:
        raise Wrong("a new device does not have our letters")
    ours = report.ours

    for wanted in (1, 2):
        report, flash = device.run(None, True, lambda report: report.taken >= wanted and report.now != ours)
        looks[report.choice % 2] = report.now
    if len({ours, *looks.values()}) != 3:
        raise Wrong(f"the themes do not look like themselves: {ours} {looks}")
    print(f"ok  two themes are taken from the card, in {report.quickest_ms} to {report.slowest_ms} ms after the key")
    print(f"    nobody waits longer than {report.stood_still_ms} ms meanwhile")

    halves = 0
    for cut in range(given.cuts):
        begun = report.choice + 1
        # Its two seconds without a key pass at once here, and what it writes takes a while.
        moment = random.uniform(0, 1.2)
        started = None

        def is_time(report: Report) -> bool:
            nonlocal started
            if report.choice >= begun and report.now == ours:
                started = started or time.monotonic()
            return started is not None and time.monotonic() >= started + moment

        _, flash = device.run(flash, True, is_time)
        dry, _ = device.run(flash, False, lambda _: True)
        want = looks[dry.kept % 2]
        if dry.first not in (ours, want):
            raise Wrong(f"cut {cut + 1}: the first picture is neither ours nor of the chosen theme: {dry}")
        inside = flash[THEME : THEME + THEME_SIZE]
        halves += inside.startswith(BLANK * PIECE) and inside.strip(BLANK) != b""
        report, flash = device.run(flash, True, lambda report: report.now == want)
        words = "ours until the card was read" if dry.first == ours else "there at once"
        print(f"ok  cut {cut + 1}: the theme was {words}. The flash was looked through in {dry.looking_us} us")
    print(f"    {halves} of them left a part of a theme in the flash")
    if given.cuts > 10 and not halves:
        raise Wrong("it was never cut in the middle of a theme, so this says nothing")

    # A whole one, of the large theme.
    report, flash = device.run(flash, True, lambda report: report.taken >= 1 and report.now == looks[1])
    whole, _ = device.run(flash, False, lambda _: True)
    if whole.first != looks[whole.kept % 2]:
        raise Wrong(f"it is not there without a card: {whole}")
    print(f"ok  it is there without a card, and was looked through in {whole.looking_us} us")
    for what, place in (("the first piece", (THEME, PIECE)), ("a page", (THEME + 4096, 4096))):
        dry, _ = device.run(flash, False, lambda _: True, torn=place)
        if dry.first != ours:
            raise Wrong(f"torn, {what}: {dry}")
        print(f"ok  torn: with {what} that cannot be read, everything is ours")
    other = bytearray(flash)
    other[THEME + THEME_SIZE // 2] ^= 4
    dry, _ = device.run(bytes(other), False, lambda _: True)
    if dry.first != ours:
        raise Wrong(f"one bit is another one: {dry}")
    print("ok  with one bit that is another one, everything is ours")


if __name__ == "__main__":
    sys.exit(main())
