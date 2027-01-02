#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/disk_screen_test.rs in the emulator with a card, presses its keys, and is the computer that gets
a disk image from the screen of the files.

    cargo firmware --example disk_screen_test
    screen.py target/thumbv7em-none-eabihf/release/examples/disk_screen_test

The card is a new one, which the firmware formats. This looks at what the screen says each time that the disk begins, goes
on and ends, and at what the computer has then. It ends with 0 when all of that held, and 1 when it did not. The emulator is
the one of scripts/emulator/setup.sh, or the one that OXIFLIPPER_EMULATOR names.
"""

import mmap
import random
import struct
import sys
import tempfile
import time
import traceback
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from contextlib import suppress
from pathlib import Path
from typing import NamedTuple

import disk as usb_disk
from computer import Computer
from disk import CARD, PIECE, Disk, boot, eject
from run import BLOCK, command, move, open_port, wait_until_gone

MARK = b"oxi disk screen\0"
HEAD = "<8I"
PATIENCE = 30
SEEN = 0.8
"""For how many seconds a new screen is there before a key counts on it."""
PAINT = 0xCCCC_CCCC
"""What a stack has that nobody used."""


class Report(NamedTuple):
    """The one of the firmware."""

    futures: tuple[int, int]
    arena: int
    stack: tuple[int, int]
    screen: str
    heard: str
    lines: tuple[str, ...]

    def row(self) -> str:
        """The words of the one that is selected."""
        return next((line[1:].split("|")[0] for line in self.lines if line.startswith(">")), "")

    def says(self, words: str) -> bool:
        return any(words in line for line in self.lines)


class Device(usb_disk.Device):
    def report(self) -> Report:
        patience = time.monotonic() + 2 * PATIENCE
        while True:
            ram = self.ram()
            if (at := ram.find(MARK)) >= 0:
                begun, whole, front, beside, arena, end, start, length = struct.unpack_from(HEAD, ram, at + len(MARK))
                if begun == whole != 0:
                    break
            assert time.monotonic() < patience, "it says nothing"
            self.check()
            time.sleep(0.1)
        text = ram[at + len(MARK) + struct.calcsize(HEAD) :][:length].decode(errors="replace")
        screen, heard, *lines = text.splitlines()
        return Report((front, beside), arena, (end, start), screen, heard, tuple(lines))

    def until(self, what: str, is_right: Callable[[Report], bool], patience: float = PATIENCE) -> Report:
        end = time.monotonic() + patience
        while not is_right(report := self.report()):
            assert time.monotonic() < end, f"it never came to {what}: {report}"
            self.check()
            time.sleep(0.05)
        return report

    def on(self, screen: str, words: str = "") -> Report:
        return self.until(f"{screen} {words}", lambda report: report.screen == screen and report.says(words))

    def key(self, key: str) -> None:
        self.press(key, 100)

    def go_to(self, words: str) -> None:
        time.sleep(SEEN)
        first = self.report().row()
        while (row := self.report().row()) != words:
            self.key("down")
            now = self.until("another row", lambda report: report.row() != row).row()
            assert now != first, f"there is no {words}"

    def choose(self, words: str) -> None:
        self.go_to(words)
        self.key("ok")

    def back(self) -> None:
        time.sleep(SEEN)
        self.key("back")

    def item(self, name: str) -> None:
        """From the list to what can be done with this one."""
        self.on("files.list")
        self.choose(name)
        self.on("files.item")

    def lend(self, name: str) -> Computer:
        self.item(name)
        return self.lend_this()

    def lend_this(self) -> Computer:
        self.choose("To the PC")
        self.on("files.lent")
        computer = self.computer()
        computer.configure()
        self.on("files.lent", "On the computer")
        return computer

    def stack_used(self) -> tuple[int, int]:
        """The most that it ever had, and what there is."""
        end, start = self.report().stack
        ram = self.ram()[end - boot.RAM : start - boot.RAM]
        words = struct.unpack(f"<{len(ram) // 4}I", ram)
        unused = next((at for at, word in enumerate(words) if word != PAINT), len(words))
        return len(ram) - unused * 4, len(ram)


class Bench(NamedTuple):
    device: Device
    disk: Disk
    card: Path


NEW = "1 MB.img"


def is_made(bench: Bench) -> None:
    device = bench.device
    device.on("files.list")
    device.choose("disks")
    device.until("the images", lambda report: report.says("Taken.img"))
    device.choose("More")
    device.on("files.folder")
    device.choose("New disk")
    device.on("files.new-disk.size")
    device.go_to("128 MB")
    device.choose("1 MB")
    device.on("files.new-disk.name")
    # From the first letter of the keyboard to the last of the commands beside it.
    for key in ("left", "down", "down", "down", "down", "ok"):
        time.sleep(0.3)
        device.key(key)
    device.on("files.new-disk", "Disk made")
    assert device.on("files.item").row() == "To the PC"
    # Nothing goes to the computer before the key.
    time.sleep(2)
    with device.computer() as computer:
        open_port(computer)
        computer.tell(0x21, 0x22, 0, 0)


def is_lent_beside(bench: Bench) -> None:
    device, disk, card = bench
    with device.lend_this() as computer:
        assert command(computer, b"\x25" + bytes(9), wants=8) == struct.pack(">II", disk.blocks - 1, BLOCK)
        for at in range(100, 100 + 8 * PIECE, PIECE):
            disk.write(computer, at)
        # The person goes on, and nobody else gets the file.
        time.sleep(SEEN)
        device.key("ok")
        device.on("files.item")
        device.choose("Delete")
        device.on("files.delete")
        device.choose("To trash")
        device.on("sdcard.in-use", "This file is in use")
        device.back()
        device.on("files.deleted", "It is open somewhere else")
        device.back()
        device.on("files.item")
        device.back()
        device.until("the row that says so", lambda report: report.says(f"{NEW}|On the PC"))
        disk.write(computer, 1000)
        disk.is_there(computer)
        eject(computer)
    # The person did it over there, so nothing is said here.
    device.until("the row as it was", lambda report: report.screen == "files.list" and not report.says("On the PC"))
    with card.open("rb") as image, mmap.mmap(image.fileno(), 0, access=mmap.ACCESS_READ) as blocks:
        for at in (100, 101, 1000, 1000 + PIECE - 1):
            assert blocks.find(disk.known[at]) >= 0, f"block {at} is not on the card"


def goes_back(bench: Bench) -> None:
    """The person presses Back while the computer writes."""
    device, disk, _ = bench
    with device.lend(NEW) as computer, ThreadPoolExecutor(1) as other:
        writes = other.submit(disk.write_until_it_ends, computer)
        time.sleep(2)
        device.key("back")
        assert writes.result() > 0
    device.on("files.lent", "The computer was still writing")
    device.back()
    device.on("files.item")
    with device.lend_this() as computer:
        disk.is_there(computer)
        # Long after the last write.
        device.back()
        wait_until_gone(computer)
    device.on("files.item")
    device.back()


def is_dropped(bench: Bench) -> None:
    device = bench.device
    with device.lend("Dropped.img") as computer:
        wait_until_gone(computer)
    device.on("files.item")
    device.choose("Delete")
    device.on("files.delete")
    device.choose("To trash")
    device.on("files.deleted")
    device.until("the list without it", lambda report: report.screen == "files.list" and not report.says("Dropped.img"))


def cable_is_taken(bench: Bench) -> None:
    device = bench.device
    with device.lend("Taken.img") as computer:
        wait_until_gone(computer)
    device.on("files.lent", "Something else uses the cable")
    device.back()
    device.on("files.item")
    device.back()


def cable_is_pulled(bench: Bench) -> None:
    device, disk, _ = bench
    with device.lend(NEW) as computer:
        time.sleep(SEEN)
        device.key("ok")
        device.on("files.item")
        disk.write(computer, 300)
        device.cable("unplug")
    # Wherever the person is.
    device.on("files.lent-over", "The last changes may be missing")
    device.back()
    device.on("files.item")
    device.choose("To the PC")
    device.on("files.lent", "Plug in the cable")
    device.cable("plug")
    with device.computer() as computer:
        computer.configure()
        disk.is_there(computer)
        eject(computer)
    device.on("files.lent", "All is saved")
    device.back()
    device.on("files.item")
    device.back()


def card_is_pulled(bench: Bench) -> None:
    device = bench.device
    with device.lend(NEW) as computer:
        device.card(False)
        wait_until_gone(computer)
    device.on("files.lent", "SD card")
    device.card(True)
    time.sleep(3)
    device.back()
    device.on("files.item")
    device.back()


def is_no_disk(bench: Bench) -> None:
    device = bench.device
    device.item("Note.img")
    device.choose("To the PC")
    device.on("files.lent", "This file is not a disk")
    device.back()
    device.on("files.item")
    device.back()


def program_asks(bench: Bench) -> None:
    device = bench.device
    with device.computer() as computer:
        open_port(computer)
        computer.write(1, b"now")
        assert computer.read(2) == b"yes"
        heard = device.until("what the program hears", lambda report: report.heard.startswith("Taken")).heard
        computer.write(1, b"?")
        assert computer.read(2).decode() == heard == "Taken Agent", heard
        # It goes away from the cable, and asks from elsewhere.
        computer.write(1, b"later")
        assert computer.read(2) == b"yes"
        computer.tell(0x21, 0x22, 0, 0)
        wait_until_gone(computer)
    with device.computer() as computer:
        computer.configure()
        device.until("the disk of a program", lambda report: report.heard.startswith("Lent"))
        try:
            command(computer, move(True, 100, 1), bytes(BLOCK))
        except AssertionError:
            pass
        else:
            raise AssertionError("it was written")
        # Back stops a program.
        device.back()
        wait_until_gone(computer)
    device.until("the end of it", lambda report: report.heard.startswith("Stopped"))


STEPS: dict[str, Callable[[Bench], None]] = {
    "a new image, and nothing for the computer yet": is_made,
    "one that goes on beside the screens, until the computer ejects it": is_lent_beside,
    "Back while the computer writes": goes_back,
    "a job that is dropped where it is": is_dropped,
    "a cable that something else takes": cable_is_taken,
    "a cable that is pulled, and one that is not there yet": cable_is_pulled,
    "a card that is pulled": card_is_pulled,
    "a file that is no disk": is_no_disk,
    "a program at the cable, and one that is not": program_asks,
}


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    random.seed(1)
    with tempfile.TemporaryDirectory(prefix="oxiflipper-card-") as folder:
        card = Path(folder) / "card.img"
        with card.open("wb") as image:
            image.truncate(CARD)
        device = Device(Path(sys.argv[1]).absolute(), card)
        try:
            bench = Bench(device, Disk((1 << 20) // BLOCK), card)
            for name, step in STEPS.items():
                try:
                    step(bench)
                    device.check()
                    print(f"  ok  {name}", flush=True)
                except Exception:
                    print(f"  BAD {name}\n{traceback.format_exc()}", flush=True)
                    with suppress(boot.Failure):
                        device.log()
                        device.show()
                    return 1
            (front, beside), arena = device.report().futures, device.report().arena
            used, stack = device.stack_used()
            print(f"     futures of {front} and {beside} bytes, {arena} bytes of the arena free, {used} of {stack} of stack")
        finally:
            device.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
