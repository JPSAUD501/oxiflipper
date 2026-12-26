#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Logs in with the key of firmware/examples/usb_test.rs in the emulator, as programs on a computer do.

    cargo firmware --example usb_test
    login.py target/thumbv7em-none-eabihf/release/examples/usb_test

It ends with 0 when all of it went well, and 1 when something did not. It checks the signatures with openssl. The
emulator is as for run.py.
"""

import os
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from hashlib import sha256
from pathlib import Path

from computer import Computer
from run import Flipper, differing, keyboard, open_port, trials, wait_until_gone

EVERYONE = 0xFFFF_FFFF
PING, MESSAGE, INIT, ERROR = 0x81, 0x83, 0x86, 0xBF
LONGEST = 57 + 128 * 59
BUSY = b"\6"
DONE, NOBODY_AGREED = 0x9000, 0x6985
REGISTER, SIGN_IN = 1, 2
OK, BACK, LEFT = "ret", "backspace", "left"
ASKS_EVERY = 0.2
"""In seconds, as Chromium."""
CLOCK = 0x4000_7C1C
"""The counter of LPTIM1, which has 16 bits and goes on 32768 times a second."""
GAVE_UP = 1.5
"""After so many seconds without a program that asks, the key lets go of its question."""


class Wire:
    """What all programs of one computer share. Each of them gets every packet, and takes those of its channel."""

    def __init__(self, computer: Computer):
        self.computer = computer
        self.found = dict[int, list[bytes]]()
        self.reading = computer.start_read(1)

    def packet(self, channel: int) -> bytes:
        while not self.found.get(channel):
            packet = self.computer.wait(self.reading)
            self.reading = self.computer.start_read(1)
            assert len(packet) == 64, "nothing but whole packets"
            self.found.setdefault(int.from_bytes(packet[:4]), []).append(packet[4:])
        return self.found[channel].pop(0)


class Program:
    def __init__(self, wire: Wire):
        self.wire, self.channel = wire, EVERYONE
        nonce = os.urandom(8)
        self.start(INIT, nonce)
        while True:
            command, answer = self.answer()
            # Another program may have asked for one too.
            if command == INIT and answer[:8] == nonce:
                break
        self.channel = int.from_bytes(answer[8:12])

    def packets(self, command: int, data: bytes) -> list[bytes]:
        parts = [struct.pack(">BH", command, len(data)) + data[:57]]
        parts += [bytes([place]) + data[at : at + 59] for place, at in enumerate(range(57, len(data), 59))]
        return [(self.channel.to_bytes(4) + part).ljust(64, b"\0") for part in parts]

    def start(self, command: int, data: bytes, packets: int | None = None) -> None:
        for packet in self.packets(command, data)[:packets]:
            self.wire.computer.write(1, packet)

    def answer(self) -> tuple[int, bytes]:
        packet = self.wire.packet(self.channel)
        command, length = struct.unpack_from(">BH", packet)
        data, place = packet[3:], 0
        while len(data) < length:
            packet = self.wire.packet(self.channel)
            assert packet[0] == place, "a packet is missing"
            data, place = data + packet[1:], place + 1
        return command, data[:length]

    def ask(self, command: int, data: bytes) -> tuple[int, bytes]:
        self.start(command, data)
        return self.answer()

    def try_once(self, request: bytes) -> tuple[int, bytes]:
        command, answer = self.ask(MESSAGE, request)
        assert command == MESSAGE, (command, answer)
        return int.from_bytes(answer[-2:]), answer[:-2]

    def waits(self, request: bytes, seconds: float) -> None:
        """Asks again and again, and nobody agrees."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            assert self.try_once(request) == (NOBODY_AGREED, b"")
            time.sleep(ASKS_EVERY)

    def until_done(self, request: bytes) -> bytes:
        end = time.monotonic() + 10
        while time.monotonic() < end:
            status, answer = self.try_once(request)
            if status == DONE:
                return answer
            assert status == NOBODY_AGREED, hex(status)
            time.sleep(ASKS_EVERY)
        raise AssertionError("the key did not hear the yes")


def request(kind: int, data: bytes) -> bytes:
    return struct.pack(">BBBBBH", 0, kind, 3, 0, 0, len(data)) + data + bytes(2)


class Site:
    def __init__(self, name: str):
        self.name = sha256(name.encode()).digest()
        self.challenge = os.urandom(32)
        self.public = self.handle = b""

    def register(self) -> bytes:
        return request(REGISTER, self.challenge + self.name)

    def sign_in(self) -> bytes:
        return request(SIGN_IN, self.challenge + self.name + bytes([len(self.handle)]) + self.handle)

    def keep(self, answer: bytes) -> None:
        assert answer[0] == 5
        self.public, length, rest = answer[1:66], answer[66], answer[67:]
        self.handle, rest = rest[:length], rest[length:]
        head, size = (4, int.from_bytes(rest[2:4])) if rest[1] == 0x82 else (3, rest[2])
        # There is no certificate on the card, so the new key signs for itself.
        signature = rest[head + size :]
        self.check(b"\0" + self.name + self.challenge + self.handle + self.public, signature)

    def count(self, answer: bytes) -> int:
        assert answer[0] == 1, "somebody was there"
        self.check(self.name + answer[:5] + self.challenge, answer[5:])
        return int.from_bytes(answer[1:5])

    def check(self, signed: bytes, signature: bytes) -> None:
        curve = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200")
        with tempfile.TemporaryDirectory() as folder:
            files = {"key": curve + self.public, "signature": signature, "signed": signed}
            for name, data in files.items():
                (Path(folder) / name).write_bytes(data)
            call = ["openssl", "dgst", "-sha256", "-keyform", "DER", "-verify", "key", "-signature", "signature"]
            subprocess.run([*call, "signed"], cwd=folder, check=True, stdout=subprocess.DEVNULL)


def ask(flipper: Flipper, what: str) -> str:
    answer = flipper.ask(what)
    # The emulator talks to one at a time, and `flipperemu` needs it for the cable.
    flipper.monitor.close()
    flipper.monitor = None
    return answer


def press(flipper: Flipper, key: str) -> None:
    """Goes on while the key is still down, so that a program can ask meanwhile. `flipperemu press` takes longer than a
    question stays."""
    ask(flipper, f"sendkey {key} 300")


def rest(flipper: Flipper, seconds: float) -> None:
    """By the clock of the device, which goes slower than ours when this computer is busy."""
    def now() -> int:
        return int(ask(flipper, f"xp /1hx {CLOCK}").split()[-1], 16)

    before, left = now(), seconds * 32768
    while left > 0:
        time.sleep(0.1)
        after = now()
        left -= after - before & 0xFFFF
        before = after


def plugged(computer: Computer) -> Wire:
    computer.configure()
    return Wire(computer)


def ends(flipper: Flipper, computer: Computer, *wanted: str) -> None:
    """Back ends it, and the command line is there again."""
    press(flipper, BACK)
    wait_until_gone(computer)
    computer.line.close()
    flipper.is_command_line()
    assert (found := flipper.tells(b"t")) in wanted, found


def log_in(flipper: Flipper) -> None:
    with flipper.become(b"G") as computer:
        assert not (other := differing(computer.describe(), "security-key")), other
        program, site = Program(Wire(computer)), Site("example.com")
        assert program.try_once(request(3, b"")) == (DONE, b"U2F_V2")
        program.waits(site.register(), 6)
        press(flipper, OK)
        site.keep(program.until_done(site.register()))
        for count in (1, 2):
            program.waits(site.sign_in(), 1)
            press(flipper, OK)
            assert site.count(program.until_done(site.sign_in())) == count
        ends(flipper, computer, "asked 3, done 3, expired 0, computers 1")


def in_use(flipper: Flipper) -> None:
    """A program on the command line is not cut off, and its name is told. Without one, the key gets the cable."""
    with flipper.computer() as computer:
        open_port(computer)
        computer.write(1, b"g")
        assert computer.read(2) == b"yes"
        rest(flipper, 2)
        computer.write(1, b"w")
        assert computer.read(2) == b"computer.py"
        computer.write(1, b"g")
        assert computer.read(2) == b"yes"
        computer.tell(0x21, 0x22, 0, 0)
        wait_until_gone(computer)
    with flipper.computer() as computer:
        Program(plugged(computer))
        ends(flipper, computer, "asked 0, done 0, expired 0, computers 1")


def two_programs(flipper: Flipper) -> None:
    with flipper.become(b"G") as computer:
        wire = plugged(computer)
        one, other = Program(wire), Program(wire)
        assert one.channel != other.channel
        long = os.urandom(300)
        packets = one.packets(PING, long)
        for packet in packets[:3]:
            computer.write(1, packet)
        assert other.ask(PING, b"now") == (ERROR, BUSY)
        for packet in packets[3:]:
            computer.write(1, packet)
        assert one.answer() == (PING, long)
        assert other.ask(PING, b"now") == (PING, b"now")

        # The yes is for the one that asked first, and the other has to wait for its own.
        first, second = Site("first.example"), Site("second.example")
        for _ in range(5):
            one.waits(first.register(), 0.01)
            other.waits(second.register(), 0.01)
        press(flipper, OK)
        other.waits(second.register(), 0.01)
        first.keep(one.until_done(first.register()))
        other.waits(second.register(), 1)
        press(flipper, OK)
        second.keep(other.until_done(second.register()))
        ends(flipper, computer, "asked 2, done 2, expired 0, computers 1")


def gives_up(flipper: Flipper) -> None:
    """A program that stops asking gave up, and a yes after that is for nothing."""
    with flipper.become(b"G") as computer:
        program, site = Program(plugged(computer)), Site("example.com")
        program.waits(site.register(), 1)
        rest(flipper, GAVE_UP)
        press(flipper, OK)
        program.waits(site.register(), 1)
        ends(flipper, computer, "asked 2, done 0, expired 1, computers 1")


def reads_nothing(flipper: Flipper) -> None:
    """A program that is gone before its long answer is there does not stop the next one."""
    with flipper.become(b"G") as computer:
        gone = Program(wire := plugged(computer))
        # The read that waits takes one packet, the chip keeps the next, and nobody asks for the others.
        gone.start(PING, bytes(LONGEST))
        rest(flipper, 1)
        next_one = Program(wire)
        assert next_one.ask(PING, b"here") == (PING, b"here")
        stale = len(wire.found.get(gone.channel, []))
        assert stale == 2, f"{stale} packets of an answer that nobody wanted"
        data = os.urandom(LONGEST)
        assert next_one.ask(PING, data) == (PING, data)
        ends(flipper, computer, "asked 0, done 0, expired 0, computers 1")


def pulled_cable(flipper: Flipper) -> None:
    """While a program waits for the person, in the middle of a message, and in the middle of an answer. The key is still
    one when the cable is in again, and knows nothing of what was before."""
    site = Site("example.com")

    def waits(program: Program) -> None:
        program.waits(site.register(), 1)

    def asks(program: Program) -> None:
        program.start(PING, bytes(LONGEST), 40)

    def listens(program: Program) -> None:
        program.start(PING, bytes(LONGEST))
        for _ in range(10):
            program.wire.packet(program.channel)

    computer = flipper.become(b"G")
    program = Program(plugged(computer))
    channels = {program.channel}
    for before in (waits, asks, listens):
        before(program)
        flipper.cable("unplug")
        computer.line.close()
        rest(flipper, 1)
        # The question is gone with the cable, so this is a yes to nothing.
        press(flipper, OK)
        rest(flipper, 2)
        flipper.cable("plug")
        computer = flipper.computer()
        program = Program(plugged(computer))
        channels.add(program.channel)
        assert program.ask(PING, b"here") == (PING, b"here")
        assert program.try_once(site.register())[0] == NOBODY_AGREED
        rest(flipper, GAVE_UP)
    assert len(channels) == 4, channels
    # The first question may be over before `flipperemu` pulled the cable.
    ends(flipper, computer, *(f"asked 4, done 0, expired {count}, computers 4" for count in (3, 4)))


def lock(flipper: Flipper) -> None:
    """Nothing is on the cable while the device is locked."""
    with flipper.become(b"G") as computer:
        program, site = Program(plugged(computer)), Site("example.com")
        program.waits(site.register(), 1)
        press(flipper, LEFT)
        wait_until_gone(computer)
        gone = time.monotonic()
    flipper.is_command_line()
    assert time.monotonic() - gone > 2.5, "it was there while it was locked"
    assert (found := flipper.tells(b"t")) == "asked 1, done 0, expired 0, computers 1", found


def again(flipper: Flipper) -> None:
    """A key that comes and goes leaves nothing: neither a question nor a byte of memory."""
    took = set[str]()
    for _ in range(4):
        with flipper.become(b"G") as computer:
            program = Program(plugged(computer))
            assert program.try_once(Site("example.com").register())[0] == NOBODY_AGREED
            ends(flipper, computer, "asked 1, done 0, expired 0, computers 1")
        took.add(flipper.tells(b"m"))
    assert len(took) == 1, took
    keyboard(flipper, b"k", "keyboard")


STEPS: dict[str, Callable[[Flipper], None]] = {
    "a site gets a key and logs in": log_in,
    "a cable in use": in_use,
    "two programs at once": two_programs,
    "a program that gives up": gives_up,
    "a program that does not listen": reads_nothing,
    "a cable that is pulled": pulled_cable,
    "a lock": lock,
    "again and again": again,
}


if __name__ == "__main__":
    sys.exit(trials(STEPS, __doc__))
