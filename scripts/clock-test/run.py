#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/clock_test.rs in each of these emulators, and says whether the clock held.

    cargo firmware --example clock_test
    run.py [--seconds N] target/thumbv7em-none-eabihf/release/examples/clock_test EMULATOR...

An EMULATOR is a folder where scripts/setup_qemu.sh of FlipperZeroEmu was run. Run it at least in one as its author made it
and in one with slow-compare.patch, which says how to build it: no one knows which of them is like the chip.

The emulator counts instructions here, 16 ns for each, so the numbers do not depend on how busy this computer is. It ends
with 0 when the clock held in all of them, 1 when it did not, and 4 when an emulator did not run.
"""

import argparse
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import NamedTuple

RAM, RAM_SIZE = 0x2000_0000, 192 * 1024
MARK = b"oxi clock test 1"
TIMER = "/machine/soc/lptim1"
PATIENCE = 60
"""How many seconds here one second there may take. After that the clock stands still."""


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    seconds: int
    reads: int
    steps_back: int
    furthest_us: int
    alarms: int
    early: int
    latest_ticks: int
    round_alarms: int
    round_latest_ticks: int
    longest_wait_beats: int


class NoEmulator(Exception):
    pass


def ask(monitor, name: str) -> int | None:
    """What the timer counted, which only the one of slow-compare.patch does."""
    answer = monitor.cmd(f"qom-get {TIMER} {name}")
    return int(answer) if re.fullmatch(r"\s*\d+\s*", answer) else None


def run(firmware: Path, emulator: Path, seconds: int) -> tuple[Report, int | None, int | None]:
    sys.path.insert(0, str(emulator / "scripts"))
    from fe_monitor import Monitor

    name = f"clock-test-{time.time_ns()}"
    device = emulator / "devices" / name
    call = [sys.executable, str(emulator / "flipperemu"), "--device", name, "run", "--firmware", str(firmware)]
    call += ["--headless", "--audio", "none", "--no-sd", "--", "-icount", "shift=4,sleep=off"]
    with tempfile.TemporaryDirectory(prefix="clock-test-") as scratch:
        said, memory = Path(scratch) / "said", Path(scratch) / "ram"
        with said.open("wb") as output:
            process = subprocess.Popen(call, stdin=subprocess.DEVNULL, stdout=output, stderr=output)
        monitor = report = None
        try:
            moved = time.monotonic()
            while process.poll() is None and time.monotonic() < moved + PATIENCE:
                time.sleep(0.2)
                try:
                    monitor = monitor or Monitor(str(device / "monitor.sock"))
                    monitor.cmd(f'pmemsave {RAM} {RAM_SIZE} "{memory}"')
                except OSError:
                    continue
                ram = memory.read_bytes()
                at = ram.find(MARK)
                if at < 0:
                    continue
                before = report.seconds if report else -1
                report = Report(*struct.unpack_from(f"<{len(Report._fields)}I", ram, at + len(MARK)))
                if report.seconds >= seconds:
                    break
                if report.seconds > before:
                    moved = time.monotonic()
            if process.poll() is not None or report is None:
                raise NoEmulator(f"{emulator} did not run it.\n{said.read_text(errors='replace')}")
            return report, ask(monitor, "lost-compares"), ask(monitor, "unsafe-clears")
        finally:
            if monitor:
                monitor.close()
            process.terminate()
            process.wait()
            shutil.rmtree(device, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulators", type=Path, nargs="+", metavar="EMULATOR")
    parser.add_argument("--seconds", type=int, default=64, help="how long, by the clock on trial (64)")
    given = parser.parse_args()

    held = True
    for emulator in given.emulators:
        try:
            report, lost, unsafe = run(given.firmware.absolute(), emulator.absolute(), given.seconds)
        except NoEmulator as failure:
            print(failure, file=sys.stderr)
            return 4
        wait = report.longest_wait_beats / 64
        limits = [
            ("seconds that it did not get to", max(0, given.seconds - report.seconds), 0),
            ("times that it went back", report.steps_back, 0),
            ("alarms that came early", report.early, 0),
            ("the latest alarm, in ticks", report.latest_ticks, 8),
            ("the latest at the end of a round, in ticks", report.round_latest_ticks, 8),
            ("the furthest from TIM2, in µs", report.furthest_us, 100),
            ("the longest that another interrupt waited, in µs", round(wait, 1), 20),
            ("compares that were lost", lost, 0),
            ("flags cleared in a way that ST warns of", unsafe, 0),
        ]
        print(f"{emulator}: {report.seconds} s, {report.reads} reads, "
              f"{report.alarms} alarms and {report.round_alarms} at the end of a round")
        for what, value, most in limits:
            is_good = value is None or value <= most
            held &= is_good
            shown = "not known" if value is None else f"{value}, of at most {most}"
            print(f"  {'ok ' if is_good else 'BAD'} {what}: {shown}", flush=True)
    return 0 if held else 1


if __name__ == "__main__":
    sys.exit(main())
