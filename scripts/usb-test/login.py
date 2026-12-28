#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Logs in with the area of firmware/examples/login_area_test.rs in the emulator, as programs on a computer do, and is the
person who reads its screens, presses its keys and changes its card.

    cargo firmware --example login_area_test
    login.py target/thumbv7em-none-eabihf/release/examples/login_area_test [STEP...]

It ends with 0 when all of it went well, and 1 when something did not. Its screens have to be the pictures of docs/screens.
Its card has the files that Momentum made with the keys that are in the chip here, from the recordings of tools/oracle. It
checks the signatures with openssl, and needs mtools and mkfs.vfat. The emulator is as for run.py.
"""

import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from hashlib import sha256
from pathlib import Path

from computer import Computer
from run import Flipper, differing, open_port, stays, trials, wait_until_gone

from boot import fe_screen, read_screen  # run.py says where it is.

ROOT = Path(__file__).resolve().parents[2]
TALKS = ROOT / "crates/golden/recorded/u2f/talks.golden"
SCREENS = ROOT / "docs/screens"

EVERYONE = 0xFFFF_FFFF
PING, MESSAGE, INIT, WINK, ERROR = 0x81, 0x83, 0x86, 0x88, 0xBF
LONGEST = 57 + 128 * 59
BUSY = b"\6"
DONE, NOBODY_AGREED, REFUSED = 0x9000, 0x6985, 0x6986
REGISTER, SIGN_IN = 1, 2
OK, BACK, LEFT, RIGHT, UP, DOWN = "ret", "backspace", "left", "right", "up", "down"
ASKS_EVERY = 0.2
"""In seconds, as Chromium."""
READS = 1.2
CLOCK = 0x4000_7C1C
"""The counter of LPTIM1, which has 16 bits and goes on 32768 times a second."""
QUIET = 5
"""For so many seconds a site that was refused is not shown again, unless it was quiet."""
FACTORY, OWN = 2, 11
KEYS = {FACTORY: b"\x22" * 32, OWN: b"\x11" * 32}
"""What the oracle had in these slots of the chip."""
KEY, COUNTER, CERTIFICATE, ITS_KEY = "key.u2f", "cnt.u2f", "assets/cert.der", "assets/cert_key.u2f"
TITLE = range(0, 11)
NUMBER = range(11, 22)
"""The rows where the screen has the number of a site that nobody knows."""


def talk(name: str) -> dict[str, list[str]]:
    """What Momentum had, heard and said."""
    lines = TALKS.read_text().split(f"[{name}]\n")[1].split("\n\n")[0].splitlines()
    found = dict[str, list[str]]()
    for what, value in (line.split(": ", 1) for line in lines):
        found.setdefault(what, []).append(value)
    return found


def files_of(name: str) -> dict[str, bytes]:
    has = {what: values[0] for what, values in talk(name).items()}
    names = {"certificate_key": ITS_KEY, "key": KEY, "counter": COUNTER}
    texts = {file: json.loads(has[what]).encode() for what, file in names.items()}
    return texts | {CERTIFICATE: bytes.fromhex(has["certificate"])}


MOMENTUM = files_of("signing in")


def tool(*call: str | Path, data: bytes = b"") -> bytes:
    return subprocess.run([str(part) for part in call], input=data, check=True, capture_output=True).stdout


class Device(Flipper):
    """With a card, which the person takes out to change its files on a computer."""

    def __init__(self, firmware: Path, keys: dict[int, bytes] = KEYS):
        self.folder = tempfile.TemporaryDirectory(prefix="card-")
        self.card = Path(self.folder.name) / "card.img"
        with self.card.open("wb") as image:
            image.truncate(256 * 1024 * 1024)
        tool("mkfs.vfat", "-F", "32", self.card)
        self.put(MOMENTUM)
        self.is_awake = False
        super().__init__(firmware, keys, self.card)

    def __exit__(self, *why: object) -> None:
        super().__exit__(*why)
        self.folder.cleanup()

    def put(self, files: dict[str, bytes]) -> None:
        """Nothing else is in the folder of the key then. The card is not in the slot."""
        if b"u2f" in tool("mdir", "-b", "-i", self.card, "::").lower():
            tool("mdeltree", "-i", self.card, "::u2f")
        tool("mmd", "-i", self.card, "::u2f", "::u2f/assets")
        for name, data in files.items():
            tool("mcopy", "-i", self.card, "-", f"::u2f/{name}", data=data)

    def names(self) -> set[str]:
        listed = tool("mdir", "-b", "-/", "-i", self.card, "::u2f").decode().split()
        return {name.removeprefix("::/u2f/") for name in listed if not name.endswith("/")}

    def file(self, name: str) -> bytes:
        return tool("mcopy", "-n", "-i", self.card, f"::u2f/{name}", "-")

    def say(self, line: str) -> str:
        answer = self.ask(line)
        # The emulator talks to one at a time, and `flipperemu` needs it for the cable.
        self.monitor.close()
        self.monitor = None
        return answer

    def has_card(self, is_in: bool) -> None:
        assert not (answer := self.say(f"qom-set /machine sd-card {'on' if is_in else 'off'}").strip()), answer

    def changes_card(self, files: dict[str, bytes]) -> None:
        self.has_card(False)
        rest(self, 1)
        self.put(files)
        self.has_card(True)
        rest(self, 3)

    def press(self, key: str, milliseconds: int = 200, *, has_read: bool = False) -> None:
        """After the moment that a person takes to read, before which the device takes no answer. It goes on while the key is
        still down, so that a program can ask meanwhile: `flipperemu press` takes longer than a question stays."""
        if not has_read:
            time.sleep(READS)
        self.say(f"sendkey {key} {milliseconds}")

    def screen(self) -> bytes:
        picture = Path(self.scratch.name) / "screen.ppm"
        self.say(f"screendump {picture}")
        return fe_screen.from_ppm(picture.read_bytes())

    def sees(
        self, name: str, seconds: float = 10, but: range = range(0), meanwhile: Callable[[], None] = lambda: time.sleep(0.05)
    ) -> None:
        """Waits until its screen is this picture, except for some rows."""
        wanted, _ = read_screen(SCREENS / f"{name}.landscape.en.png")
        counts = b"".join((b"\0" if row in but else b"\1") * 128 for row in range(64))
        end = time.monotonic() + seconds
        while fe_screen.differing(now := self.screen(), wanted, counts):
            assert time.monotonic() < end, f"this is not {name}:\n{fe_screen.to_text(now)}"
            meanwhile()

    def starts(self) -> None:
        """Until the first screen, which the name of the device is before."""
        if not self.is_awake:
            rest(self, 5)
            self.is_awake = True

    def opens(self) -> None:
        """From the first screen."""
        self.starts()
        self.press(UP)

    def ready(self) -> "Program":
        """The person opens the area, and a program finds the key."""
        self.opens()
        return self.finds()

    def finds(self) -> "Program":
        self.sees("login/first-ready", 20)
        return Program(plugged(self.computer()))

    def leaves(self, program: "Program | None" = None) -> None:
        """Back ends it, and the command line is there again."""
        self.press(BACK)
        if program:
            wait_until_gone(program.wire.computer)
            program.wire.computer.line.close()
        self.is_command_line()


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
        self.hears(NOBODY_AGREED, request, seconds)

    def hears(self, status: int, request: bytes, seconds: float) -> None:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            assert (heard := self.try_once(request)) == (status, b""), heard
            time.sleep(ASKS_EVERY)

    def is_seen(self, flipper: Device, request: bytes, picture: str, but: range = range(0)) -> None:
        """Until the question is there and takes an answer. It goes as soon as nobody asks."""
        flipper.sees(f"login/{picture}", but=but, meanwhile=lambda: self.waits(request, 0.01))
        self.waits(request, 0.01)

    def until(self, wanted: int, request: bytes) -> bytes:
        end = time.monotonic() + 10
        while time.monotonic() < end:
            status, answer = self.try_once(request)
            if status == wanted:
                return answer
            assert status == NOBODY_AGREED, hex(status)
            time.sleep(ASKS_EVERY)
        raise AssertionError("the key did not hear the person")

    def is_allowed(self, flipper: Device, request: bytes, picture: str, but: range = range(0)) -> bytes:
        """The person reads who asks for what, and agrees."""
        self.is_seen(flipper, request, picture, but)
        flipper.press(OK, has_read=True)
        return self.until(DONE, request)

    def is_refused(self, flipper: Device, request: bytes, picture: str) -> None:
        self.is_seen(flipper, request, picture)
        flipper.press(BACK, has_read=True)
        self.until(REFUSED, request)
        flipper.sees("login/first-ready")


def request(kind: int, data: bytes, how: int = 3) -> bytes:
    return struct.pack(">BBBBBH", 0, kind, how, 0, 0, len(data)) + data + bytes(2)


class Site:
    def __init__(self, name: str = "github.com", number: bytes = b""):
        """With a number it is one that nobody knows."""
        self.name = number or sha256(name.encode()).digest()
        self.challenge = os.urandom(32)
        self.public = self.handle = b""

    def register(self) -> bytes:
        return request(REGISTER, self.challenge + self.name)

    def sign_in(self, how: int = 3) -> bytes:
        return request(SIGN_IN, self.challenge + self.name + bytes([len(self.handle)]) + self.handle, how)

    def keep(self, answer: bytes) -> bytes:
        """Gives the certificate that came with it."""
        assert answer[0] == 5
        self.public, length, rest = answer[1:66], answer[66], answer[67:]
        self.handle, rest = rest[:length], rest[length:]
        head, size = (4, int.from_bytes(rest[2:4])) if rest[1] == 0x82 else (3, rest[2])
        certificate, signature = rest[: head + size], rest[head + size :]
        whose = tool("openssl", "x509", "-inform", "DER", "-pubkey", "-noout", data=certificate)
        check(whose, b"\0" + self.name + self.challenge + self.handle + self.public, signature)
        return certificate

    def count(self, answer: bytes, was_there: int = 1) -> int:
        assert answer[0] == was_there, answer.hex()
        curve = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200")
        check(curve + self.public, self.name + answer[:5] + self.challenge, answer[5:])
        return int.from_bytes(answer[1:5])


NOBODY_KNOWS = bytes.fromhex("4F2A91C0") + bytes(28)


def check(public: bytes, signed: bytes, signature: bytes) -> None:
    with tempfile.TemporaryDirectory() as folder:
        paths = {name: Path(folder) / name for name in ("key", "signature", "signed")}
        for name, data in {"key": public, "signature": signature, "signed": signed}.items():
            paths[name].write_bytes(data)
        kind = "PEM" if public.startswith(b"-") else "DER"
        call = ["openssl", "dgst", "-sha256", "-keyform", kind, "-verify", paths["key"], "-signature", paths["signature"]]
        tool(*call, paths["signed"])


def momentums_site() -> Site:
    """One that got its key from Momentum."""
    site = Site(number=b"\xaa" * 32)
    said = [bytes.fromhex(packet) for packet in talk("a first start and a new key")["out"]]
    first = next(at for at, packet in enumerate(said) if len(packet) == 64 and packet[7] == 5)
    answer = said[first][7:] + b"".join(packet[5:] for packet in said[first + 1 :])
    site.public, site.handle = answer[1:66], answer[67 : 67 + answer[66]]
    return site


def counts(flipper: Device, program: Program, site: Site) -> int:
    """The person lets a site of Momentum log in, which nobody knows."""
    return site.count(program.is_allowed(flipper, site.sign_in(), "ask-unknown", NUMBER))


def rest(flipper: Device, seconds: float) -> None:
    """By the clock of the device, which goes slower than ours when this computer is busy."""
    def now() -> int:
        return int(flipper.say(f"xp /1hx {CLOCK}").split()[-1], 16)

    before, left = now(), seconds * 32768
    while left > 0:
        time.sleep(0.1)
        after = now()
        left -= after - before & 0xFFFF
        before = after


def plugged(computer: Computer) -> Wire:
    computer.configure()
    return Wire(computer)


def is_gone(program: Program) -> None:
    wait_until_gone(program.wire.computer)
    program.wire.computer.line.close()


def log_in(flipper: Device) -> None:
    """From a card that never had a key."""
    flipper.changes_card({})
    flipper.opens()
    flipper.sees("login/make")
    assert not flipper.names(), "it made a key without a word"
    flipper.is_command_line()
    flipper.press(OK)
    flipper.sees("login/first-ready", 20)
    assert flipper.names() == {KEY, COUNTER}, flipper.names()
    computer = flipper.computer()
    assert not (other := differing(computer.describe(), "security-key")), other
    program, site = Program(Wire(computer)), Site()
    assert program.try_once(request(3, b"")) == (DONE, b"U2F_V2")
    program.waits(site.register(), 4)
    first = site.keep(program.is_allowed(flipper, site.register(), "add"))
    flipper.sees("login/added")
    flipper.press(OK)
    flipper.sees("login/first-ready")
    for count in (1, 2):
        assert site.count(program.is_allowed(flipper, site.sign_in(), "ask")) == count
        flipper.sees("login/done")
        flipper.sees("login/first-ready")

    # Without a person it signs too, says so to the site, and tells the person.
    status, alone = program.try_once(site.sign_in(8))
    assert (status, site.count(alone, 0)) == (DONE, 3)
    flipper.sees("login/alone")
    flipper.press(BACK)
    flipper.sees("login/first-ready")
    assert program.ask(WINK, b"") == (WINK, b"")
    flipper.sees("login/called")
    flipper.press(BACK)
    flipper.sees("login/first-ready")

    # Each site gets a certificate of its own, so that two of them do not know the same person by it.
    other = Site(number=NOBODY_KNOWS)
    assert other.keep(program.is_allowed(flipper, other.register(), "add-unknown")) != first
    flipper.sees("login/added")
    flipper.press(BACK)
    flipper.sees("login/first-ready")
    flipper.leaves(program)


def of_momentum(flipper: Device) -> None:
    """The key, the counter and the certificate that Momentum left on the card go on here."""
    program, site = flipper.ready(), momentums_site()
    assert counts(flipper, program, site) == 1
    flipper.sees("login/first-ready")
    other = Site()
    assert other.keep(program.is_allowed(flipper, other.register(), "add")) == MOMENTUM[CERTIFICATE]
    flipper.sees("login/added")
    flipper.press(OK)
    flipper.sees("login/first-ready")
    flipper.leaves(program)
    assert flipper.file(KEY) == MOMENTUM[KEY] and flipper.file(COUNTER) != MOMENTUM[COUNTER]
    # The next time it goes on from there.
    program = flipper.ready()
    assert counts(flipper, program, site) == 2
    flipper.sees("login/first-ready")
    flipper.leaves(program)


def in_use(flipper: Device) -> None:
    """A program on the command line is not cut off, and its name is told."""
    with flipper.computer() as computer:
        open_port(computer)
        for _ in range(2):
            flipper.opens()
            flipper.sees("login/taken")
            stays(computer)
            # It is about to press what is first, and that leaves the area.
            flipper.press(OK)
            rest(flipper, 1)
        flipper.opens()
        flipper.sees("login/taken")
        flipper.press(DOWN)
        rest(flipper, 1)
        flipper.press(OK)
        wait_until_gone(computer)
    flipper.leaves(flipper.finds())


def two_programs(flipper: Device) -> None:
    one = flipper.ready()
    other = Program(one.wire)
    assert one.channel != other.channel
    long = os.urandom(300)
    packets = one.packets(PING, long)
    for packet in packets[:3]:
        one.wire.computer.write(1, packet)
    assert other.ask(PING, b"now") == (ERROR, BUSY)
    for packet in packets[3:]:
        one.wire.computer.write(1, packet)
    assert one.answer() == (PING, long)
    assert other.ask(PING, b"now") == (PING, b"now")

    # The yes is for the one that asked first, and the other has to wait for its own.
    first, second = Site(), Site(number=NOBODY_KNOWS)
    for _ in range(5):
        one.waits(first.register(), 0.01)
        other.waits(second.register(), 0.01)
    one.is_seen(flipper, first.register(), "add")
    flipper.press(OK, has_read=True)
    other.waits(second.register(), 0.01)
    first.keep(one.until(DONE, first.register()))
    second.keep(other.is_allowed(flipper, second.register(), "add-unknown"))
    flipper.sees("login/added")
    flipper.press(OK)
    flipper.sees("login/first-ready")
    flipper.leaves(one)


def gives_up(flipper: Device) -> None:
    """A program that stops asking gave up, and a yes after that is for nothing."""
    program, site = flipper.ready(), Site()
    program.waits(site.register(), 1)
    flipper.sees("login/expired")
    flipper.press(OK)
    flipper.sees("login/first-ready")
    program.waits(site.register(), 1)
    # A yes that nobody comes for is over too.
    flipper.press(OK)
    flipper.sees("login/expired")
    program.is_refused(flipper, site.register(), "add")
    flipper.leaves(program)


def says_no(flipper: Device) -> None:
    """The first Back is for the question, and the site does not get to ask again at once."""
    program, site, other = flipper.ready(), Site(), Site(number=NOBODY_KNOWS)
    program.is_refused(flipper, site.register(), "add")
    program.hears(REFUSED, site.register(), 2)
    flipper.sees("login/first-ready", 0)
    # Another one may ask.
    program.is_refused(flipper, other.register(), "add-unknown")
    rest(flipper, QUIET + 1)
    program.is_refused(flipper, site.register(), "add")
    flipper.leaves(program)


def reads_nothing(flipper: Device) -> None:
    """A program that is gone before its long answer is there does not stop the next one."""
    gone = flipper.ready()
    # The read that waits takes one packet, the chip keeps the next, and nobody asks for the others.
    gone.start(PING, bytes(LONGEST))
    rest(flipper, 1)
    next_one = Program(gone.wire)
    assert next_one.ask(PING, b"here") == (PING, b"here")
    stale = len(gone.wire.found.get(gone.channel, []))
    assert stale == 2, f"{stale} packets of an answer that nobody wanted"
    data = os.urandom(LONGEST)
    assert next_one.ask(PING, data) == (PING, data)
    flipper.leaves(next_one)


def pulled_cable(flipper: Device) -> None:
    """While a program waits for the person, in the middle of a message, and in the middle of an answer. The key is still
    one when the cable is in again, and knows nothing of what was before."""
    site = Site()

    def waits(program: Program) -> None:
        program.waits(site.register(), 1)

    def asks(program: Program) -> None:
        program.start(PING, bytes(LONGEST), 40)

    def listens(program: Program) -> None:
        program.start(PING, bytes(LONGEST))
        for _ in range(10):
            program.wire.packet(program.channel)

    program = flipper.ready()
    channels = {program.channel}
    for before, then in ((waits, "lost"), (asks, "first"), (listens, "first")):
        before(program)
        flipper.cable("unplug")
        program.wire.computer.line.close()
        flipper.sees(f"login/{then}")
        # The question is gone with the cable, so this is a yes to nothing.
        flipper.press(OK)
        flipper.sees("login/first")
        flipper.cable("plug")
        program = flipper.finds()
        channels.add(program.channel)
        assert program.ask(PING, b"here") == (PING, b"here")
        assert program.try_once(site.register())[0] == NOBODY_AGREED
        flipper.sees("login/expired")
        flipper.press(OK)
        flipper.sees("login/first-ready")
    assert len(channels) == 4, channels

    # The person may open it before they plug it in.
    flipper.leaves(program)
    flipper.opens()
    flipper.cable("unplug")
    flipper.sees("login/first")
    flipper.cable("plug")
    flipper.leaves(flipper.finds())


def lock(flipper: Device) -> None:
    """Nothing is on the cable while the device is locked, and it is a key again after that."""
    program, site = flipper.ready(), Site()
    program.waits(site.register(), 1)
    flipper.press(LEFT)
    is_gone(program)
    end = time.monotonic() + 3
    while time.monotonic() < end:
        try:
            Computer(flipper.port, patience=0).line.close()
        except OSError:
            time.sleep(0.05)
            continue
        raise AssertionError("it was there while it was locked")
    flipper.press(BACK, 1500)
    flipper.sees("login/expired")
    flipper.press(OK)
    program = flipper.finds()
    assert program.try_once(site.register())[0] == NOBODY_AGREED
    flipper.sees("login/expired")
    flipper.press(BACK)
    flipper.sees("login/first-ready")
    flipper.leaves(program)


def somebody_else(flipper: Device) -> None:
    """They get the cable while a site asks, and the person gets it back."""
    program, site = flipper.ready(), Site()
    program.waits(site.register(), 1)
    flipper.press(RIGHT)
    flipper.sees("login/taken")
    is_gone(program)
    flipper.is_command_line()
    flipper.press(DOWN)
    rest(flipper, 1)
    flipper.press(OK)
    program = flipper.finds()
    site.keep(program.is_allowed(flipper, site.register(), "add"))
    flipper.sees("login/added")
    flipper.press(OK)
    flipper.sees("login/first-ready")
    flipper.leaves(program)


def no_memory(flipper: Device) -> None:
    """Neither for the packets nor, after them, for the cable. It works when there is some again."""
    flipper.starts()
    for letter in (b"f", b"t"):
        assert flipper.tells(letter) == "yes"
        flipper.opens()
        flipper.sees("login/broken-chip")
        rest(flipper, 9)
        flipper.press(OK)
        flipper.leaves(flipper.finds())


def card_comes_out(flipper: Device) -> None:
    program, site = flipper.ready(), momentums_site()
    assert counts(flipper, program, site) == 1
    flipper.sees("login/first-ready")
    # A yes, and no card to count it on.
    program.waits(site.sign_in(), 1)
    flipper.has_card(False)
    flipper.press(OK)
    status, answer = program.try_once(site.sign_in())
    assert status != DONE and not answer, hex(status)
    is_gone(program)
    flipper.sees("sdcard/gone", but=TITLE)
    flipper.is_command_line()
    flipper.has_card(True)
    program = flipper.finds()
    assert counts(flipper, program, site) in (2, 3)
    flipper.sees("login/first-ready")
    # While nobody asks, it is gone from the cable too.
    flipper.has_card(False)
    is_gone(program)
    flipper.sees("sdcard/gone", but=TITLE)
    flipper.has_card(True)
    flipper.leaves(flipper.finds())


def does_not_open(flipper: Device) -> None:
    """The person hears why, and no key is lost before they say so."""
    damaged = MOMENTUM[KEY].replace(b"IV: ", b"IW: ")
    # Only the counter tells whose card it is: any 32 bytes are a key. What another chip closed opens to anything.
    others = re.sub(rb"Data: .*", b"Data: " + os.urandom(48).hex(" ").upper().encode(), MOMENTUM[COUNTER])
    cases = {"broken.details": {KEY: damaged}, "broken.details-other-flipper": {COUNTER: others}}
    for why, files in cases.items():
        files = MOMENTUM | files
        flipper.changes_card(files)
        flipper.opens()
        flipper.sees("login/broken")
        flipper.is_command_line()
        flipper.press(DOWN)
        flipper.sees(f"login/{why}")
        flipper.press(BACK)
        flipper.sees("login/broken")
        assert {name: flipper.file(name) for name in flipper.names()} == files
        flipper.press(OK)
        program, site = flipper.finds(), Site()
        assert flipper.file("key.u2f.old") == files[KEY]
        site.keep(program.is_allowed(flipper, site.register(), "add"))
        flipper.sees("login/added")
        flipper.press(OK)
        flipper.sees("login/first-ready")
        flipper.leaves(program)


def their_certificate(flipper: Device) -> None:
    """One that does not open is told, and the key works without it."""
    flipper.changes_card(MOMENTUM | {ITS_KEY: b"nothing that anybody knows\n"})
    program, site = flipper.ready(), Site()
    assert site.keep(program.is_allowed(flipper, site.register(), "add")) != MOMENTUM[CERTIFICATE]
    flipper.sees("login/added")
    flipper.press(OK)
    flipper.sees("login/first-ready")
    for _ in range(20):
        flipper.press(DOWN, 60)
        time.sleep(0.2)
    flipper.sees("login/about-broken-certificate")
    flipper.press(BACK)
    flipper.sees("login/first-ready")
    flipper.leaves(program)


def again(flipper: Device) -> None:
    """A key that comes and goes leaves nothing: neither a question nor a byte of memory."""
    took, left = set[str](), set[str]()
    for _ in range(4):
        program = flipper.ready()
        assert program.try_once(Site().register())[0] == NOBODY_AGREED
        flipper.sees("login/expired")
        flipper.press(BACK)
        flipper.sees("login/first-ready")
        flipper.leaves(program)
        took.add(flipper.tells(b"m"))
        left.add(flipper.tells(b"l"))
    assert (len(took), len(left)) == (1, 1), (took, left)


def empty_slot(flipper: Device) -> None:
    """A chip that has no key of its own opens nothing and makes nothing, and leaves the card as it is."""
    flipper.opens()
    flipper.sees("login/broken")
    flipper.press(DOWN)
    flipper.sees("login/broken.details-other-flipper")
    flipper.press(BACK)
    flipper.sees("login/broken")
    flipper.press(OK)
    flipper.sees("login/broken-chip")
    assert {name: flipper.file(name) for name in flipper.names()} == MOMENTUM
    flipper.leaves()
    flipper.changes_card({})
    flipper.opens()
    flipper.sees("login/make")
    flipper.press(OK)
    flipper.sees("login/broken-chip")
    assert not flipper.names()
    flipper.leaves()


STEPS: dict[str, Callable[[Device], None]] = {
    "a site gets a key and logs in": log_in,
    "the files of Momentum": of_momentum,
    "a cable in use": in_use,
    "two programs at once": two_programs,
    "a program that gives up": gives_up,
    "a person who says no": says_no,
    "a program that does not listen": reads_nothing,
    "a cable that is pulled": pulled_cable,
    "a lock": lock,
    "somebody else who takes the cable": somebody_else,
    "no memory": no_memory,
    "a card that comes out": card_comes_out,
    "a key that does not open": does_not_open,
    "a certificate that does not open": their_certificate,
    "again and again": again,
}


def without_its_own(firmware: Path) -> Device:
    return Device(firmware, {FACTORY: KEYS[FACTORY]})


if __name__ == "__main__":
    held = trials(STEPS, __doc__, Device)
    if held < 2:
        held |= trials({"a chip without a key of its own": empty_slot}, __doc__, without_its_own)
    sys.exit(held)
