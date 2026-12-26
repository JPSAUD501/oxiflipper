#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/crystal_test.rs in the emulator, stops the slow crystal, and says whether the device went on.

    cargo firmware --example crystal_test
    run.py target/thumbv7em-none-eabihf/release/examples/crystal_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one, with our patches: the fifteenth has the crystal that
fails. It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import argparse
import struct
import sys
import time
from datetime import datetime
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import PATIENCE, NoEmulator, Trial  # noqa: E402

MARK = b"oxi crystal test"
CLOCKS = "/machine/soc/rcc"
NOON = int((datetime(2026, 6, 15, 12) - datetime(2000, 1, 1)).total_seconds())
LEFT_HANDED = 1 << 12
TWO_SECONDS = 8_000_000
"""In beats of 4 MHz. That is how long the crystal may take."""


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    looks: int
    is_exact: int
    was_saved: int
    is_red: int
    start: int
    seconds: int
    system: int
    rate: int
    tasks: int


class Judge:
    def __init__(self) -> None:
        self.is_right = True

    def look(
        self, trial: Trial, what: str, *, is_exact: bool, was_saved: bool, tries: int, is_new: bool = False
    ) -> None:
        """The next start, once it looked at the date twice."""
        until = time.monotonic() + PATIENCE
        while time.monotonic() < until:
            time.sleep(0.2)
            memory = trial.after(MARK)
            if memory is None:
                continue
            report = Report(*struct.unpack_from(f"<{len(Report._fields)}I", memory))
            if report.looks >= 2 and (report.is_exact, report.was_saved) == (is_exact, was_saved):
                break
        else:
            raise NoEmulator(f"{what}: it did not get there. {trial.fault()}")
        rate = 127 << 16 | (255 if is_exact else 249)
        # The emulator has 32,000 beats in a second without the crystal, so 32,768 of them take a little longer.
        beats = 64_000_000 if is_exact else 65_536_000
        for name, holds in {
            "it waited for the crystal no longer than it may": tries * TWO_SECONDS
            <= report.start
            < (tries + 1) * TWO_SECONDS,
            "the light says so": report.is_red != is_exact,
            "the date goes on": is_new or NOON <= report.seconds < NOON + 600,
            "and what is kept with it": is_new or report.system & LEFT_HANDED != 0,
            "a second of the date is one": report.rate == rate,
            "the tasks have the same clock": abs(report.tasks - beats) < beats // 1000,
        }.items():
            self.is_right &= holds
            print(f"  {'ok ' if holds else 'BAD'} {what}: {name}", flush=True)
        if not self.is_right:
            print(f"      {report}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    firmware, emulator = given.firmware.absolute(), given.emulator.absolute()
    judge = Judge()
    try:
        with Trial(firmware, emulator) as trial:
            judge.look(trial, "with the crystal", is_exact=True, was_saved=False, tries=0)
            # Nothing watches the crystal at the start after the power came.
            trial.ask("system_reset")
            judge.look(trial, "after a reset", is_exact=True, was_saved=False, tries=0)
            trial.ask(f"qom-set {CLOCKS} no-slow-crystal on")
            judge.look(trial, "it stopped", is_exact=False, was_saved=True, tries=1)
            trial.ask("system_reset")
            judge.look(trial, "one more start without it", is_exact=False, was_saved=False, tries=1)
            trial.ask(f"qom-set {CLOCKS} no-slow-crystal off")
            trial.ask("system_reset")
            judge.look(trial, "it came back", is_exact=True, was_saved=True, tries=0)
        with Trial(firmware, emulator, parts=("-global", "stm32wb55-rcc.no-slow-crystal=on")) as trial:
            # The date is the one of this computer then, and nothing was kept.
            judge.look(trial, "it never was there", is_exact=False, was_saved=True, tries=2, is_new=True)
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 1 if judge.is_right is False else 4
    return 0 if judge.is_right else 1


if __name__ == "__main__":
    sys.exit(main())
