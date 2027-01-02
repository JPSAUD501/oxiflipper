#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/app_cable_test.rs in the emulator with a card, and is the computer at the other end of its cable.

    cargo firmware --example app_cable_test
    run.py target/thumbv7em-none-eabihf/release/examples/app_cable_test

It ends with 0 when the app was all that an app can be there and the command line came back after each, and 1 otherwise. The
emulator is the one of scripts/emulator/setup.sh, or the one that OXIFLIPPER_EMULATOR names.
"""

import os
import re
import struct
import sys
import tempfile
import time
import traceback
from collections.abc import Callable
from pathlib import Path

sys.path[:0] = [str(Path(__file__).resolve().parent.parent / name) for name in ("usb-test", "emulator")]
import disk as disks  # noqa: E402
from computer import Computer, Refused  # noqa: E402
from run import GAP, ask_reader, echo, exchange, last_answer, open_port, wait_until_gone  # noqa: E402

GOODBYE = b"bye"
DISK_BLOCKS = 4 << 11
DISK = {"apps_data/cable_test/a.img": bytes(DISK_BLOCKS * 512)}
A = 4


def turned(data: bytes) -> bytes:
    return bytes(byte ^ 0xFF for byte in data)


class Flipper(disks.Device):
    took = 0

    def app(self, letter: bytes) -> Computer:
        """Opens an app that becomes something, and is the computer that sees it. The command line is told before."""
        self.wait_until_ready()
        with self.computer() as computer:
            open_port(computer)
            first, second = computer.start_read(2), computer.start_read(2)
            seen = time.monotonic()
            computer.write(1, letter)
            assert (found := computer.wait(first) + computer.wait(second)) == b"yes" + GOODBYE, found
            wait_until_gone(computer)
        computer = self.computer()
        away = time.monotonic() - seen
        assert away >= GAP, f"it was away for {away:.3f} s"
        return computer

    def heard(self) -> str:
        """What the last app heard, without the bytes that it took."""
        with self.computer() as computer:
            open_port(computer)
            computer.write(1, b"?")
            took, _, heard = computer.read(2).decode().partition(" ")
        self.took = int(took)
        return heard

    def wait_until_ready(self) -> None:
        """It looks at the card first."""
        end = time.monotonic() + 30
        while self.heard() == "starting":
            assert time.monotonic() < end, "no app can open"
            time.sleep(0.1)


def keyboard(flipper: Flipper) -> None:
    with flipper.app(b"k") as computer:
        found = computer.describe()
        assert found["product"][2:].decode("utf-16-le") == "Many things", found
        computer.tell(0x21, 9, 0x0201, 0, b"\1\1")
        assert computer.read(1)[3] == A
        # The person leaves it with Back, and the key that it held comes up before the keyboard goes.
        reads = [computer.start_read(1) for _ in range(3)]
        computer.tell(0x21, 9, 0x0201, 0, b"\1\2")
        assert (report := computer.wait(reads[0]))[0] == 1 and A not in report[1:], report
        wait_until_gone(computer)
    assert (heard := flipper.heard()) .endswith("+Stopped"), heard


def beside_the_console(flipper: Flipper) -> None:
    with flipper.app(b"1") as computer:
        for length in (2, 64, 1000):
            echo(computer, 1, 2, os.urandom(length))
        open_port(computer, 1)
        for _ in range(100):
            data = os.urandom(63)
            computer.write(4, data)
            assert computer.read(5) == turned(data), "the app got other bytes"
        exchange(computer, 1, 2, b"still the console")
        goodbye = computer.start_read(2)
        computer.write(4, b"q")
        assert computer.wait(goodbye) == GOODBYE
        wait_until_gone(computer)
    assert (heard := flipper.heard()).endswith("+"), heard


def two_ports(flipper: Flipper) -> None:
    with flipper.app(b"2") as computer:
        computer.configure()
        for port, out, back in ((0, 1, 2), (1, 4, 5)):
            computer.tell(0x21, 0x22, 3, port * 2)
            computer.write(out, b"hello")
            assert computer.read(back) == turned(b"hello")
        computer.write(1, b"q")
        wait_until_gone(computer)


def of_its_own(flipper: Flipper) -> None:
    with flipper.app(b"o") as computer:
        whole = computer.descriptor(2)
        assert whole[9:].hex() == "0904000002ff0000000705810240000007050102400000", whole.hex()
        assert b"WINUSB" in computer.ask(0xC0, 0x20, 0, 7, 255)
        computer.configure()
        assert computer.ask(0xC1, 1, 0x1234, 0, 2) == b"\x12\x34"
        try:
            computer.ask(0xC1, 2, 0, 0, 2)
            raise AssertionError("the app does not know that")
        except Refused:
            pass
        for _ in range(100):
            data = os.urandom(64)
            computer.write(1, data)
            assert computer.read(1) == turned(data)
        computer.write(1, b"q")
        wait_until_gone(computer)


def card(flipper: Flipper) -> None:
    with flipper.app(b"c") as computer:
        assert computer.describe()["product"][2:].decode("utf-16-le") == "Many things"
        assert computer.read(3) == b"\x50\3", "a card is in it"
        assert ask_reader(computer, 0x62) == (0, 0, b"\x3b\0")
        assert ask_reader(computer, 0x6F, b"\0\1\0\0\3abc") == (0, 0, b"\x61\3")
        assert ask_reader(computer, 0x6F, b"\0\xc0\0\0\3") == (0, 0, turned(b"abc") + b"\x90\0")
        news = computer.start_read(3)
        computer.write(1, struct.pack("<BIBB3x", 0x6F, 5, 0, 7) + b"\0\xff\0\0\0")
        assert computer.wait(news) == b"\x50\2", "the card went with the app"
        wait_until_gone(computer)


def disk(flipper: Flipper) -> None:
    with flipper.app(b"d") as computer:
        computer.configure()
        assert disks.command(computer, b"\x25" + bytes(9), wants=8) == struct.pack(">II", DISK_BLOCKS - 1, 512)
        data = os.urandom(8 * 512)
        disks.command(computer, disks.move(True, 100, 8), data)
        assert disks.command(computer, disks.move(False, 100, 8), wants=len(data)) == data
        disks.command(computer, b"\x1b\0\0\0\x02\0")
        wait_until_gone(computer)
    assert (heard := flipper.heard()) == "+Whole", heard


def refused(flipper: Flipper) -> None:
    """The command line stays, because the app gets nothing."""
    flipper.wait_until_ready()
    with flipper.computer() as computer:
        open_port(computer)
        computer.write(1, b"r")
        assert computer.read(2) == b"yes"
        time.sleep(1)
        computer.write(1, b"?")
        answer = computer.read(2).decode()
        assert re.fullmatch(r"\d+ InUse\(Other\)", answer), answer


def pulled(flipper: Flipper) -> None:
    """The app goes on when the cable comes back, with a computer that knows nothing of what was before."""
    with flipper.app(b"1") as computer:
        open_port(computer, 0)
        open_port(computer, 1)
        for _ in range(20):
            computer.line.submit(4, False, data=os.urandom(64))
        flipper.cable("unplug")
    time.sleep(3)
    flipper.cable("plug")
    with flipper.computer() as computer:
        computer.configure()
        computer.tell(0x21, 0x22, 3, 2)
        computer.write(4, b"again")
        assert computer.read(5) == turned(b"again")
        computer.write(4, b"q")
        wait_until_gone(computer)
    assert (heard := flipper.heard()) .endswith("-+"), heard


def terminal(flipper: Flipper) -> None:
    """The app has a command beside those of the firmware, for as long as it is open."""

    def types(computer: Computer, line: bytes, until: bytes) -> bytes:
        computer.write(1, line)
        seen = b""
        while not seen.endswith(until):
            seen += computer.read(2)
        return seen

    flipper.wait_until_ready()
    prompt = b"\r\n>: "
    with flipper.computer() as computer:
        open_port(computer)
        computer.write(1, b"t")
        seen = b""
        while not seen.endswith(prompt):
            seen += computer.read(2)
        assert (seen := types(computer, b"turn hello\r", prompt)) == b"turn hello\r\nolleh" + prompt, seen
        types(computer, b"turn wait\r", b"...")
        assert (seen := types(computer, b"\3", prompt)) == prompt, seen
        types(computer, b"turn keys\r", b"\r\n")
        types(computer, b"a", b"Letter('a') ")
        types(computer, b"\x1b[A", b"Up ")
        assert (seen := types(computer, b"\r", prompt)) == b"!" + prompt, seen
        types(computer, b"turn close\r", prompt)
        assert b"could not find command" in types(computer, b"turn hello\r", prompt)
    assert (heard := flipper.heard()) == "Interrupted", heard


STEPS: dict[str, Callable[[Flipper], None]] = {
    "a keyboard": keyboard,
    "a port beside the console": beside_the_console,
    "two ports": two_ports,
    "a device of its own": of_its_own,
    "a card in a reader": card,
    "a disk": disk,
    "what it may not have": refused,
    "a cable that is pulled": pulled,
    "a command in the terminal": terminal,
}


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    held = True
    for name, step in STEPS.items():
        with tempfile.TemporaryDirectory(prefix="cable-") as scratch:
            card = disks.fill(Path(scratch), Path(sys.argv[1]), DISK)
            held &= runs(name, step, card)
    return 0 if held else 1


def runs(name: str, step: Callable[[Flipper], None], card: Path) -> bool:
    flipper = Flipper(Path(sys.argv[1]).absolute(), card)
    try:
        step(flipper)
        with flipper.computer() as computer:
            echo(computer, 1, 2, b"the command line is back")
        flipper.heard()
        flipper.check()
        print(f"  ok  {name}, with {flipper.took} bytes", flush=True)
        return True
    except Exception:
        print(f"  BAD {name}\n{traceback.format_exc()}", flush=True)
        return False
    finally:
        flipper.close()


if __name__ == "__main__":
    sys.exit(main())
