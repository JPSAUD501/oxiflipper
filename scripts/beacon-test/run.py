#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/beacon_test.rs in the emulator, presses its keys, plays the phone, and says what held.

    cargo firmware --example beacon_test
    run.py target/thumbv7em-none-eabihf/release/examples/beacon_test EMULATOR

EMULATOR is a folder that scripts/emulator/setup.sh made. Its second core is a model of ST's, and not ST's. It says whether
a beacon goes out, and not what is in it or whose it is: that comes from the firmware here.

It ends with 0 when all held, 1 when something did not, and 4 when the emulator did not run.
"""

import argparse
import json
import struct
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import PATIENCE as EMULATOR_PATIENCE
from trial import NoEmulator, Trial

MARK = b"oxi beacon  test"
KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "ok": "ret", "back": "backspace"}
PATIENCE = 20

STARTING, RESTING, ALONE, CONNECTED, SHOWS_CODE, PAIRED, BROKEN = range(7)
NOTHING, NO_STACK, CANNOT_DO_IT, IN_USE = range(4)


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    state: int
    code: int
    starts: int
    is_left_on: int
    silent: int
    key: int


REPORT = struct.Struct("<6I")


class Flipper(Trial):
    """The example, on a device that is made for it and goes with it. The phone lives by the clock on the wall."""

    def __init__(self, firmware: Path, emulator: Path, stack: str = "1.20.0", flash: bytes | None = None):
        super().__init__(firmware, emulator, "--radio-stack", stack, counts=False, flash=flash)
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

    def wait(self, is_so: Callable[[Report, dict], bool]) -> tuple[Report, dict]:
        """The report and the second core when they are so, or the last ones."""
        end = time.monotonic() + PATIENCE
        while not is_so(*(seen := (self.report(), self.second_core()))) and time.monotonic() < end:
            time.sleep(0.05)
        return seen

    def expect(self, what: str, is_so: Callable[[Report, dict], bool]) -> None:
        self.check(what, is_so(*(seen := self.wait(is_so))), seen)

    def stays(self, what: str, is_so: Callable[[Report, dict], bool], seconds: float = 2) -> None:
        """It is so, and still is after a while."""
        self.wait(is_so)
        time.sleep(seconds)
        self.check(what, is_so(*(seen := (self.report(), self.second_core()))), seen)

    def restart(self) -> None:
        starts = self.report().starts
        self.press("back")
        self.expect("it starts again", lambda now, _: now.starts == starts + 1 and now.state in (RESTING, ALONE))


def goes_out(core: dict) -> bool:
    return bool(core.get("beacon"))


def is_found(core: dict) -> bool:
    return bool(core.get("advertising"))


def person(flipper: Flipper) -> None:
    flipper.stays("nothing is in the air before a key",
                  lambda now, core: now.state == RESTING and not goes_out(core) and not is_found(core), 3)

    flipper.press("right")
    flipper.expect("a program turns it on", lambda now, core: goes_out(core) and not now.is_left_on)
    flipper.restart()
    flipper.stays("what a program turned on does not come back",
                  lambda now, core: not goes_out(core) and not now.is_left_on)

    flipper.press("ok")
    flipper.expect("the person turns it on, and nobody can connect to it",
                   lambda now, core: goes_out(core) and now.is_left_on and not is_found(core))
    goes_through_its_keys(flipper)
    flipper.press("left")
    flipper.expect("it gives way to the beacon of an app", lambda now, core: now.silent == IN_USE and goes_out(core))
    flipper.press("left")
    flipper.expect("and goes on when the app closes", lambda now, core: now.silent == NOTHING and goes_out(core))

    flipper.press("up")
    flipper.expect("phones find the device beside it", lambda _, core: goes_out(core) and is_found(core))
    with fe_ble.Central(flipper.device / "ble.sock", timeout=PATIENCE) as phone:
        phone.connect()
        phone.pair(pin=lambda: f"{flipper.wait(lambda now, _: now.state == SHOWS_CODE)[0].code:06}")
        flipper.stays("it goes on beside a phone",
                      lambda now, core: now.state == PAIRED and goes_out(core) and core.get("connection"))
        flipper.press("down")
        phone.wait_disconnected()
        flipper.expect("and after a remote took the radio", lambda now, core: now.state == ALONE and goes_out(core))
        flipper.check("which others find", phone.advertising()["name"] == "Control Oxi", phone.adv)
    flipper.press("down")
    flipper.press("up")
    flipper.stays("and alone, when nobody has the radio any more", lambda _, core: goes_out(core) and not is_found(core))

    flipper.restart()
    flipper.expect("what the person left on comes back without a key",
                   lambda now, core: goes_out(core) and now.is_left_on and not is_found(core))
    flipper.press("left")
    flipper.expect("an app comes first after a restart too", lambda now, _: now.silent == IN_USE)
    flipper.restart()
    flipper.expect("and what it had does not come back, but that of the person",
                   lambda now, core: now.silent == NOTHING and goes_out(core) and now.is_left_on)

    flipper.press("ok")
    flipper.expect("the person turns it off", lambda now, core: not goes_out(core) and not now.is_left_on)
    flipper.restart()
    flipper.stays("and it stays off", lambda now, core: not goes_out(core) and not now.is_left_on)
    flipper.press("ok")
    flipper.stays("the person leaves it on", lambda now, core: goes_out(core) and now.is_left_on)


def goes_through_its_keys(flipper: Flipper) -> None:
    """All of them, one after the other, while it goes out."""
    seen = {flipper.wait(lambda now, core: goes_out(core) and now.key == key)[0].key for key in (1, 2, 3)}
    flipper.check("it goes from one key to the next", seen == {1, 2, 3}, seen)


def without_bluetooth(flipper: Flipper) -> None:
    flipper.press("ok")
    flipper.expect("with no Bluetooth it says so", lambda now, core: now.silent == NO_STACK and not goes_out(core))


def after_the_battery(flipper: Flipper) -> None:
    flipper.expect("it comes back after the battery was out", lambda now, core: goes_out(core) and now.is_left_on)
    goes_through_its_keys(flipper)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path, metavar="EMULATOR")
    given = parser.parse_args()

    global fe_ble
    sys.path.insert(0, str(given.emulator.absolute() / "scripts"))
    import fe_ble

    held, flash = True, None
    for trial, stack in ((person, "1.20.0"), (after_the_battery, "1.20.0"), (without_bluetooth, "none")):
        print(trial.__name__, flush=True)
        left = flash if trial is after_the_battery else None
        try:
            with Flipper(given.firmware.absolute(), given.emulator.absolute(), stack, left) as flipper:
                try:
                    trial(flipper)
                except (fe_ble.LinkError, fe_ble.PairingFailed, TimeoutError, EOFError) as failure:
                    flipper.check("it goes on to the end", False, repr(failure))
                held &= flipper.held
                flash = flipper.off()
        except NoEmulator as failure:
            print(failure, file=sys.stderr)
            return 4
    return 0 if held else 1


if __name__ == "__main__":
    sys.exit(main())
