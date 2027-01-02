#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/store_test.rs in the emulator, takes its power away while it writes, and says whether what it
kept is there at the next start.

    cargo firmware --example store_test
    run.py [--cuts N] [--seed N] target/thumbv7em-none-eabihf/release/examples/store_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. First the program tries what others rely on. Then it changes
one value after the other, each with its number, and the power goes at any moment, N times (12). The emulator has every
write whole or not at all, so torn pieces are put there afterwards: where a cut would leave them, in a value that was whole,
in the number of a page, and all over one. The program must start, find every other value, and go on.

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
import store
from trial import PATIENCE, NoEmulator, Trial

MARK = b"oxi store test 1"
NUMBERS = range(1, 15)
LOCK, PROGRAMS, PHONES = 2, 3, 4
"""As in firmware/src/ports/store/table.rs."""
BROKEN = 0xFFFF_FFFF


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
    count = len(NUMBERS)
    numbers = struct.unpack_from(f"<{count + 6}I", memory)
    report = Report(numbers[:count], *numbers[count:])
    if report.wrong:
        raise Wrong(f"line {report.wrong} of the program does not hold")
    return report


def after(last: int) -> tuple[int, ...]:
    """The change that each value is from when this one was the last."""
    changes = [0] * len(NUMBERS)
    for change in range(max(1, last - len(NUMBERS) + 1), last + 1):
        changes[change % len(NUMBERS)] = change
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


def newest(flash: bytes, number: int) -> store.Part:
    """Where the last change of this value ends."""
    return [part for part in store.parts(flash) if part.number == number][-1]


def is_begun(flash: bytes, change: int) -> bool:
    """Whether a part of the value of this change is there, which has it right behind its version."""
    pieces = range(store.STORE.start, store.STORE.stop, 8)
    return any(flash[at + 1 : at + 5] == struct.pack("<I", change) and flash[at] in (1, 2) for at in pieces)


def cuts(given: argparse.Namespace) -> bytes:
    """The power goes at any moment, and the next start finds what was said to be kept."""
    before, flash = run(given, None, None, 1)
    begun = 0
    print(f"ok  what others rely on, and {before.written} changes")
    for cut in range(given.cuts):
        left = flash
        report, flash = run(given, flash, None, random.uniform(0, 1.5))
        last = max(report.found)
        begun += is_begun(left, last + 1)
        if not before.written <= last or report.found != after(last) or report.torn:
            raise Wrong(f"cut {cut}: it found {report.found} after {before}")
        before = report
        print(f"ok  cut {cut + 1}: change {last} was the last one, now {report.written}, read in {report.reading_us} us")
    print(f"    {begun} of them in the middle of a value")
    if given.cuts > 10 and not begun:
        raise Wrong("it was never cut in the middle of a value, so this says nothing")
    return flash


def torn(given: argparse.Namespace, flash: bytes) -> None:
    """What the emulator cannot leave by itself. The flash is the one of the last cut."""
    whole, flash = run(given, flash, None, 0.3)
    start = store.counting(flash)[-1]
    free = store.STORE.start + (start - store.STORE.start + store.PAGE) % (store.COUNT * store.PAGE)
    end = min(store.end_of(flash), start + store.PAGE - 8)
    for what, place, loses in [
        ("behind the last change", (end, 8), None),
        ("the first piece of a value", (newest(flash, PROGRAMS).at, 8), PROGRAMS),
        ("the first piece of one that is there twice", (newest(flash, LOCK).at, 8), None),
        ("the end of a value", (newest(flash, PHONES).end - 8, 8), PHONES),
        ("one of the two numbers of the page", (start, 8), None),
        ("the page that is free", (free, store.PAGE), None),
    ]:
        found, _ = run(given, flash, None, 0)
        report, _ = run(given, flash, place, 1)
        if report.torn != place[1] // 8:
            raise Wrong(f"{what}: {report.torn} pieces cannot be read")
        for number, was, is_now in zip(NUMBERS, found.found, report.found):
            if is_now != was and (number != loses or is_now == BROKEN or is_now >= was):
                raise Wrong(f"{what}: value {number} is of change {is_now}, and was of {was}")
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
