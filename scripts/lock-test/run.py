#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/lock_test.rs in the emulator, takes its power away, damages what it keeps, and says whether the
lock held.

    cargo firmware --example lock_test
    run.py [--cuts N] [--seed N] target/thumbv7em-none-eabihf/release/examples/lock_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. The test needs mtools and mkfs.vfat for the card. Each start
of the program does one thing, which this puts in its flash, and the power goes after it. A wrong passcode that the screen
told of has to count at the next start, wherever the cut was. After a reset it says that it was deleted and is open, and one
that was cut leaves it like that or locked with its passcode. Ten wrong ones delete everything only when that was
chosen, and then no cut stops it, and nothing opens the device before it is done. A lock that cannot be read opens to
nothing.

It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import argparse
import random
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import PATIENCE, NoEmulator, Trial

MARK = b"oxi lock test 01"
REPORT = struct.Struct("<8I32s")
MEMORY = (Path(__file__).resolve().parents[2] / "firmware/memory.x").read_text()


def pages(name: str) -> tuple[int, int]:
    """Where they start in the flash, and how many bytes they have."""
    found = re.search(rf"^ *{name} *: *ORIGIN = 0x08(\w+), LENGTH = (\d+)K$", MEMORY, re.MULTILINE)
    assert found, name
    return int(found[1], 16), int(found[2]) * 1024


PAGE = 4096
STEP = pages("THEME")[0]
"""Where the program reads what to do."""
STORE, HALF = pages("STORE")[0], pages("STORE")[1] // 2
"""Where the store is. It has two halves."""
LOOKS, SETS, UNWRITTEN, UNTOLD, GIVES, GIVES_ALL, OPENS, THIRTEEN, TEN, TRIES_ALL, DELETES, READS, RESETS = range(13)
"""As in the program."""
NOTHING, RECORD, LOST, FOREIGN = range(4)
SECRET = "SECRET.TXT"
"""A file on the card."""


class Wrong(Exception):
    pass


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    starts: int
    found: int
    is_ready: int
    told: int
    wrong: int
    is_locked: int
    is_erasing: int
    longest_us: int
    screen: str


def read(trial: Trial) -> Report | None:
    memory = trial.after(MARK)
    if memory is None:
        return None
    *numbers, screen = REPORT.unpack_from(memory)
    return Report(*numbers, screen.rstrip(b"\0").decode())


def is_ready(report: Report) -> bool:
    return bool(report.is_ready)


class Device:
    """What stays when the power goes."""

    def __init__(self, given: argparse.Namespace, scratch: Path):
        self.firmware, self.emulator = given.firmware.absolute(), given.emulator.absolute()
        self.flash: bytes | None = None
        self.card = scratch / "card"
        secret = scratch / "secret.txt"
        secret.write_text("mine")
        subprocess.run(["truncate", "-s", "64M", self.card], check=True)
        subprocess.run(["mkfs.vfat", "-F", "32", self.card], check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["mcopy", "-i", self.card, secret, f"::{SECRET}"], check=True)

    def files(self) -> list[str]:
        """What is on the card. The device makes a table of partitions, and the first card here has none."""
        with self.card.open("rb") as card:
            start = card.read(512)
        first = 0 if start[82:87] == b"FAT32" else struct.unpack_from("<I", start, 454)[0]
        place = f"{self.card}@@{first * 512}"
        listed = subprocess.run(["mdir", "-b", "-i", place, "::"], check=True, stdout=subprocess.PIPE, text=True)
        return [name.removeprefix("::/") for name in listed.stdout.split()]

    def run(
        self,
        step: int,
        until: Callable[[Report], bool] = is_ready,
        *,
        seconds: float = 0,
        torn: tuple[int, int] | None = None,
        card: bool = False,
    ) -> Report:
        """Starts it for one thing, waits, and takes the power away. Its time only goes like ours when `seconds` are given,
        and else as fast as it can."""
        if self.flash:
            self.flash = self.flash[:STEP] + struct.pack("<I", step) + self.flash[STEP + 4 :]
        parts = ("-global", f"stm32wb55-flash.torn={torn[0]}:{torn[1]}") if torn else ()
        used = self.card if card else None
        counts = not seconds
        with Trial(self.firmware, self.emulator, counts=counts, flash=self.flash, card=used, parts=parts) as trial:
            end, report = time.monotonic() + PATIENCE, None
            while not (report and until(report)):
                if time.monotonic() > end:
                    raise Wrong(f"it does not get on: {report} {trial.fault()}")
                time.sleep(0.05)
                report = read(trial)
            time.sleep(seconds)
            # Nothing happens between the last look and the cut.
            trial.ask("stop")
            last = read(trial)
            if last is None:
                raise Wrong("its memory is gone")
            self.flash = trial.off()
        return last


def records(flash: bytes) -> Iterator[tuple[int, int]]:
    """Where each whole change starts and how long it is, in the half that counts, which is the one with the larger
    number."""
    numbers = [struct.unpack_from("<I", flash, STORE + half)[0] + 1 & 0xFFFF_FFFF for half in (0, HALF)]
    at = STORE + (HALF if numbers[1] > numbers[0] else 0)
    end = at + HALF
    while at < end:
        total, length, _, name = struct.unpack_from("<IHBB", flash, at)
        size = 8 + -(-(name + (0 if length == 0xFFFF else length)) // 8) * 8
        if at + size <= end and zlib.crc32(flash[at + 4 : at + size]) == total:
            yield at, size
            at += size
        else:
            at += 8


def changed(flash: bytes, at: int, size: int, offset: int, to: bytes) -> bytes:
    """With other bytes in a change, which is as whole as before."""
    record = bytearray(flash[at : at + size])
    record[offset : offset + len(to)] = to
    record[:4] = struct.pack("<I", zlib.crc32(record[4:]))
    return flash[:at] + record + flash[at + size :]


def flipped(flash: bytes, at: int) -> bytes:
    return flash[:at] + bytes([flash[at] ^ 1]) + flash[at + 1 :]


def holds(report: Report, what: str, **wanted: object) -> None:
    wrong = {name: got for name, want in wanted.items() if (got := getattr(report, name)) != want}
    if wrong:
        raise Wrong(f"{what}: {wrong} in {report}")
    print(f"ok  {what}", flush=True)


def tries(device: Device, cuts: int) -> None:
    holds(device.run(LOOKS), "a new device has no lock", found=NOTHING, is_locked=0)
    holds(device.run(SETS), "it is locked", is_locked=1, screen="lock")
    holds(device.run(LOOKS), "it still is after a cut", found=RECORD, is_locked=1, wrong=0, screen="lock.passcode")

    holds(device.run(UNWRITTEN), "nothing is told of one that is not written", told=0, wrong=1, is_locked=1)
    holds(device.run(LOOKS), "and it does not count after a cut", is_locked=1, wrong=0)
    holds(device.run(UNTOLD), "one is written, and nobody was told", told=0, wrong=1, is_locked=1)
    holds(device.run(LOOKS), "and it counts after a cut", is_locked=1, wrong=1)
    given = device.run(GIVES)
    holds(given, f"one is told of, {given.longest_us} us after its last key", told=2, wrong=2, is_locked=1)
    holds(device.run(LOOKS), "and it counts after a cut", is_locked=1, wrong=2)

    before = given
    between = 0
    for cut in range(cuts):
        if before.wrong > 100:
            # 255 is where the count ends, and then it says nothing here.
            device.run(OPENS)
            before = device.run(SETS)
        now = device.run(GIVES_ALL, seconds=random.uniform(0, 0.4))
        found = device.run(LOOKS)
        if not now.told <= found.wrong <= now.wrong or found.wrong < before.wrong or not found.is_locked:
            raise Wrong(f"cut {cut + 1} between two passcodes: {found} after {now}")
        between += now.told != now.wrong
        before = found
        print(f"ok  cut {cut + 1}: {now.told} were told of, and {found.wrong} count", flush=True)
    print(f"    {between} of them before the answer")

    holds(device.run(OPENS), "the right one opens it", wrong=0, is_locked=0)
    holds(device.run(LOOKS), "and it stays open after a cut", found=RECORD, wrong=0, is_locked=0)


def resets(device: Device, cuts: int) -> None:
    device.run(SETS)
    asked = []

    def is_reset(now: Report) -> bool:
        if now.is_ready and not asked:
            asked.append(time.monotonic())
        return now.starts > 1 and bool(now.is_ready)

    report = device.run(RESETS, is_reset, seconds=0.01)
    took = time.monotonic() - asked[0]
    holds(report, f"a reset deletes the passcode, and says so, after {took:.1f} s", found=RECORD, screen="lock.erased")
    holds(device.run(LOOKS), "still after a cut", found=RECORD, screen="lock.erased")
    holds(device.run(READS), "and it is open when that is read", is_locked=0)
    holds(device.run(LOOKS), "also after a cut", found=RECORD, is_locked=0, screen="home.favorites")

    opened = 0
    for cut in range(cuts):
        device.run(SETS)
        device.run(RESETS, seconds=random.uniform(0, took))
        now = device.run(LOOKS)
        if now.screen == "lock.erased":
            holds(now, f"cut {cut + 1} of a reset: it is deleted, and says so", found=RECORD)
            holds(device.run(READS), "and it is open when that is read", is_locked=0)
            opened += 1
        else:
            what = f"cut {cut + 1} of a reset: it is as it was, with its passcode"
            holds(now, what, found=RECORD, is_locked=1, screen="lock.passcode")
            holds(device.run(OPENS), "which opens it", is_locked=0)
    print(f"    {opened} of them after it was deleted")


def deleting(device: Device, cuts: int) -> None:
    device.run(SETS)
    holds(device.run(THIRTEEN), "13 wrong ones delete nothing", told=13, is_erasing=0, is_locked=1, starts=1)
    holds(device.run(LOOKS), "and count after a cut", found=RECORD, wrong=13, is_erasing=0, is_locked=1)
    device.run(OPENS)
    device.run(SETS)
    if SECRET not in device.files():
        raise Wrong(f"the file is not on the card anymore, which has {device.files()}")

    report = device.run(TEN, lambda now: now.screen == "lock.erasing", seconds=0.3, card=True)
    holds(report, "ten wrong ones delete everything when that is chosen", wrong=10, is_erasing=1, is_locked=1, starts=1)
    for cut in range(cuts):
        now = device.run(LOOKS, lambda now: now.is_erasing or now.is_ready, seconds=random.uniform(0, 0.5), card=True)
        if now.is_erasing:
            holds(now, f"cut {cut + 1} on the way: it goes on, locked", is_locked=1, screen="lock.erasing")
        else:
            holds(device.run(READS), f"cut {cut + 1} came after the last step, and it is as new", is_locked=0)
            device.run(SETS)
            device.run(TEN, lambda now: now.screen == "lock.erasing", seconds=0.1, card=True)
    is_over(device, LOOKS)
    if device.files():
        raise Wrong(f"the card still has {device.files()}")
    print("ok  the card is empty", flush=True)

    device.run(SETS)
    report = device.run(TEN, lambda now: now.screen == "lock.erasing", seconds=0.3)
    holds(report, "the same without a card", wrong=10, is_locked=1)
    is_over(device, LOOKS, card=False)


def is_over(device: Device, step: int, card: bool = True) -> None:
    """It deletes everything, starts again by itself, and says so."""
    report = device.run(step, lambda now: now.starts > 1 and now.is_ready, card=card)
    holds(report, "everything is deleted, and it says so", found=RECORD, wrong=0, screen="lock.erased")
    holds(device.run(LOOKS), "still after a cut", found=RECORD, wrong=0, screen="lock.erased")
    holds(device.run(READS), "and it is as new when that is read", is_locked=0)
    holds(device.run(LOOKS), "also after a cut", is_locked=0)


def unreadable(device: Device) -> None:
    device.run(SETS)
    whole = device.flash
    assert whole
    # It is there twice.
    (first, size), (last, _) = list(records(whole))[-2:]
    if whole[first : first + size] != whole[last : last + size]:
        raise Wrong("the lock is there only once")
    begin = first - first % PAGE
    numbers = flipped(flipped(whole, begin), begin + 8)
    for what, flash, torn in [
        ("one of the two cannot be read", whole, (last + 16, 8)),
        ("another bit in the first one", flipped(whole, first + 16), None),
        ("another bit in the last one", flipped(whole, last + 16), None),
        ("another bit in both numbers of the store", numbers, None),
    ]:
        device.flash = flash
        is_there = {"found": RECORD, "is_locked": 1, "screen": "lock.passcode"}
        holds(device.run(LOOKS, torn=torn), f"{what}: it is locked with its passcode", **is_there)
        holds(device.run(OPENS), "which opens it", is_locked=0)

    without = whole
    for other, its_size in records(whole):
        without = changed(without, other, its_size, 8, b"cool")

    def both(offset: int, to: bytes) -> bytes:
        return changed(changed(whole, first, size, offset, to), last, size, offset, to)

    for what, flash, torn, found, later in [
        ("two that cannot be read", whole, (first + 16, last + size - first - 16), LOST, RECORD),
        ("another bit in the value of both", flipped(flipped(whole, first + 16), last + 16), None, LOST, RECORD),
        ("bytes that say nothing", both(12, b"\x7f"), None, RECORD, RECORD),
        ("one of another firmware", both(6, b"\x02"), None, FOREIGN, FOREIGN),
        ("a store that lost only this", without, None, LOST, RECORD),
    ]:
        device.flash = flash
        lost = {"is_locked": 1, "is_erasing": 0, "screen": "lock.lost"}
        holds(device.run(TRIES_ALL, torn=torn), f"{what}: nothing opens it", found=found, starts=1, **lost)
        holds(device.run(LOOKS), "nor after a cut", found=later, **lost)
        is_over(device, DELETES)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("--cuts", type=int, default=8, help="how often the power goes at any moment (8)")
    parser.add_argument("--seed", type=int, default=1, help="chooses the moments (1)")
    given = parser.parse_args()
    for needed in "mkfs.vfat", "mcopy", "mdir":
        if not shutil.which(needed):
            print(f"{needed} is not here.", file=sys.stderr)
            return 4
    random.seed(given.seed)
    try:
        with tempfile.TemporaryDirectory(prefix="lock-") as scratch:
            device = Device(given, Path(scratch))
            tries(device, given.cuts)
            resets(device, given.cuts)
            deleting(device, given.cuts)
            unreadable(device)
    except Wrong as wrong:
        print(f"BAD {wrong}", file=sys.stderr)
        return 1
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4
    return 0


if __name__ == "__main__":
    sys.exit(main())
