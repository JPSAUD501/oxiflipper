#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/app_bluetooth_test.rs in the emulator, presses its keys, plays the phone and the computer, and
says what held.

    cargo firmware --example app_bluetooth_test
    run.py target/thumbv7em-none-eabihf/release/examples/app_bluetooth_test EMULATOR [TRIAL...]

EMULATOR is a folder that scripts/emulator/setup.sh made. Its second core is a model of ST's, and not ST's: see
docs/architecture/emulator.md for what that proves.

It ends with 0 when all held, 1 when something did not, and 4 when the emulator did not run.
"""

import argparse
import json
import random
import struct
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import PATIENCE as EMULATOR_PATIENCE
from trial import NoEmulator, Trial

MARK = b"oxi app bluetoot"
KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "ok": "ret", "back": "backspace"}
PATIENCE = 20

STARTING, RESTING, ALONE, CONNECTED, COMPARES_CODES, PAIRED, BROKEN = range(7)
WELL, NOT_POSSIBLE, IN_USE, MISSING, NOT_ALLOWED = range(5)
STOPPED, REFUSED = 1, 1
"""How something ended: the person did it, or it is this much more than why it was refused."""
FRAME = 64_000_000 // 60
"""The cycles of a frame of the display, at 64 MHz and 60 frames in a second."""

VALUE, WISH, ANSWER = (f"01234567-89ab-cdef-0123-456789ab000{number}" for number in (1, 2, 3))


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    state: int
    code: int
    app: int
    told: int
    came: int
    left: int
    broken: int
    ended: int
    beacon_ended: int
    packets: int
    received: int
    sum: int
    lamps: int
    longest: int
    size: int


REPORT = struct.Struct("<15I")


class Flipper(Trial):
    """The example, on a device that is made for it and goes with it. The phone lives by the clock on the wall."""

    def __init__(self, given: argparse.Namespace, counts: bool = False):
        super().__init__(given.firmware.absolute(), given.emulator.absolute(), "--radio-stack", "1.20.0", counts=counts)
        self.held = True

    def check(self, what: str, is_so: bool, seen: object = "") -> None:
        self.held &= bool(is_so)
        print(f"  {'ok ' if is_so else 'BAD'} {what}" + ("" if is_so else f": {seen}"), flush=True)

    def report(self) -> Report:
        end = time.monotonic() + EMULATOR_PATIENCE
        while (there := self.after(MARK)) is None:
            if time.monotonic() > end:
                raise NoEmulator(f"{self.emulator} did not start it.")
            time.sleep(0.05)
        return Report(*REPORT.unpack_from(there))

    def second_core(self) -> dict:
        """What the model says of itself."""
        return json.loads(json.loads(self.ask("qom-get /machine/soc/ipcc ble")))

    def press(self, key: str) -> None:
        self.ask(f"sendkey {KEYS[key]} 150")
        time.sleep(0.4)

    def wait(self, is_so: Callable[[Report], bool]) -> Report:
        """The report when it is so, or the last one."""
        end = time.monotonic() + PATIENCE
        while not is_so(report := self.report()) and time.monotonic() < end:
            time.sleep(0.05)
        return report

    def expect(self, what: str, is_so: Callable[[Report], bool]) -> Report:
        self.check(what, is_so(now := self.wait(is_so)), now)
        return now

    def phone(self) -> "fe_ble.Central":
        self.report()  # The link is there once the firmware runs.
        return fe_ble.Central(self.device / "ble.sock", timeout=PATIENCE)

    def is_quiet(self) -> tuple[bool, dict]:
        time.sleep(1)
        core = self.second_core()
        return not core.get("beacon") and not core.get("advertising"), core


def find(other: "fe_ble.Central", name: str) -> dict | None:
    """What it says of itself once it has this name, or the last that was heard."""
    end = time.monotonic() + PATIENCE
    while ((seen := other.adv) is None or seen["name"] != name) and time.monotonic() < end:
        other.pump(0.05)
    return seen


def pair(flipper: Flipper, other: "fe_ble.Central") -> dict:
    def confirm(value: str) -> bool:
        now = flipper.wait(lambda now: now.state == COMPARES_CODES)
        flipper.check("the firmware shows the code", f"{now.code:06}" == value, (now, value))
        flipper.press("ok")
        return True

    other.connect()
    return other.pair(confirm=confirm, io="yesno")


def is_known(other: "fe_ble.Central") -> bool:
    other.connect()
    try:
        return other.encrypt().get("bonded") == "1"
    except fe_ble.EncryptionFailed:
        other.wait_disconnected()
        return False


def some_bytes(length: int) -> bytes:
    return random.Random(length).randbytes(length)


def sensor(flipper: Flipper) -> None:
    """Services of its own."""
    check = flipper.check
    with flipper.phone() as phone:
        flipper.wait(lambda now: now.state == RESTING)
        flipper.press("down")
        check("nothing is in the air when an app opens", *flipper.is_quiet())
        flipper.press("ok")
        seen = find(phone, "Sensor Oxi")
        check("a key makes it a device with its own name", seen and seen["uuids"] == ["aa00"], seen)
        mine = seen and seen["addr"]
        check("and its own address", mine != "", seen)

        phone.connect()
        time.sleep(1)
        check("the app hears nothing of who did not pair", (now := flipper.report()).came == 0, now)
        phone.disconnect()
        words = pair(flipper, phone)
        check("a phone pairs with it", words.get("authenticated") == "1", words)
        flipper.expect("and only then the app hears of it", lambda now: now.came == 1)

        phone.mtu(517)
        found = {char.uuid for service in phone.gatt() for char in service.chars}
        check("its characteristics are there", {VALUE, WISH, ANSWER} <= found, found)
        value, wish, answer = map(phone.char, (VALUE, WISH, ANSWER))
        phone.subscribe(value)
        phone.subscribe(answer, indicate=True)
        phone.notes.clear()
        flipper.press("ok")
        check("a value that the app gives is told", (told := phone.take(value.value)[2]) == bytes([1]), told)
        check("and can be read", (told := phone.read(value)) == bytes([1]), told)
        for length in (1, 400, 200):
            phone.write(wish, some_bytes(length))
            back = phone.take(answer.value)[2]
            check(f"{length} bytes come to the app, and back", back == some_bytes(length), back)
        now = flipper.report()
        check("each time that it wrote was one piece of news", (now.packets, now.received) == (3, 601), now)
        flipper.press("back")
        time.sleep(1)
        check("Back does not end what serves", bool(phone.connected) and flipper.report().state == PAIRED)

        phone.disconnect()
        flipper.expect("the app hears that it left", lambda now: now.left == 1)
        flipper.press("ok")
        time.sleep(0.5)
        check("a phone that it knows needs no code", is_known(phone))
        phone.gatt()
        check("and finds the value of meanwhile", (told := phone.read(phone.char(VALUE))) == bytes([2]), told)

        flipper.press("down")
        check("it ends with the app", phone.wait_disconnected()[0] == "flipper")
        check("and nothing is left in the air", *flipper.is_quiet())


def modem(flipper: Flipper) -> None:
    """The serial port."""
    check = flipper.check
    with flipper.phone() as phone:
        flipper.wait(lambda now: now.state == RESTING)
        flipper.press("down")
        flipper.press("down")
        flipper.press("ok")
        seen = find(phone, "Modem Oxi")
        check("it is a serial port with the name of the app", seen and seen["uuids"] == ["3080"], seen)
        pair(flipper, phone)
        flipper.wait(lambda now: now.came == 1)
        phone.mtu(517)
        to, of = phone.char(fe_ble.SERIAL_RX), phone.char(fe_ble.SERIAL_TX)
        phone.subscribe(of, indicate=True)
        phone.notes.clear()
        for length in (1, 300, 243):
            phone.write(to, some_bytes(length), response=False)
            back = b""
            while len(back) < length:
                back += phone.take(of.value)[2]
            check(f"{length} bytes come to the app, and back", back == some_bytes(length), back)
        now = flipper.report()
        check("a packet comes as it was sent", (now.packets, now.received, now.broken) == (3, 544, 0), now)

        # More than there is room for, all before the device can answer the first.
        for _ in range(6):
            phone.write(to, bytes(400), response=False)
        flipper.expect("the app hears when it lost some", lambda now: now.broken > 0)
        phone.notes.clear()
        phone.write(to, b"on", response=False)
        while (back := phone.take(of.value)[2])[-2:] != b"on":
            pass
        check("and it goes on", bool(phone.connected), back)


def clicker(flipper: Flipper) -> None:
    """A keyboard, a phone of the person before and after it, and another app."""
    check = flipper.check
    with flipper.phone() as other:
        flipper.wait(lambda now: now.state == RESTING)
        flipper.press("up")
        find(other, "Oxi")
        other.connect()
        other.pair(pin=lambda: f"{flipper.wait(lambda now: now.state == COMPARES_CODES).code:06}")
        flipper.wait(lambda now: now.state == PAIRED)
        for _ in range(3):
            flipper.press("down")
        check("a phone of the person stays while an app is only open", bool(other.connected))
        flipper.press("ok")
        check("and leaves when the app begins", other.wait_disconnected()[0] == "flipper")
        seen = find(other, "Clicker Oxi")
        check("the app is a keyboard", seen and seen["uuids"] == ["1812"], seen)
        flipper.press("ok")
        now = flipper.report()
        check("nobody is there to type to, and it hears that", (now.came, now.told) == (0, MISSING), now)
        check("it does not know the phone of the person", not is_known(other))

        pair(flipper, other)
        flipper.wait(lambda now: now.came == 1)
        reports = [char for service in other.gatt() for char in service.chars if char.uuid == "2a4d"]
        for char in reports:
            if char.props & 0x10:
                other.subscribe(char)
        other.notes.clear()
        flipper.press("ok")
        typed = [other.take()[2], other.take()[2]]
        check("it types a letter and lets it go", typed == [bytes([0, 0, 4, 0, 0, 0, 0, 0]), bytes(8)], typed)
        other.write(next(char for char in reports if char.props & 0x08), bytes([2]))
        flipper.expect("it hears of the lamps", lambda now: now.lamps == 1)

        flipper.press("back")
        check("Back ends it", other.wait_disconnected()[0] == "flipper")
        flipper.expect("and the app hears that", lambda now: now.ended == STOPPED)
        check("the device is there for phones again", (seen := find(other, "Oxi")) and seen["name"] == "Oxi", seen)
        check("which are still known", is_known(other))

        # The one after it, the one with too much, and from the start again: the sensor.
        for _ in range(3):
            flipper.press("down")
        flipper.press("ok")
        find(other, "Sensor Oxi")
        check("another app does not know who paired with the keyboard", not is_known(other))
        pair(flipper, other)
        flipper.wait(lambda now: now.state == PAIRED)
        flipper.press("left")
        check("to forget ends what the app is", other.wait_disconnected()[0] == "flipper")
        flipper.press("ok")
        find(other, "Sensor Oxi")
        check("and then it knows nobody", not is_known(other))
        flipper.press("down")
        flipper.press("down")
        find(other, "Oxi")
        flipper.press("ok")
        find(other, "Clicker Oxi")
        check("the keyboard still knows its computer", is_known(other))


def giant(flipper: Flipper) -> None:
    """More services than the second core has room for."""
    check = flipper.check
    with flipper.phone() as other:
        flipper.wait(lambda now: now.state == RESTING)
        flipper.press("up")
        for _ in range(4):
            flipper.press("down")
        flipper.press("ok")
        flipper.expect("the app hears that this is not possible", lambda now: now.ended == REFUSED + NOT_POSSIBLE)
        seen = find(other, "Oxi")
        check("and the phones find the device", seen and seen["name"] == "Oxi", seen)


def beacon(flipper: Flipper) -> None:
    """Something for whoever listens."""
    check = flipper.check
    flipper.wait(lambda now: now.state == RESTING)
    flipper.press("down")
    flipper.press("right")
    time.sleep(1)
    core = flipper.second_core()
    check("a key sends it, and nobody can connect", core.get("beacon") and not core.get("advertising"), core)
    flipper.press("ok")
    flipper.wait(lambda now: now.state == ALONE)
    time.sleep(1)
    core = flipper.second_core()
    check("it goes on beside what the app is", core.get("beacon") and core.get("advertising"), core)
    flipper.press("back")
    flipper.expect("Back ends it, and the app hears that", lambda now: now.beacon_ended == STOPPED)
    time.sleep(1)
    core = flipper.second_core()
    check("and what serves goes on", not core.get("beacon") and core.get("advertising"), core)
    flipper.press("right")
    flipper.press("right")
    flipper.press("right")
    time.sleep(1)
    flipper.press("down")
    check("it ends with the app", *flipper.is_quiet())


def pace(flipper: Flipper) -> None:
    """How long an app keeps everybody else waiting. Here a cycle is an instruction."""
    flipper.wait(lambda now: now.state == RESTING)
    flipper.press("down")
    flipper.press("ok")
    with flipper.phone() as phone:
        find(phone, "Sensor Oxi")
        pair(flipper, phone)
        phone.mtu(517)
        wish, answer = map(phone.char, (WISH, ANSWER))
        phone.subscribe(answer, indicate=True)
        for _ in range(3):
            phone.write(wish, some_bytes(400))
            phone.take(answer.value)
    for _ in range(3):
        flipper.press("down")
        for key in ("ok", "ok", "right", "ok", "back", "left"):
            flipper.press(key)
            time.sleep(1)
    now = flipper.report()
    flipper.check(f"no call and no look at the news takes longer than a frame: {now.longest} cycles", 0 < now.longest < FRAME, now)
    print(f"  --  an app has {now.size} bytes of memory here")


TRIALS = {trial.__name__: trial for trial in (sensor, modem, clicker, giant, beacon, pace)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path, metavar="EMULATOR")
    parser.add_argument("trials", nargs="*", metavar="TRIAL", help=", ".join(TRIALS))
    given = parser.parse_args()
    if unknown := set(given.trials) - set(TRIALS):
        parser.error(f"there is no trial {', '.join(unknown)}")

    global fe_ble
    sys.path.insert(0, str(given.emulator.absolute() / "scripts"))
    import fe_ble

    is_right = True
    for name in given.trials or TRIALS:
        print(name, flush=True)
        try:
            with Flipper(given, counts=name == "pace") as flipper:
                try:
                    TRIALS[name](flipper)
                except (
                    fe_ble.LinkError, fe_ble.PairingFailed, fe_ble.EncryptionFailed, TimeoutError, EOFError, KeyError
                ) as failure:
                    flipper.check("it goes on to the end", False, (repr(failure), flipper.report()))
                is_right &= flipper.held
        except NoEmulator as failure:
            print(failure, file=sys.stderr)
            return 4
    return 0 if is_right else 1


if __name__ == "__main__":
    sys.exit(main())
