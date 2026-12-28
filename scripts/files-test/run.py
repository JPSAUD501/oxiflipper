#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/files_test.rs in the emulator with a card, and says whether all who asked for files got an answer.

    cargo firmware --example files_test
    run.py [--slow N] [--pulls N] target/thumbv7em-none-eabihf/release/examples/files_test CARD

CARD is an image with a file system, and what the test writes stays in it. Seven jobs of the firmware ask for files
without a pause, one of them in a disk image that this puts on the card, and two others listen to how the card is. This

    slow     waits for so many saves that take longer than anybody waits, and wants the others to hear that the card is
             in use, the file to be whole, and the files of the disk image to be right
    pulls    pulls the card out at any moment and puts it back, and wants both who listen to have heard it, once

It needs mtools. It ends with 0 when all of that held, 1 when it did not, and with the other codes of scripts/emulator/boot.py, which it
uses. OXIFLIPPER_EMULATOR says which emulator.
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

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
import boot  # noqa: E402

MARK = b"oxi files test1\0"
HEARD = 128
PATIENCE = 60  # seconds
MISSING, READY = 1, 3


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    millis: int
    saved: int
    right: int
    wrong: int
    slow: int
    in_use: int
    dropped: int
    gone: int
    others: int
    last: int
    longest: int
    in_image: int
    heard: tuple[tuple[int, ...], ...]


class Bad(Exception):
    pass


class Device(boot.Flipper):
    def report(self) -> Report:
        ram = self.ram()
        at = ram.find(MARK)
        if at < 0:
            raise Bad("The firmware is not the one of the test.")
        words = struct.unpack_from(f"<{12 + 2 * (1 + HEARD)}I", ram, at + len(MARK))
        lists = words[12 : 13 + HEARD], words[13 + HEARD :]
        report = Report(*words[:12], tuple(seen[1 : 1 + seen[0]] for seen in lists))
        if report.wrong or report.others:
            raise Bad(f"{report.wrong} files were wrong, and {report.others} answers: {report}")
        return report

    def until(self, what: str, is_right) -> Report:
        """Gives up when nothing happened on the device in a minute of ours, or after two of its own."""
        first = last = self.report()
        end = time.monotonic() + PATIENCE
        while not is_right(report := self.report()):
            if report != last:
                last, end = report, time.monotonic() + PATIENCE
            if time.monotonic() > end or report.millis - first.millis > 2 * PATIENCE * 1000:
                raise Bad(f"It never {what}: {report}")
            self.check()
            time.sleep(0.05)
        return report

    def card(self, is_in: bool) -> None:
        if answer := self.command(f"qom-set /machine sd-card {'on' if is_in else 'off'}").strip():
            raise Bad(answer)


def save_slowly(device: Device, count: int) -> None:
    report = device.until("saved slowly", lambda report: report.slow >= count and report.in_image > 0)
    if report.in_use < count:
        raise Bad(f"Somebody waited without an answer: {report}")
    print(f"  {count} slow saves: {report}", flush=True)


def pull(device: Device, count: int) -> None:
    for _ in range(count):
        time.sleep(random.uniform(0.05, 3))
        before = device.report()
        device.card(False)
        device.until("heard that the card is out", lambda report: all(seen[-1:] == (MISSING,) for seen in report.heard))
        time.sleep(random.uniform(0, 0.8))
        device.card(True)
        device.until("heard that it is back", lambda report: all(seen[-1:] == (READY,) for seen in report.heard))
        report = device.until("went on", lambda report: report.right > before.right + 3)
        for old, seen in zip(before.heard, report.heard):
            news = seen[len(old) :]
            if news.count(MISSING) != 1 or news.count(READY) != 1:
                raise Bad(f"One pull was heard as {news}: {report}")
    report = device.report()
    if report.heard[0] != report.heard[1]:
        raise Bad(f"The two did not hear the same: {report}")
    print(f"  {count} pulls: {report}", flush=True)


def put_image(card: Path) -> None:
    with tempfile.TemporaryDirectory() as scratch:
        image = Path(scratch) / "disk.img"
        for call in (
            ["mformat", "-C", "-f", "1440", "-i", image, "::"],
            ["mmd", "-D", "s", "-i", card, "::oxi"],
            ["mcopy", "-D", "o", "-i", card, image, "::oxi/disk.img"],
        ):
            subprocess.run(call, stdin=subprocess.DEVNULL, check=call[0] != "mmd")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("card", type=Path)
    parser.add_argument("--slow", type=int, default=2)
    parser.add_argument("--pulls", type=int, default=8)
    parser.add_argument("--seed", type=int, default=1, help="for the moments of the pulls (1)")
    given = parser.parse_args()
    random.seed(given.seed)
    put_image(given.card)
    try:
        device = Device(given.firmware, given.card, [], PATIENCE)
        try:
            device.start()
            save_slowly(device, given.slow)
            pull(device, given.pulls)
            print(f"  {boot.unused(device.ram())} bytes of the stack of the card never used")
        finally:
            device.close()
    except Bad as bad:
        print(f"BAD {bad}", file=sys.stderr)
        return 1
    except boot.Failure as failure:
        print(failure, file=sys.stderr)
        return failure.code
    print("  ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
