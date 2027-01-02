#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/keyboard_test.rs in the emulator, plays the computer at its cable and by Bluetooth, and says
what held.

    cargo firmware --example keyboard_test
    run.py target/thumbv7em-none-eabihf/release/examples/keyboard_test [TRIAL...]

It ends with 0 when all held, and 1 when something did not. The emulator is the one of scripts/emulator/setup.sh, or the
one that OXIFLIPPER_EMULATOR names. Its second core is a model of ST's, and not ST's: see docs/architecture/emulator.md.
"""

import json
import socket
import struct
import subprocess
import sys
import time
import traceback
from collections.abc import Callable
from contextlib import suppress
from pathlib import Path
from typing import NamedTuple

SCRIPTS = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(SCRIPTS / "emulator"), str(SCRIPTS / "usb-test")]
from computer import EMULATOR, Computer, Refused  # noqa: E402
from fingers import Fingers  # noqa: E402
from trial import Trial  # noqa: E402

sys.path.insert(0, str(EMULATOR / "scripts"))
import fe_ble  # noqa: E402

MARK = b"oxi keyboard t1\0"
KEYS = "up", "down", "left", "right", "ok", "back"
"""In the order in which the firmware has them."""
PATIENCE = 30
# How many reads a computer has waiting. The keyboard is there for it once it took three reports.
AHEAD = 4

NONE, WAITS, TYPES, DONE, REFUSED = range(5)
WAITS_AT_CABLE, WAITS_BY_AIR, AT_CABLE, BY_AIR, IN_USE, NO_RADIO = range(1, 7)

# The modifiers, a byte that is always 0, then the keys. The letter a is 4.
TEXT = [bytes([0, 0, 4 + at // 2 % 26 if at % 2 == 0 else 0, 0, 0, 0, 0, 0]) for at in range(2000)]
NOTHING = bytes(8)
SHIFT_A = bytes([2, 0, 4, 0, 0, 0, 0, 0])


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    script: int
    typed: int
    link: int
    code: int
    is_paired: int
    has_caps_lock: int
    down: int
    now: int

    def is_down(self, key: str) -> bool:
        return bool(self.down >> KEYS.index(key) & 1)


class Flipper(Trial):
    """In the time of this computer, because those who ask live in it."""

    def __init__(self, firmware: Path):
        with socket.create_server(("127.0.0.1", 0)) as free:
            self.port = free.getsockname()[1]
        self.fingers = Fingers(PATIENCE)
        given = "--usbip", str(self.port), "--radio-stack", "1.20.0"
        super().__init__(firmware, EMULATOR, *given, counts=False, parts=self.fingers.parts)

    def __exit__(self, *how: object) -> None:
        super().__exit__(*how)
        self.fingers.close()

    def report(self) -> Report:
        end = time.monotonic() + PATIENCE
        while (there := self.after(MARK)) is None:
            assert time.monotonic() < end, "it did not start"
            time.sleep(0.05)
        return Report(*struct.unpack_from("<8I", there))

    def wait(self, is_so: Callable[[Report], bool]) -> Report:
        end = time.monotonic() + PATIENCE
        while not is_so(now := self.report()):
            assert time.monotonic() < end, now
            time.sleep(0.05)
        return now

    def rest(self, milliseconds: int) -> Report:
        """By its own clock, which is behind the one here when this computer is busy."""
        end = self.report().now + milliseconds
        return self.wait(lambda now: now.now >= end)

    def press(self, key: str) -> None:
        """As a person does: it stays down until the device did something about it."""
        self.report()  # Before it runs, nobody looks at the keys.
        self.fingers.put(key, True)
        self.wait(lambda now: now.is_down(key))
        self.fingers.put(key, False)
        self.wait(lambda now: not now.is_down(key))

    def cable(self, how: str) -> None:
        # The emulator only listens to one at a time.
        if self.monitor:
            self.monitor.close()
            self.monitor = None
        subprocess.run(self.launcher("usb", how), check=True, stdout=subprocess.DEVNULL)

    def is_in_the_air(self) -> bool:
        core = json.loads(json.loads(self.ask("qom-get /machine/soc/ipcc ble")))
        return bool(core.get("advertising") or core.get("connection") or core.get("beacon"))


class Listener:
    def read(self, count: int) -> list[bytes]:
        """The next reports of the keys, without those of the mouse and of the media keys."""
        raise NotImplementedError

    def read_text(self, count: int) -> list[bytes]:
        """The same from the first key on that goes down."""
        while (first := self.read(1)) == [NOTHING]:
            pass
        return first + self.read(count - 1)


class AtCable(Listener):
    """A computer that sees a keyboard at its cable, and reads what it types. The emulator has one of its own there until
    this one comes, and that one hears first that no key is down."""

    def __init__(self, flipper: Flipper):
        end = time.monotonic() + PATIENCE
        while True:
            self.line = Computer(flipper.port, patience=PATIENCE)
            with suppress(OSError, Refused):
                if struct.unpack_from("<H", self.line.descriptor(1, length=18), 10)[0] != 0x5740:
                    break
            self.line.line.close()
            assert time.monotonic() < end, "there is no keyboard"
            time.sleep(0.1)
        self.line.configure()
        self.asked = [self.line.start_read(1) for _ in range(AHEAD)]

    def __enter__(self) -> "AtCable":
        return self

    def __exit__(self, *_: object) -> None:
        self.line.line.close()

    def read(self, count: int) -> list[bytes]:
        found: list[bytes] = []
        while len(found) < count:
            report = self.line.wait(self.asked.pop(0))
            self.asked.append(self.line.start_read(1))
            if report[0] == 1:
                found.append(report[1:])
        return found

    def read_to_the_end(self) -> list[bytes]:
        found = []
        with suppress(OSError, Refused):
            while True:
                found += self.read(1)
        return found


class ByAir(Listener):
    """A computer that finds a keyboard by Bluetooth, and hears what it types."""

    def __init__(self, flipper: Flipper):
        flipper.report()  # The link is there once the firmware runs.
        self.flipper = flipper
        self.central = fe_ble.Central(flipper.device / "ble.sock", timeout=PATIENCE)
        self.lamps = None

    def __enter__(self) -> "ByAir":
        return self

    def __exit__(self, *_: object) -> None:
        self.central.close()

    def find(self, name: str) -> None:
        end = time.monotonic() + PATIENCE
        while (seen := self.central.adv) is None or seen["name"] != name:
            assert time.monotonic() < end, f"{seen} is not {name}"
            self.central.pump(0.05)

    def confirm(self, code: str) -> bool:
        now = self.flipper.wait(lambda now: now.code != 0)
        assert f"{now.code - 1:06}" == code
        self.flipper.press("ok")
        return True

    def pair(self) -> None:
        self.central.connect()
        self.central.pair(confirm=self.confirm, io="yesno")
        self.listen()

    def come_back(self) -> None:
        self.central.connect()
        assert self.central.encrypt()["bonded"] == "1"
        self.listen()

    def listen(self) -> None:
        self.central.gatt()
        human = next(service for service in self.central.services if service.uuid == "1812")
        reports = [char for char in human.chars if char.uuid == "2a4d"]
        self.lamps = next(char for char in reports if char.props & 0x08)
        # The keys have the longest one: only they tell more than four bytes.
        for char in reports:
            if char.props & 0x10:
                self.central.subscribe(char)

    def read(self, count: int) -> list[bytes]:
        found: list[bytes] = []
        while len(found) < count:
            data = self.central.take()[2]
            if len(data) == 8:
                found.append(data)
        return found

    def read_for(self, seconds: float) -> list[bytes]:
        self.central.pump(seconds)
        found = [data for _, _, data in self.central.notes if len(data) == 8]
        self.central.notes.clear()
        return found


def only_text(heard: list[bytes], start: int = 0) -> int:
    """What came is the text from there on, and nothing is down after it. Gives where it stopped."""
    end = len(heard)
    while end > 0 and heard[end - 1] == NOTHING and heard[:end] != TEXT[start : start + end]:
        end -= 1
    assert heard[:end] == TEXT[start : start + end], f"{end} reports from {start} on are others"
    assert not heard or heard[-1] == NOTHING, heard[-1]
    return start + end


def script_by_cable(flipper: Flipper) -> None:
    assert flipper.report().script == NONE and not flipper.is_in_the_air()
    flipper.press("down")
    with AtCable(flipper) as computer:
        assert computer.read_text(len(TEXT)) == TEXT
        ended = flipper.wait(lambda now: now.script == DONE).now
        assert set(computer.read_to_the_end()) <= {NOTHING}
        assert flipper.report().now - ended > 800, "it left at once"
    assert not flipper.is_in_the_air()


def back_by_cable(flipper: Flipper) -> None:
    flipper.press("down")
    with AtCable(flipper) as computer:
        heard = computer.read_text(101)
        # It waits for the computer now, with a key down.
        flipper.press("back")
        stopped = flipper.report().typed
        heard += computer.read_to_the_end()
    assert only_text(heard) in range(stopped, stopped + 3), stopped


def cable_that_is_pulled(flipper: Flipper) -> None:
    flipper.press("down")
    with AtCable(flipper) as computer:
        assert computer.read_text(101) == TEXT[:101]
        flipper.cable("unplug")
    at = flipper.wait(lambda now: now.script == WAITS).typed
    assert at >= 101, at
    flipper.cable("plug")
    at += TEXT[at] == NOTHING
    with AtCable(flipper) as computer:
        assert computer.read_text(len(TEXT) - at) == TEXT[at:]
    flipper.wait(lambda now: now.script == DONE)


def script_by_air(flipper: Flipper) -> None:
    with ByAir(flipper) as computer:
        flipper.press("up")
        computer.find("Keyboard Oxi")
        computer.pair()
        heard = computer.read_text(100)
        # Once more, after it went away in the middle.
        computer.central.disconnect()
        heard += computer.read_for(0)
        at = flipper.wait(lambda now: now.script == WAITS).typed
        # The one that was on its way when it left may be there or not.
        assert heard == TEXT[: len(heard)] and len(heard) <= at + 1, (len(heard), at)
        computer.come_back()
        at += TEXT[at] == NOTHING
        assert computer.read_text(len(TEXT) - at) == TEXT[at:]
        flipper.wait(lambda now: now.script == DONE)
        assert computer.central.wait_disconnected()[0] == "flipper"
    assert not flipper.is_in_the_air()


def back_by_air(flipper: Flipper) -> None:
    with ByAir(flipper) as computer:
        flipper.press("up")
        computer.find("Keyboard Oxi")
        computer.pair()
        heard = computer.read_text(100)
        flipper.press("back")
        stopped = flipper.report().typed
        heard += computer.read_for(0.5)
        assert stopped < len(TEXT), "it was over before"
        assert only_text(heard) >= stopped, stopped
        computer.central.wait_disconnected()


def remote_at_cable(flipper: Flipper) -> None:
    """With a computer at the cable, a remote has that. A script comes before it, and a program does not."""
    with Computer(flipper.port, patience=PATIENCE) as computer:
        computer.configure()
        flipper.wait(lambda now: now.link == 0)
        flipper.press("left")
    with AtCable(flipper) as computer:
        flipper.wait(lambda now: now.link == AT_CABLE)
        flipper.press("ok")
        assert computer.read_text(1) == [SHIFT_A]
        computer.line.tell(0x21, 9, 0x0201, 0, b"\1\2")
        flipper.wait(lambda now: now.has_caps_lock == 1)
        flipper.press("right")
        flipper.wait(lambda now: now.script == REFUSED)
        flipper.rest(1000)
        assert flipper.report().link == AT_CABLE and not flipper.is_in_the_air()

        flipper.press("up")
        assert set(computer.read_to_the_end()) == {NOTHING}, "the key is still down"
    flipper.wait(lambda now: now.link == IN_USE)
    with ByAir(flipper) as other:
        other.find("Keyboard Oxi")
        with Computer(flipper.port, patience=PATIENCE) as computer:
            computer.configure()
            flipper.rest(1000)
            flipper.press("back")
        with AtCable(flipper) as computer:
            flipper.wait(lambda now: now.link == AT_CABLE)
            flipper.press("ok")
            assert computer.read_text(1) == [SHIFT_A]
            flipper.press("left")
            left = flipper.report().now
            assert computer.read(1) == [NOTHING]
            assert set(computer.read_to_the_end()) <= {NOTHING}
            assert 4000 < (stayed := flipper.report().now - left) < 6000, stayed
    assert (now := flipper.rest(100)).link == 0, now


def remote_by_air(flipper: Flipper) -> None:
    flipper.report()
    flipper.cable("unplug")
    flipper.rest(3000)
    with ByAir(flipper) as computer:
        flipper.press("left")
        flipper.wait(lambda now: now.link == WAITS_BY_AIR)
        computer.find("Control Oxi")
        computer.pair()
        flipper.wait(lambda now: now.link == BY_AIR)
        computer.read_for(0.5)
        flipper.press("ok")
        assert computer.read(1) == [SHIFT_A]
        computer.central.write(computer.lamps, bytes([2]))
        flipper.wait(lambda now: now.has_caps_lock == 1)

        # A key that was down is up for the computer that comes back.
        computer.central.disconnect()
        flipper.wait(lambda now: now.link == WAITS_BY_AIR and now.has_caps_lock == 0)
        computer.come_back()
        flipper.wait(lambda now: now.link == BY_AIR)
        computer.read_for(0.5)
        flipper.press("ok")
        assert computer.read(1) == [SHIFT_A]
        flipper.press("left")
        assert computer.read(1) == [NOTHING]
        # The next one within five seconds has the same link.
        flipper.press("left")
        assert (now := flipper.rest(6000)).link == BY_AIR, now
        flipper.press("left")
        assert computer.central.wait_disconnected()[0] == "flipper"
    assert not flipper.is_in_the_air()


TRIALS = {
    trial.__name__: trial
    for trial in (
        script_by_cable,
        back_by_cable,
        cable_that_is_pulled,
        script_by_air,
        back_by_air,
        remote_at_cable,
        remote_by_air,
    )
}


def main() -> int:
    if len(sys.argv) < 2 or not set(sys.argv[2:]) <= set(TRIALS):
        print(__doc__, "The trials: " + ", ".join(TRIALS), sep="\n", file=sys.stderr)
        return 2
    held = True
    for name in sys.argv[2:] or TRIALS:
        with Flipper(Path(sys.argv[1]).absolute()) as flipper:
            try:
                TRIALS[name](flipper)
                print(f"  ok  {name}", flush=True)
            except Exception:
                held = False
                print(f"  BAD {name} {flipper.report()} {flipper.fault()}\n{traceback.format_exc()}", flush=True)
    return 0 if held else 1


if __name__ == "__main__":
    sys.exit(main())
