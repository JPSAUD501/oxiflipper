#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/theme_test.rs in the emulator, takes its power and its card away while it gets a theme, and says
whether the screens always have a whole theme or ours.

    cargo firmware --example theme_test
    run.py [--cuts N] [--pulls N] [--seed N] target/thumbv7em-none-eabihf/release/examples/theme_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. The card has two themes, and somebody in the program chooses
one after the other. The power goes at any moment, N times (12). After each time it starts twice. Without the card the first
picture has the chosen theme when that is in the flash, and is ours when not. With the card the chosen theme comes back.
Then pieces are put into the flash that cannot be read, and one bit that is another one.

The code that reads and writes a theme is a file on the card too, which `cargo firmware` puts beside the program. The card goes
before that is read, while it is, and while it runs. Files of it that are not the right one never run. It needs mkfs.vfat and
mcopy.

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
from places import pages
from trial import PATIENCE, NoEmulator, Trial

MARK = b"oxi theme test1\0"
THEME = pages("THEME")
"""Where the pages of the theme are in the flash."""
PIECE = 8
BLANK = b"\xff"
FONTS = ("Primary", 6), ("Secondary", 5), ("BigNumbers", 10), ("Keyboard", 11)
"""How wide the letters of the large theme are. It takes nearly all of these pages."""
CODE = "oxiflipper/parts/theme.piece"
OTHER = 12_000
"""What is open beside the code at two of four choices, in bytes."""
NO_CODE = b"its code is not on the card"
"""What the log says of it, in the words of crates/theme."""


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
    loads: int
    runs: int
    code_at: int
    loads_then: int
    runs_then: int
    taken_room: int
    most_room: int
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


def make_card(path: Path, code: bytes | None) -> None:
    folder = b"\x0a\x0a" + b"\xff\xc0" * 10
    themes = {
        "Small": prepared(1, {"Secondary": font(range(32, 127), 4), "Primary": font(range(32, 127), 5)}, {}),
        "Large": prepared(
            2,
            {name: font(range(32, 256), width) for name, width in FONTS},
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
        if code is not None:
            place = Path(scratch) / CODE
            place.parent.mkdir(parents=True)
            place.write_bytes(code)
        folders = [str(folder) for folder in Path(scratch).iterdir()]
        for call in (["mkfs.vfat", str(path)], ["mcopy", "-s", "-i", str(path), *folders, "::"]):
            try:
                subprocess.run(call, check=True, capture_output=True)
            except (OSError, subprocess.CalledProcessError) as error:
                raise NoEmulator(f"{call[0]}, which makes the card, did not work: {error}") from None


class Device:
    def __init__(self, given: argparse.Namespace, card: Path):
        self.given, self.card = given, card

    def start(self, flash: bytes | None, card: Path | None, torn: tuple[int, int] | None = None) -> Trial:
        parts = ("-global", f"stm32wb55-flash.torn={torn[0]}:{torn[1]}") if torn else ()
        firmware, emulator = self.given.firmware.absolute(), self.given.emulator.absolute()
        return Trial(firmware, emulator, flash=flash, card=card, parts=parts)

    def run(self, flash: bytes | None, has_card: bool, is_over, torn: tuple[int, int] | None = None) -> tuple[Report, bytes]:
        """Starts it, and takes the power away when that is true for what it says."""
        with self.start(flash, self.card if has_card else None, torn) as trial:
            return until(trial, is_over), trial.off()


def until(trial: Trial, is_over, at_once=None) -> Report:
    """Looks until that is true for what it says. `at_once` is done then, before the chip does anything else."""
    end, report = time.monotonic() + PATIENCE, None
    while True:
        if time.monotonic() > end:
            raise Wrong(f"it does not get there: {report} {trial.fault()}")
        if at_once:
            trial.ask("stop")
        else:
            time.sleep(0.02)
        memory = trial.after(MARK)
        if memory is not None:
            report = Report(*struct.unpack_from(f"<{len(Report._fields)}I", memory))
            if report.wrong:
                raise Wrong(f"line {report.wrong} of the program does not hold: {report}")
        is_now = report is not None and report.first != 0 and is_over(report)
        if is_now and at_once:
            at_once()
        if at_once:
            trial.ask("cont")
        if is_now:
            return report


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("--cuts", type=int, default=12, help="how often the power goes (12)")
    parser.add_argument("--pulls", type=int, default=12, help="how often the card goes (12)")
    parser.add_argument("--seed", type=int, default=1, help="chooses the moments (1)")
    given = parser.parse_args()
    random.seed(given.seed)
    with tempfile.TemporaryDirectory(prefix="theme-") as scratch:
        try:
            card = Path(scratch) / "card.img"
            code = Path(f"{given.firmware}.pieces", Path(CODE).name).read_bytes()
            make_card(card, code)
            device = Device(given, card)
            looks, flash = try_all(given, device)
            try_other_files(device, Path(scratch) / "other.img", flash, code)
            try_pulls(device, looks, flash, given.pulls)
        except Wrong as wrong:
            print(f"BAD {wrong}", file=sys.stderr)
            return 1
        except NoEmulator as failure:
            print(failure, file=sys.stderr)
            return 4
    return 0


def try_other_files(device: Device, card: Path, flash: bytes, code: bytes) -> None:
    """The log says that the code did not run, and nothing that it does was done."""
    turned = bytearray(code)
    turned[len(code) // 2] ^= 1
    other_build = bytearray(code)
    other_build[8] ^= 1
    for what, file in (
        ("of another build", bytes(other_build)),
        ("with one bit that is another one", bytes(turned)),
        ("that ends too early", code[: len(code) // 2]),
        ("that is not there", None),
    ):
        make_card(card, file)
        with device.start(flash, card) as trial:
            report = until(trial, lambda report: trial.find(NO_CODE) and report.taken_room in (0, OTHER))
            if report.runs or report.taken or report.now != report.ours:
                raise Wrong(f"code {what} did something: {report}")
        print(f"ok  code {what}: it does not run, and its memory is free again")


def try_pulls(device: Device, looks: dict[int, int], flash: bytes, count: int) -> None:
    """Pulls the card out at each of three moments in turn, and puts it in again when nothing goes on any more."""
    moments = ("before its code was read", "while its code was read", "while its code ran")
    when = [0] * len(moments)
    with device.start(flash, device.card) as trial:
        report = until(trial, lambda report: report.taken >= 1)
        for turn in range(count):
            moment, chosen = turn % len(moments), report.choice
            # Each is there for some milliseconds only, so the chip stands still between a look and the pull.
            until(
                trial,
                lambda now: now.choice > chosen and now.now == now.ours and how_far(now) == moment,
                lambda: trial.card(False),
            )
            calm = 0

            def rests(now: Report) -> bool:
                nonlocal calm
                calm = calm + 1 if now.now == now.ours and now.taken_room in (0, OTHER) else 0
                return calm >= 10

            report = until(trial, rests)
            # When the last of the code was there already, it ran.
            when[how_far(report)] += 1
            trial.card(True)
            report = until(trial, lambda now: now.choice == report.choice and now.now == looks[now.choice % 2])
    for what, often in zip(moments, when):
        print(f"ok  the card was pulled out {what}, {often} times: ours until it came back, and then the chosen one")
    if count >= 12 and not all(when):
        raise Wrong("one of these never was, so this says nothing of it")


def how_far(report: Report) -> int:
    """Since the last choice: 0 before its code had memory, 1 before it ran, and 2 after that."""
    return (report.loads > report.loads_then) + (report.runs > report.runs_then)


def try_all(given: argparse.Namespace, device: Device) -> tuple[dict[int, int], bytes]:
    """Gives how each theme looks, and a flash with one of them."""
    looks: dict[int, int] = {}
    places = set[int]()
    report, _ = device.run(None, False, lambda report: report.choice)
    if report.first != report.ours:
        raise Wrong("a new device does not have our letters")
    ours = report.ours

    for wanted in (1, 2):
        report, flash = device.run(None, True, lambda report: report.taken >= wanted and report.now != ours)
        looks[report.choice % 2] = report.now
    for choice in (1, 2):
        report, flash = device.run(flash, True, lambda report: report.taken >= choice and report.taken_room in (0, OTHER))
        places.add(report.code_at)
    if len({ours, *looks.values()}) != 3:
        raise Wrong(f"the themes do not look like themselves: {ours} {looks}")
    print(f"ok  two themes are taken from the card, in {report.quickest_ms} to {report.slowest_ms} ms after the key")
    print(f"    nobody waits longer than {report.stood_still_ms} ms meanwhile")
    if len(places) != 2:
        raise Wrong(f"the code was only in one place: {places}")
    where = " and ".join(f"{place:#x}" for place in sorted(places))
    print(f"ok  its code ran at {where}, and left no memory taken. The most was {report.most_room} bytes")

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
        inside = flash[THEME]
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
    for what, place in (("the first piece", (THEME.start, PIECE)), ("a page", (THEME.start + 4096, 4096))):
        dry, _ = device.run(flash, False, lambda _: True, torn=place)
        if dry.first != ours:
            raise Wrong(f"torn, {what}: {dry}")
        print(f"ok  torn: with {what} that cannot be read, everything is ours")
    other = bytearray(flash)
    other[(THEME.start + THEME.stop) // 2] ^= 4
    dry, _ = device.run(bytes(other), False, lambda _: True)
    if dry.first != ours:
        raise Wrong(f"one bit is another one: {dry}")
    print("ok  with one bit that is another one, everything is ours")
    return looks, flash


if __name__ == "__main__":
    sys.exit(main())
