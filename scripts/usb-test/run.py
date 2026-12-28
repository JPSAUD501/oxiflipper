#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/usb_test.rs in the emulator, and plays the computer at the other end of its cable.

    cargo firmware --example usb_test
    run.py target/thumbv7em-none-eabihf/release/examples/usb_test [STEP...]

It ends with 0 when every role was as Momentum's and did its work, and 1 when one did not. The emulator is the one of
scripts/emulator/setup.sh, or the one that OXIFLIPPER_EMULATOR names.
"""

import os
import socket
import struct
import subprocess
import sys
import time
import traceback
from collections.abc import Callable
from contextlib import suppress
from pathlib import Path

from computer import EMULATOR, Computer, Refused

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import Trial  # noqa: E402

UPSTREAM = Path(__file__).parents[2] / "crates/usb/tests/upstream"
LINE_CODING = struct.pack("<IBBB", 9600, 2, 2, 7)
BLOCK = 512
GAP = 0.5
"""For how many seconds a computer sees nothing between two roles."""


def upstream(name: str) -> dict[str, bytes]:
    lines = (line.split(": ") for line in (UPSTREAM / f"{name}.txt").read_text().splitlines())
    return {what: bytes.fromhex(data) for what, data in lines}


def differing(found: dict[str, bytes], name: str) -> dict[str, tuple[str, str]]:
    """What a computer reads here, and of Momentum."""
    wanted = upstream(name)
    return {
        what: (found.get(what, b"").hex(), wanted.get(what, b"").hex())
        for what in found.keys() | wanted.keys()
        if found.get(what) != wanted.get(what)
    }


class Flipper(Trial):
    """In the time of this computer, because the one that asks lives in it."""

    def __init__(self, firmware: Path, keys: dict[int, bytes] | None = None, card: Path | None = None):
        with socket.create_server(("127.0.0.1", 0)) as free:
            self.port = free.getsockname()[1]
        super().__init__(firmware.absolute(), EMULATOR, "--usbip", str(self.port), counts=False, keys=keys, card=card)

    def cable(self, how: str) -> None:
        subprocess.run(self.launcher("usb", how), check=True, stdout=subprocess.DEVNULL)

    def computer(self) -> Computer:
        return Computer(self.port, patience=60)

    def next(self, seen: float) -> Computer:
        """The computer that sees another role, after the one before was last seen."""
        computer = self.computer()
        away = time.monotonic() - seen
        assert away >= GAP, f"it was away for {away:.3f} s"
        return computer

    def become(self, letter: bytes) -> Computer:
        """Asks the command line for another role, and is the computer that sees it."""
        with self.computer() as computer:
            open_port(computer)
            seen = last_answer(computer, 2, letter, b"yes")
        return self.next(seen)

    def is_command_line(self) -> None:
        with self.computer() as computer:
            assert not (other := differing(computer.describe(), "serial")), other
            echo(computer, 1, 2, b"and it works")

    def tells(self, letter: bytes) -> str:
        """What the command line answers to a letter that asks about something."""
        with self.computer() as computer:
            open_port(computer)
            computer.write(1, letter)
            return computer.read(2).decode()


def open_port(computer: Computer, port: int = 0) -> None:
    if port == 0:
        computer.configure()
    computer.tell(0x21, 0x22, 3, port * 2)


def last_answer(computer: Computer, back: int, question: bytes, wanted: bytes) -> float:
    """The answer comes, although the role goes away right after it. A computer has its read ready before it asks. Gives
    when it asked, because the role was still there."""
    answer = computer.start_read(back)
    asked = time.monotonic()
    computer.write(1, question)
    assert (found := computer.wait(answer)) == wanted, found
    wait_until_gone(computer)
    return asked


def wait_until_gone(computer: Computer) -> None:
    end = time.monotonic() + 20
    with suppress(OSError, Refused):
        while time.monotonic() < end:
            computer.descriptor(1, length=18)
            time.sleep(0.02)
        raise AssertionError("it is still there")


def stays(computer: Computer) -> None:
    end = time.monotonic() + 2
    while time.monotonic() < end:
        computer.descriptor(1, length=18)
        time.sleep(0.02)


def echo(computer: Computer, out: int, back: int, data: bytes, port: int = 0) -> None:
    open_port(computer, port)
    exchange(computer, out, back, data)


def exchange(computer: Computer, out: int, back: int, data: bytes) -> None:
    sent = computer.line.submit(out, False, data=data)
    found = b""
    while len(found) < len(data):
        found += computer.read(back)
    computer.wait(sent)
    assert found == data, f"{len(data)} bytes came back as others"


def serial(flipper: Flipper) -> None:
    with flipper.computer() as computer:
        assert not (other := differing(computer.describe(), "serial")), other
        computer.tell(0x21, 0x20, 0, 0, LINE_CODING)
        assert computer.ask(0xA1, 0x21, 0, 0, 7) == LINE_CODING
        # Nobody reads yet. Two packets have a place on each way, and the session has one in its hands.
        open_port(computer)
        for letter in "ABCDE":
            computer.write(1, letter.encode())
        assert b"".join(computer.read(2) for _ in range(5)) == b"ABCDE"
        for length in (1, 63, 64, 65, 128, 4096):
            echo(computer, 1, 2, bytes(at % 251 for at in range(length)))


def visits(flipper: Flipper) -> None:
    """Neither a session that ends nor a program that leaves takes the device from the computer."""
    with flipper.computer() as computer:
        echo(computer, 1, 2, b"first")
        computer.write(1, b"q")
        stays(computer)
        for data in (b"second", b"third"):
            computer.tell(0x21, 0x22, 0, 0)
            stays(computer)
            computer.tell(0x21, 0x22, 3, 0)
            exchange(computer, 1, 2, data)


def last_answers(flipper: Flipper) -> None:
    for _ in range(10):
        with flipper.become(b"s") as computer:
            computer.configure()
            seen = last_answer(computer, 1, bytes(64), b"\xff" * 64)
        with flipper.next(seen):
            pass


def two_ports(flipper: Flipper) -> None:
    with flipper.become(b"2") as computer:
        assert not (other := differing(computer.describe(), "serial-twice")), other
        open_port(computer)
        data = os.urandom(1024)
        echo(computer, 1, 5, data, 1)
        echo(computer, 4, 2, data, 1)
        computer.tell(0x21, 0x22, 0, 0)
        wait_until_gone(computer)
    flipper.is_command_line()


def keyboard(flipper: Flipper, letter: bytes, name: str) -> None:
    with flipper.become(letter) as computer:
        # It can wake the computer, and its map has more keys: see crates/usb/tests/roles.rs.
        assert differing(computer.describe(), name).keys() == {"configuration", "report map"}
        computer.tell(0x21, 9, 0x0201, 0, b"\1\1")
        assert [computer.read(1)[3] for _ in range(3)] == [4, 0, 0]
        computer.tell(0x21, 9, 0x0201, 0, b"\1\2")
        # The last only says again that no key is down, and the keyboard may be gone before it is read.
        assert [computer.read(1)[3] for _ in range(2)] == [4, 0]
        wait_until_gone(computer)
    flipper.is_command_line()


def security_key(flipper: Flipper) -> None:
    with flipper.become(b"s") as computer:
        assert not (other := differing(computer.describe(), "security-key")), other
        for _ in range(20):
            question = b"\1" + os.urandom(63)
            computer.write(1, question)
            assert computer.read(1) == bytes(byte ^ 0xFF for byte in question)
        last_answer(computer, 1, bytes(64), b"\xff" * 64)
    flipper.is_command_line()


def command(computer: Computer, what: bytes, data: bytes = b"", wants: int = 0) -> bytes:
    head = struct.pack("<4sIIBBB", b"USBC", 7, wants or len(data), 0x80 if wants else 0, 0, len(what))
    computer.write(1, head + what.ljust(16, b"\0"))
    if data:
        computer.write(1, data)
    found = b""
    while len(found) < wants:
        found += computer.read(2)
    status = computer.read(2)
    assert status == struct.pack("<4sIIB", b"USBS", 7, 0, 0), status.hex()
    return found


def move(write: bool, first: int, blocks: int) -> bytes:
    return struct.pack(">BBIBHB", 0x2A if write else 0x28, 0, first, 0, blocks, 0)


def disk(flipper: Flipper) -> None:
    with flipper.become(b"d") as computer:
        assert not (other := differing(computer.describe(), "disk")), other
        assert command(computer, b"\x12\0\0\0\x24\0", wants=36)[8:] == b"Flipper Mass Storage    0001"
        assert command(computer, b"\x25" + bytes(9), wants=8) == struct.pack(">II", 47, BLOCK)
        data = os.urandom(20 * BLOCK)
        command(computer, move(True, 20, 20), data)
        assert command(computer, move(False, 19, 22), wants=22 * BLOCK) == bytes(BLOCK) + data + bytes(BLOCK)
        command(computer, b"\x1b\0\0\0\x02\0")
        wait_until_gone(computer)
    flipper.is_command_line()


def ask_reader(computer: Computer, kind: int, data: bytes = b"") -> tuple[int, int, bytes]:
    """What the slot has, with whether it was refused, then why, and what came back."""
    message = struct.pack("<BIBB3x", kind, len(data), 0, 7) + data
    for at in range(0, len(message), 64):
        computer.write(1, message[at : at + 64])
    return hear_reader(computer)


def hear_reader(computer: Computer) -> tuple[int, int, bytes]:
    answer = computer.read(2)
    while len(answer) % 64 == 0:
        answer += computer.read(2)
    _, length, slot, number, has, why, _ = struct.unpack_from("<BIBBBBB", answer)
    assert (length, slot, number) == (len(answer) - 10, 0, 7), answer.hex()
    return has, why, answer[10:]


def card_reader(flipper: Flipper) -> None:
    with flipper.become(b"c") as computer:
        # It is one that computers know. Nobody named it, it has no serial number, it gives 5 V, and it has an endpoint
        # for its news: see crates/usb/tests/roles.rs.
        found, wanted = computer.describe(), upstream("card-reader")
        device, whole = bytearray(wanted["device"]), bytearray(wanted["configuration"])
        device[8:12], device[14:17] = b"\x6b\x07\x21\x3a", bytes(3)
        whole[2], whole[13], whole[23] = len(whole) + 7, 3, 1
        assert found["device"] == device, found
        assert found["configuration"] == whole + b"\7\5\x83\3\x08\0\x10", found
        assert computer.read(3) == b"\x50\3", "a card is in it"
        assert ask_reader(computer, 0x62) == (0, 0, b"\x3b\0")

        def question(first: int, length: int) -> tuple[bytes, bytes]:
            """A command with so many bytes, which wants all that there is, and what the card says to it."""
            data = os.urandom(length - 6)
            asked = bytes([first]) + os.urandom(3) + bytes([len(data)]) + data + b"\0"
            return asked, bytes(byte ^ 0xFF for byte in asked[:256]) + b"\x90\0"

        # The second ends with its packet, and the last is the longest one that there is.
        for length in (7, 54, 255, 261):
            asked, wanted = question(1, length)
            assert ask_reader(computer, 0x6F, asked) == (0, 0, wanted)
        # A slow one says so once a second, and one that is stopped says nothing more.
        asked, wanted = question(9, 20)
        assert ask_reader(computer, 0x6F, asked) == (0x80, 1, b"")
        assert hear_reader(computer) == (0x80, 1, b"")
        assert hear_reader(computer) == (0, 0, wanted)
        assert ask_reader(computer, 0x6F, asked) == (0x80, 1, b"")
        computer.tell(0x21, 1, 0x0700, 0)
        assert ask_reader(computer, 0x72) == (0, 0, b"")
        time.sleep(3)
        assert ask_reader(computer, 0x63) == (1, 0, b"")
        assert ask_reader(computer, 0x62) == (0, 0, b"\x3b\0")
        news = computer.start_read(3)
        assert ask_reader(computer, 0x6F, bytes(5)) == (0, 0, b"\xff" * 5 + b"\x90\0")
        assert computer.wait(news) == b"\x50\2", "the card is out"
        wait_until_gone(computer)
    flipper.is_command_line()


def crowded(flipper: Flipper) -> None:
    """There is no memory for the keyboard, so it comes 2 s later."""
    with flipper.computer() as computer:
        open_port(computer)
        seen = last_answer(computer, 2, b"f", b"yes")
    with flipper.computer() as computer:
        assert time.monotonic() - seen > 2, "it came with no memory"
        computer.configure()
        computer.tell(0x21, 9, 0x0201, 0, b"\1\2")
        assert [computer.read(1)[3] for _ in range(2)] == [4, 0]
        wait_until_gone(computer)
    flipper.is_command_line()


def another_plug(flipper: Flipper) -> None:
    """Without a cable nothing is left of a role, and the next cable is known as another one."""
    assert flipper.tells(b"u") == 'Some(Program("computer.py"))'
    assert flipper.tells(b"p") == "a new one"
    assert flipper.tells(b"p") == "the same"
    # Another role in between is no other cable.
    keyboard(flipper, b"k", "keyboard")
    assert flipper.tells(b"p") == "the same"
    flipper.cable("unplug")
    time.sleep(5)
    flipper.cable("plug")
    assert flipper.tells(b"z") == "rested"
    assert flipper.tells(b"p") == "a new one"


def pulled_cable(flipper: Flipper) -> None:
    """In the middle of a write that nobody takes, and of a read of the disk."""
    with flipper.computer() as computer:
        open_port(computer)
        for _ in range(50):
            computer.line.submit(1, False, data=os.urandom(64))
        flipper.cable("unplug")
    time.sleep(2)
    flipper.cable("plug")
    flipper.is_command_line()

    with flipper.become(b"d") as computer:
        computer.configure()
        head = struct.pack("<4sIIBBB", b"USBC", 7, 40 * BLOCK, 0x80, 0, 10)
        computer.write(1, head + move(False, 0, 40).ljust(16, b"\0"))
        computer.read(2)
        flipper.cable("unplug")
    time.sleep(2)
    flipper.cable("plug")
    flipper.is_command_line()


def dropped_jobs(flipper: Flipper) -> None:
    """Forty roles, each dropped at another moment while the computer asks without a pause."""
    with flipper.computer() as computer:
        open_port(computer)
        computer.write(1, b"x")
        wait_until_gone(computer)
    asked, seen, end = 0, set[int](), time.monotonic() + 300
    while time.monotonic() < end:
        with suppress(OSError, Refused), Computer(flipper.port, patience=0) as computer:
            product = struct.unpack_from("<H", computer.descriptor(1, length=18), 10)[0]
            whole = computer.descriptor(2)
            if product == 0x5740 and whole[4] == 2:
                break
            seen.add(product)
            computer.configure()
            while time.monotonic() < end:
                computer.descriptor(1, length=18)
                asked += 1
    print(f"     {asked} questions to {len(seen)} kinds of device", flush=True)
    assert len(seen) == 4, seen
    flipper.is_command_line()


def lock(flipper: Flipper) -> None:
    with flipper.computer() as computer:
        open_port(computer)
        seen = last_answer(computer, 2, b"l", b"yes")
    flipper.is_command_line()
    assert time.monotonic() - seen > 3, "it was there while it was locked"


STEPS: dict[str, Callable[[Flipper], None]] = {
    "the command line": serial,
    "programs that come and go": visits,
    "answers right before a change": last_answers,
    "two ports": two_ports,
    "a keyboard": lambda flipper: keyboard(flipper, b"k", "keyboard"),
    "a keyboard with another name": lambda flipper: keyboard(flipper, b"n", "keyboard-named"),
    "a security key": security_key,
    "a disk": disk,
    "a card reader": card_reader,
    "a role without memory": crowded,
    "a cable that is another one": another_plug,
    "a cable that is pulled": pulled_cable,
    "jobs that are dropped": dropped_jobs,
    "a lock": lock,
}


def trials[F: Flipper](steps: dict[str, Callable[[F], None]], help: str | None, start: Callable[[Path], F]) -> int:
    if len(sys.argv) < 2:
        print(help, file=sys.stderr)
        return 2
    held = True
    wanted = sys.argv[2:] or steps
    for name, step in ((name, step) for name, step in steps.items() if name in wanted):
        with start(Path(sys.argv[1])) as flipper:
            try:
                step(flipper)
                print(f"  ok  {name}, and the last job took {flipper.tells(b'm')} bytes", flush=True)
            except Exception:
                held = False
                print(f"  BAD {name} {flipper.fault()}\n{traceback.format_exc()}", flush=True)
    return 0 if held else 1


if __name__ == "__main__":
    sys.exit(trials(STEPS, __doc__, Flipper))
