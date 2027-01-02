#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/disk_test.rs in the emulator with a card, and is the computer that gets a file of it as a disk.

    cargo firmware --example disk_test
    disk.py target/thumbv7em-none-eabihf/release/examples/disk_test

The card is a new one, with the code of the disk, which is not in the program but beside it. The disk ends in every way
that there is, and each time this looks whether the file has all that the computer was told that it wrote. It ends with 0
when all of that held, and 1 when it did not. The emulator is the one of scripts/emulator/setup.sh, or the one that
OXIFLIPPER_EMULATOR names.
"""

import os
import random
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import traceback
from collections.abc import Callable
from contextlib import suppress
from pathlib import Path

from computer import Computer, Refused
from run import BLOCK, command, last_answer, move, open_port, wait_until_gone

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
import boot  # noqa: E402

CARD = 256 << 20
BLOCKS = (4 << 20) // BLOCK
PIECE = 32
"""So many blocks go in one write."""


class Device(boot.Flipper):
    """In the time of this computer, because the one that asks lives in it."""

    def __init__(self, firmware: Path, card: Path):
        with socket.create_server(("127.0.0.1", 0)) as free:
            self.port = free.getsockname()[1]
        super().__init__(firmware, card, ["--usbip", str(self.port)], 60)
        self.connect()

    def cable(self, how: str) -> None:
        # The launcher asks the emulator too, which listens to one at a time.
        if self.monitor:
            self.monitor.close()
            self.monitor = None
        subprocess.run(self.launcher("usb", how), check=True, stdout=subprocess.DEVNULL)
        self.connect()

    def card(self, is_in: bool) -> None:
        if answer := self.command(f"qom-set /machine sd-card {'on' if is_in else 'off'}").strip():
            raise AssertionError(answer)

    def computer(self) -> Computer:
        return Computer(self.port, patience=60)

    def become(self, letter: bytes) -> Computer:
        with self.computer() as computer:
            open_port(computer)
            last_answer(computer, 2, letter, b"yes")
        computer = self.computer()
        computer.configure()
        return computer

    def ended(self) -> tuple[str, int, int, int]:
        """How the last wish went, how often another desk heard that the file is in use and how often anything else, and
        the memory that the disk took."""
        end = time.monotonic() + 60
        while time.monotonic() < end:
            with self.computer() as computer:
                open_port(computer)
                computer.write(1, b"?")
                how, in_use, others, took = computer.read(2).decode().split(" ")
            if how:
                return how, int(in_use), int(others), int(took)
            time.sleep(0.2)
        raise AssertionError("it never said how that went")

    def ends(self, wanted: str, is_bothered: bool = True) -> None:
        how, in_use, others, took = self.ended()
        assert how == wanted, f"it ended as {how}"
        assert others == 0, f"another desk got the file {others} times"
        assert not is_bothered or in_use > 0, "nobody was told that the file is in use"
        print(f"     {how}: {in_use} times in use for others, and {took} bytes of the arena", flush=True)


class Disk:
    """What the computer knows that is on it."""

    def __init__(self, blocks: int = BLOCKS) -> None:
        self.blocks = blocks
        self.known = dict[int, bytes]()

    def write(self, computer: Computer, first: int) -> None:
        data = os.urandom(PIECE * BLOCK)
        # Until it is told how that went, these can have either.
        for at in range(PIECE):
            self.known.pop(first + at, None)
        command(computer, move(True, first, PIECE), data)
        for at in range(PIECE):
            self.known[first + at] = data[at * BLOCK : (at + 1) * BLOCK]

    def write_until_it_ends(self, computer: Computer) -> int:
        for at in range(10_000):
            try:
                self.write(computer, random.randrange(100, self.blocks - PIECE))
            except (OSError, Refused, AssertionError):
                print(f"     after {at} writes", flush=True)
                return at
        raise AssertionError("it never ended")

    def is_there(self, computer: Computer) -> None:
        for at, data in self.known.items():
            assert command(computer, move(False, at, 1), wants=BLOCK) == data, f"block {at} is another one"

    def is_whole(self, device: Device) -> None:
        with device.become(b"d") as computer:
            self.is_there(computer)
            eject(computer)
        device.ends("Ejected", is_bothered=False)


def eject(computer: Computer) -> None:
    command(computer, b"\x1b\0\0\0\x02\0")
    wait_until_gone(computer)


def is_an_image(device: Device, disk: Disk) -> None:
    with device.computer() as computer:
        open_port(computer)
        computer.write(1, b"m")
        assert computer.read(2) == b"yes"
    assert (how := device.ended()[0]) == "Ok(())", how
    with device.become(b"d") as computer:
        found = computer.describe()
        assert found["serial"][2:].decode("utf-16-le") == "a", found
        assert command(computer, b"\x12\0\0\0\x24\0", wants=36)[8:] == b"Flipper Mass Storage    0001"
        assert command(computer, b"\x25" + bytes(9), wants=8) == struct.pack(">II", BLOCKS - 1, BLOCK)
        # A disk with one part, and in it a file system.
        parts = command(computer, move(False, 0, 1), wants=BLOCK)
        start, size = struct.unpack_from("<II", parts, 454)
        assert start + size == BLOCKS, parts.hex()
        part = command(computer, move(False, start, 1), wants=BLOCK)
        assert parts[510:] == part[510:] == b"\x55\xaa" and b"FAT" in part, part.hex()
        started = time.monotonic()
        for at in range(100, 100 + 32 * PIECE, PIECE):
            disk.write(computer, at)
        wrote = time.monotonic()
        for at in range(100, 100 + 32 * PIECE, 4 * PIECE):
            found = command(computer, move(False, at, 4 * PIECE), wants=4 * PIECE * BLOCK)
            assert found == b"".join(disk.known[at + place] for place in range(4 * PIECE))
        print(f"     512 KB in {wrote - started:.1f} s, and back in {time.monotonic() - wrote:.1f} s", flush=True)
        eject(computer)
    device.ends("Ejected")


def is_for_reading(device: Device, disk: Disk) -> None:
    with device.become(b"r") as computer:
        try:
            command(computer, move(True, 100, 1), bytes(BLOCK))
        except AssertionError:
            pass
        else:
            raise AssertionError("it was written")
        time.sleep(1)
        assert command(computer, move(False, 100, 1), wants=BLOCK) == disk.known[100]
        eject(computer)
    device.ends("Ejected")


def goes_back(device: Device, disk: Disk) -> None:
    """The person presses Back while the computer writes."""
    with device.become(b"b") as computer:
        assert disk.write_until_it_ends(computer) > 0
    device.ends("Stopped")
    disk.is_whole(device)


def cable_is_pulled(device: Device, disk: Disk) -> None:
    with device.become(b"d") as computer:
        for at in range(20):
            disk.write(computer, 200 + at * PIECE)
        # In the middle of one more.
        first = 2000
        for at in range(PIECE):
            disk.known.pop(first + at, None)
        head = struct.pack("<4sIIBBB", b"USBC", 7, PIECE * BLOCK, 0, 0, 10) + move(True, first, PIECE).ljust(16, b"\0")
        computer.write(1, head)
        computer.write(1, os.urandom(9 * BLOCK))
        device.cable("unplug")
    time.sleep(2)
    device.cable("plug")
    device.ends("Unplugged")
    disk.is_whole(device)


def card_is_pulled(device: Device, disk: Disk) -> None:
    for is_writing in (True, False):
        with device.become(b"d") as computer:
            disk.write(computer, 300)
            if is_writing:
                device.card(False)
                disk.write_until_it_ends(computer)
            else:
                time.sleep(1)
                device.card(False)
                wait_until_gone(computer)
        device.ends("File(Gone)")
        device.card(True)
        time.sleep(3)
        disk.is_whole(device)


STEPS: dict[str, Callable[[Device, Disk], None]] = {
    "an image that is made, written, read and ejected": is_an_image,
    "one that is only for reading": is_for_reading,
    "Back while the computer writes": goes_back,
    "a cable that is pulled in the middle of a write": cable_is_pulled,
    "a card that is pulled": card_is_pulled,
}


def fill(folder: Path, firmware: Path, more: dict[str, bytes] | None = None) -> Path:
    """A card with the code that `cargo firmware` put beside the program, and with these files."""
    card, files = folder / "card.img", folder / "files"
    parts = files / "oxiflipper/parts"
    parts.mkdir(parents=True)
    for piece in Path(f"{firmware}.pieces").glob("*.piece"):
        shutil.copy(piece, parts)
    for name, data in (more or {}).items():
        (files / name).parent.mkdir(parents=True, exist_ok=True)
        (files / name).write_bytes(data)
    maker = boot.EMULATOR / "scripts/make_sdcard.py"
    call = [sys.executable, maker, card, "--resources", files, "--size", f"{CARD >> 20}M"]
    subprocess.run(call, check=True, stdout=subprocess.DEVNULL)
    return card


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    random.seed(1)
    held = True
    with tempfile.TemporaryDirectory(prefix="oxiflipper-card-") as folder:
        firmware = Path(sys.argv[1]).absolute()
        device = Device(firmware, fill(Path(folder), firmware))
        try:
            disk = Disk()
            for name, step in STEPS.items():
                try:
                    step(device, disk)
                    device.check()
                    print(f"  ok  {name}", flush=True)
                except Exception:
                    held = False
                    print(f"  BAD {name}\n{traceback.format_exc()}", flush=True)
                    with suppress(boot.Failure):
                        device.log()
                    break
        finally:
            device.close()
    return 0 if held else 1


if __name__ == "__main__":
    sys.exit(main())
