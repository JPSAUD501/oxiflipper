#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/store_test.rs in the emulator, takes its power away while it writes, and says whether what it
kept is there at the next start.

    cargo firmware --example store_test
    run.py [--cuts N] [--seed N] target/thumbv7em-none-eabihf/release/examples/store_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. First the program tries what others rely on. Then it changes
one value after the other, each with its number, and the power goes at any moment, N times (12). The emulator has every
write whole or not at all, so torn pieces are put there afterwards: where a cut would leave them, in a value that was whole,
in the number of a half, and all over a page. The program must start, find every other value, and go on.

It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import argparse
import random
import struct
import sys
import time
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from places import pages
from trial import PATIENCE, NoEmulator, Trial

MARK = b"oxi store test 1"
NAMES = (
    *(b"settings", b"lock", b"programs"),
    *(b"bluetooth." + name for name in (b"phones", b"remote", b"scripts", b"known", b"card", b"apps", b"beacon")),
    *(b"bluetooth.beacon.keys", b"logins", b"app-secret", b"mods"),
)
"""As in firmware/src/ports/store/table.rs, in its order."""
PAGE, STORE = 4096, pages("STORE").start
HALF = (pages("STORE").stop - STORE) // 2
"""Where the store is in the flash. It has two halves."""
BROKEN = 0xFFFF_FFFF
BLANK = b"\xff" * 8


class Wrong(Exception):
    pass


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    found: tuple[int, ...]
    torn: int
    reading_us: int
    wrong: int
    is_ready: int
    begun: int
    written: int


def read(trial: Trial) -> Report | None:
    memory = trial.after(MARK)
    if memory is None:
        return None
    numbers = struct.unpack_from(f"<{len(NAMES) + 6}I", memory)
    report = Report(numbers[: len(NAMES)], *numbers[len(NAMES) :])
    if report.wrong:
        raise Wrong(f"line {report.wrong} of the program does not hold")
    return report


def after(last: int) -> tuple[int, ...]:
    """The change that each value is from when this one was the last."""
    changes = [0] * len(NAMES)
    for change in range(max(1, last - len(NAMES) + 1), last + 1):
        changes[change % len(NAMES)] = change
    return tuple(changes)


def run(given: argparse.Namespace, flash: bytes | None, torn: tuple[int, int] | None, seconds: float) -> tuple[Report, bytes]:
    """Starts it, and takes the power away so long after it began to change values."""
    parts = ("-global", f"stm32wb55-flash.torn={torn[0]}:{torn[1]}") if torn else ()
    with Trial(given.firmware.absolute(), given.emulator.absolute(), flash=flash, parts=parts) as trial:
        end, report = time.monotonic() + PATIENCE, None
        while not (report and report.is_ready and report.written):
            if time.monotonic() > end:
                raise Wrong(f"it does not get to its changes: {report} {trial.fault()}")
            time.sleep(0.05)
            report = read(trial)
        time.sleep(seconds)
        last = read(trial)
        if last is None:
            raise Wrong("its memory is gone")
        return last, trial.off()


def last_half(flash: bytes) -> int:
    """Where the half starts that counts: the one with the larger number."""
    halves = [STORE, STORE + HALF]
    numbers = [struct.unpack_from("<I", flash, half)[0] if flash[half : half + 8] != BLANK else 0 for half in halves]
    return halves[numbers[1] > numbers[0]]


def newest(flash: bytes, name: bytes) -> int:
    """Where the last change of this value starts, in the half that counts."""
    start = last_half(flash)
    at = flash.rfind(name, start, start + HALF)
    while at >= 0 and (at % 8 or flash[at - 1] != len(name)):
        at = flash.rfind(name, start, at)
    if at < 0:
        raise Wrong(f"{name.decode()} is not in the half that counts")
    return at - 8


def end_of(flash: bytes) -> int:
    """The first piece behind all that was written."""
    start = last_half(flash)
    pieces = range(start, start + HALF, 8)
    return next((at + 8 for at in reversed(pieces) if flash[at : at + 8] != BLANK), start)


def is_begun(flash: bytes, change: int) -> bool:
    """Whether a part of the value of this change is there."""
    name = NAMES[change % len(NAMES)]
    return name + struct.pack("<I", change) in flash[STORE : STORE + 2 * HALF]


def cuts(given: argparse.Namespace) -> bytes:
    """The power goes at any moment, and the next start finds what was said to be kept."""
    before, flash = run(given, None, None, 1)
    halves = 0
    print(f"ok  what others rely on, and {before.written} changes")
    for cut in range(given.cuts):
        left = flash
        report, flash = run(given, flash, None, random.uniform(0, 1.5))
        last = max(report.found)
        halves += is_begun(left, last + 1)
        if not before.written <= last or report.found != after(last) or report.torn:
            raise Wrong(f"cut {cut}: it found {report.found} after {before}")
        before = report
        print(f"ok  cut {cut + 1}: change {last} was the last one, now {report.written}, read in {report.reading_us} us")
    print(f"    {halves} of them in the middle of a value")
    if given.cuts > 10 and not halves:
        raise Wrong("it was never cut in the middle of a value, so this says nothing")
    return flash


def torn(given: argparse.Namespace, flash: bytes) -> None:
    """What the emulator cannot leave by itself. The flash is the one of the last cut."""
    whole, flash = run(given, flash, None, 0.3)
    start = last_half(flash)
    other = STORE + HALF if start == STORE else STORE
    end = min(end_of(flash), start + HALF - 8)
    for what, place, loses in [
        ("behind the last change", (end, 8), None),
        ("the first piece of a value", (newest(flash, b"programs"), 8), b"programs"),
        ("the first piece of one that is there twice", (newest(flash, b"lock"), 8), None),
        ("the middle of a value", (newest(flash, b"bluetooth.phones") + 32, 8), b"bluetooth.phones"),
        ("one of the two numbers of the half", (start, 8), None),
        ("a page of the other half", (other, PAGE), None),
    ]:
        found, _ = run(given, flash, None, 0)
        report, _ = run(given, flash, place, 1)
        if report.torn != place[1] // 8:
            raise Wrong(f"{what}: {report.torn} pieces cannot be read")
        for name, was, is_now in zip(NAMES, found.found, report.found):
            if is_now != was and (name != loses or is_now == BROKEN or is_now >= was):
                raise Wrong(f"{what}: {name.decode()} is of change {is_now}, and was of {was}")
        if loses and report.found == found.found:
            raise Wrong(f"{what}: it was lost and found")
        print(f"ok  torn: {what}, and it goes on to change {report.written}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("--cuts", type=int, default=12, help="how often the power goes (12)")
    parser.add_argument("--seed", type=int, default=1, help="chooses the moments (1)")
    given = parser.parse_args()
    random.seed(given.seed)
    try:
        torn(given, cuts(given))
    except Wrong as wrong:
        print(f"BAD {wrong}", file=sys.stderr)
        return 1
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4
    return 0


if __name__ == "__main__":
    sys.exit(main())
