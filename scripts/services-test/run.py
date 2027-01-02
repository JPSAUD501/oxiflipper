#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/services_test.rs in the emulator, and says whether each crash was told, and the rest held.

    cargo modules --example services_test
    run.py [--seconds N] target/thumbv7em-none-eabihf/release/examples/services_test

First it is asked to start as ST's bootloader. Then it crashes in every way that there is, which takes some seconds. One is
a mistake of a part from the card. `cargo crash` has to say in which function and line both of the panics were. Then it
rests, with an alarm every two or three minutes, for N seconds of the date in the emulator. That is the time of this
computer: the date does not run faster.

The emulator has two clocks. The date goes by the one of this computer. The tasks go by the time that the emulated processor
had, which is less when this computer is busy. So each is compared with its own, and not with the other.

It ends with 0 when all of it held, 1 when it did not, and 4 when the emulator did not run.
"""

import argparse
import re
import struct
import subprocess
import sys
import time
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).parent.parent / "emulator"))
from boot import NO_EMULATOR, Failure, Flipper

MARK = b"oxi services 1\0\0"
ROOT = Path(__file__).resolve().parent.parent.parent
SAID = [
    r"0 Off 2027",
    r"1 Restart 2027",
    r"2 Restart 2027",
    r"3 Crash 2027 \| panic, after .*, build [0-9a-f]{8}, .* \| at 08[0-9a-f]{6} \| callers: .*",
    r"4 Crash 2027 \| panic, after .*, build [0-9a-f]{8}, .* \| at 000[0-9a-f]{5} badusb \| callers: .*",
    r"5 Crash 2027 \| the stack ran over, after .* with \d{1,3} bytes of the stack never used.*",
    r"6 Crash 2027 \| a task hung, after [456] s in .*",
    r"7 Crash 2027 \| went through a null pointer, status 0x00000082, address 0x00000010, after .*",
    r"8 Crash 2027 \| nobody handles interrupt 42, after .*",
    r"9 Crash 2027 \| no such instruction, status 0x00010000, after .*",
]
# By their number above: the function that a panic was in, the file, and something that is on its line. A work of a part
# has many panics, and the compiler makes one of them, which has the line of none.
PANICS = {
    3: ("services_test::__cortex_m_rt_main", "firmware/examples/services_test.rs", "[1, 2, 3][black_box(7)]"),
    4: ("Badusb as oxiflipper_firmware_badusb::entry::Part<0>>::perform", "modules/src/list.rs", None),
}


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    starts: int
    seconds: int
    by_date: int
    stops: int
    alarms: int
    latest: int
    wrong: int
    length: int


def read(flipper: Flipper) -> tuple[Report, list[str]] | None:
    ram = flipper.ram()
    at = ram.find(MARK)
    if at < 0:
        return None
    layout = struct.Struct(f"<{len(Report._fields)}I")
    report = Report(*layout.unpack_from(ram, at + len(MARK)))
    said = ram[at + len(MARK) + layout.size :][: report.length]
    return report, said.decode(errors="replace").splitlines()


class Clocks(NamedTuple):
    """The two of the emulator, in seconds."""

    processor: float
    computer: float


def clocks(flipper: Flipper) -> Clocks:
    had, missed = (int(flipper.command(f"qom-get /machine {name}")) / 1e6 for name in ("clock", "clock-steal"))
    return Clocks(had, had + missed)


def reaches_bootloader(flipper: Flipper) -> bool:
    """Whether a start that was asked for ST's bootloader gets there, and the next one would not. The emulator has a loop
    in its place."""
    loop, system = 0x1FFF_0100, 0x4000_2854
    for _ in range(50):
        time.sleep(0.1)
        at = re.search(r"R15=([0-9a-f]+)", flipper.command("info registers"))
        if at and int(at[1], 16) == loop:
            kept = re.search(r": 0x([0-9a-f]+)", flipper.command(f"xp /1xw {system:#x}"))
            return kept is not None and int(kept[1], 16) == 0
    return False


def is_found(firmware: Path, line: str, wanted: tuple[str, str, str | None]) -> bool:
    """Whether `cargo crash` leads from what the device said to this function and this line."""
    function, file, text = wanted
    code = re.search(r"\| at (\S+(?: [\w-]+)?) \|", line)
    if code is None:
        return False
    asked = ["cargo", "crash", str(firmware), *code[1].split()]
    said = subprocess.run(asked, cwd=ROOT, capture_output=True, text=True, check=False)
    if text is None:
        place = f"{file}, one of several lines"
    else:
        lines = (ROOT / file).read_text().splitlines()
        place = f"{file}:{next(number for number, line in enumerate(lines, 1) if text in line)}"
    is_good = any(function in line and line.endswith(place) for line in said.stdout.splitlines())
    if not is_good:
        print(said.stdout + said.stderr, file=sys.stderr)
    return is_good


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("--seconds", type=int, default=400, help="how long to rest (400)")
    given = parser.parse_args()

    flipper = Flipper(given.firmware, None, [], 10)
    try:
        flipper.connect()
        held = reaches_bootloader(flipper)
        print(f"{'ok ' if held else 'BAD'} starts ST's bootloader, once")
        flipper.command("system_reset")
        moved, last, now = time.monotonic(), None, None
        first = None
        # It is stuck when nothing changed for a minute. Before the rest that is the starts, because its clock goes on.
        while time.monotonic() < moved + 60:
            time.sleep(1)
            now = read(flipper)
            is_resting = now is not None and now[0].starts >= len(SAID)
            state = now if is_resting else now and now[0].starts
            if state != last:
                moved, last = time.monotonic(), state
            if is_resting:
                here = clocks(flipper)
                first = first or (now[0], here)
                if now[0].seconds >= given.seconds:
                    break
    except Failure as failure:
        print(failure, file=sys.stderr)
        return NO_EMULATOR
    finally:
        flipper.close()
    if now is None or first is None:
        print("\n".join([*(now[1] if now else []), "It never got to the rest."]), file=sys.stderr)
        return 1

    report, said = now
    for wanted, line in zip(SAID, said + [""] * len(SAID)):
        is_good = re.fullmatch(wanted, line) is not None
        held &= is_good
        print(f"{'ok ' if is_good else 'BAD'} {line or 'never came: ' + wanted}")
    for number, wanted in PANICS.items():
        is_good = is_found(given.firmware.resolve(), "".join(said[number : number + 1]), wanted)
        held &= is_good
        print(f"{'ok ' if is_good else 'BAD'} cargo crash finds {wanted[0]}")
    # Each takes three minutes at most, and three seconds until its key.
    due = report.seconds // 184
    before, then = first
    by_tasks = report.seconds - before.seconds - (here.processor - then.processor)
    by_date = report.by_date - before.by_date - (here.computer - then.computer)
    # Each is looked at once a second, at the start and at the end.
    limits = [
        ("starts that nobody asked for", report.starts - len(SAID), 0),
        ("seconds that it did not get to", max(0, given.seconds - report.seconds), 0),
        ("seconds that the tasks are off", round(abs(by_tasks), 1), 2),
        ("seconds that the date is off", round(abs(by_date), 1), 2),
        ("alarms that are missing", max(0, due - report.alarms), 0),
        ("alarms that came too early or not at all", report.wrong, 0),
        ("the latest alarm, in seconds", report.latest, 1),
    ]
    print(f"{report.seconds} s of rest, {report.by_date} s by the date, {report.stops} deep sleeps, {report.alarms} alarms")
    held &= report.stops > 0
    for what, value, most in limits:
        held &= value <= most
        print(f"{'ok ' if value <= most else 'BAD'} {what}: {value}, of at most {most}")
    return 0 if held else 1


if __name__ == "__main__":
    sys.exit(main())
