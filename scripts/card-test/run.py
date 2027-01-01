#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/card_test.rs in the emulator with a card, and says whether the files and the display held.

    cargo modules --example card_test
    run.py [--walks N] [--pulls N] [--cuts N] target/thumbv7em-none-eabihf/release/examples/card_test CARD

CARD is an image with a file system, and what the test writes stays in it. It gets the code of the settings from
target/modules, which needs mtools. The firmware saves and reads files without a pause, and lets the card hang every few
seconds. Meanwhile this

    walks    goes between two pages of the settings, and wants both pictures as `cargo screens` draws them
    pulls    pulls the card out at any moment, and puts it back
    cuts     ends the emulator at any moment, starts it again, and wants every file that was finished before

It ends with 0 when all of that held, 1 when it did not, and with the other codes of scripts/emulator/boot.py, which it
uses. OXIFLIPPER_EMULATOR says which emulator.
"""

import argparse
import os
import random
import signal
import struct
import subprocess
import sys
import time
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
import boot  # noqa: E402

MARK = b"oxi card test 1\0"
PART = ROOT / "target/modules/settings.mod"
FILES = 12
PATIENCE = 60  # seconds
OPTIONS = ["--", "-icount", "shift=4,sleep=on"]
"""It counts instructions, so that no key is missed because this computer is busy."""


class Report(NamedTuple):
    """The one of the firmware, in its order, up to its lists."""

    millis: int
    ready: int
    unread: int
    saved: int
    right: int
    wrong: int
    gone: int
    full: int
    others: int
    last: int
    copied: int
    is_copied: int
    is_cut: int
    cuts: int
    speeds: tuple[int, ...]
    finished: tuple[int, ...]
    found: tuple[int, ...]


class Bad(Exception):
    pass


class Device(boot.Flipper):
    def report(self) -> Report:
        copy = Path(self.scratch.name) / "ram"
        self.command(f'pmemsave {boot.RAM} {boot.RAM_SIZE} "{copy}"')
        ram = copy.read_bytes()
        at = ram.find(MARK)
        if at < 0:
            raise Bad("The firmware is not the one of the test.")
        words = struct.unpack_from(f"<{14 + 12 + 2 * FILES}I", ram, at + len(MARK))
        return Report(*words[:14], words[14:26], words[26 : 26 + FILES], words[26 + FILES :])

    def until(self, what: str, is_right) -> Report:
        """Gives up after a minute of the device, or when nothing happened there in one of ours. A computer that is busy
        makes the first much longer than the second."""
        first = last = self.report()
        end = time.monotonic() + PATIENCE
        while not is_right(report := self.report()):
            if report != last:
                last, end = report, time.monotonic() + PATIENCE
            if time.monotonic() > end or report.millis - first.millis > PATIENCE * 1000:
                raise Bad(f"It never {what}: {report}")
            self.check()
            time.sleep(0.02)
        return report

    def card(self, is_in: bool) -> None:
        if answer := self.command(f"qom-set /machine sd-card {'on' if is_in else 'off'}").strip():
            raise Bad(answer)

    def cut(self) -> None:
        """No warning, as when the battery is pulled."""
        os.killpg(self.process.pid, signal.SIGKILL)
        self.process.wait()


def judge(report: Report) -> None:
    if report.wrong or report.others:
        raise Bad(f"{report.wrong} files were wrong, and {report.others} answers, the last with {report.last}: {report}")


def walk(device: Device, count: int) -> None:
    """Between two pages that say nothing of the time and the battery, and show the same on every device. While the card
    has no power two keys still count, and the picture comes after them."""
    screens = {name: ROOT / f"docs/screens/settings/{name}.landscape.en.png" for name in ("lock", "display")}
    wanted = {name: boot.read_screen(path) for name, path in screens.items()}
    device.until("began", lambda report: report.is_copied)
    # The first key ends the picture of the start. Then the last tab has the settings, where the display comes
    # first and the lock third.
    for key in ("ok", "right", "right", "right", "ok", "down", "down", "ok"):
        device.press(key, 60)
        time.sleep(1)
    device.expect(screens["lock"], wanted["lock"])
    for n in range(count):
        if n % 2 == 0:
            cuts = device.until("let the card hang", lambda report: report.is_cut).cuts
            device.press("ok", 40)
            device.press("back", 40)
            if device.report().cuts != cuts:
                print("  those keys came after the card had its power again")
            device.expect(screens["lock"], wanted["lock"])
        for arrow, name in (("up", "display"), ("down", "lock")):
            for key in ("back", arrow, arrow, "ok"):
                device.press(key, 60)
            device.expect(screens[name], wanted[name])
    report = device.report()
    judge(report)
    print(f"  {count} walks: {report}", flush=True)


def pull(device: Device, count: int) -> None:
    for _ in range(count):
        time.sleep(random.uniform(0.05, 1.5))
        device.card(False)
        time.sleep(random.uniform(0.05, 0.8))
        before = device.report()
        device.card(True)
        report = device.until("came back", lambda report: report.right > before.right + 3)
        judge(report)
    print(f"  {count} pulls: {device.report()}", flush=True)
    print(f"  {boot.unused(device.ram())} bytes of the stack of the card never used", flush=True)


def give_part(card: Path) -> None:
    for folder in ("::oxiflipper", "::oxiflipper/parts"):
        subprocess.run(["mmd", "-D", "s", "-i", card, folder], check=False, capture_output=True)
    subprocess.run(["mcopy", "-o", "-i", card, PART, "::oxiflipper/parts/"], check=True)


def start(given: argparse.Namespace) -> Device:
    device = Device(given.firmware, given.card, OPTIONS, PATIENCE)
    try:
        device.start()
    except BaseException:
        device.close()
        raise
    return device


def cut(given: argparse.Namespace) -> None:
    finished = (0,) * FILES
    saved = right = 0
    for n in range(given.cuts + 1):
        device = start(given)
        try:
            report = device.until("read what was there", lambda report: report.is_copied)
            judge(report)
            for number, (found, least) in enumerate(zip(report.found, finished)):
                if found < least + (least > 0):
                    raise Bad(f"After cut {n}, file {number} has version {found - 1}, and {least} was finished.")
            time.sleep(random.uniform(0.1, 2))
            last = device.report()
            judge(last)
            finished, saved, right = last.finished, saved + last.saved, right + last.right
            device.cut()
        finally:
            device.close()
    print(f"  {given.cuts} cuts: {saved} files saved and {right} right", flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("card", type=Path)
    parser.add_argument("--walks", type=int, default=12)
    parser.add_argument("--pulls", type=int, default=10)
    parser.add_argument("--cuts", type=int, default=10)
    parser.add_argument("--seed", type=int, default=1, help="for the moments of the pulls and the cuts (1)")
    given = parser.parse_args()
    random.seed(given.seed)
    give_part(given.card)
    try:
        device = start(given)
        try:
            walk(device, given.walks)
            pull(device, given.pulls)
        finally:
            device.close()
        cut(given)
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
