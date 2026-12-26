#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/outside_test.rs in the emulator with a CC1101 on the header. It plugs the module in, puts a
signal on the air, pulls the module out while it listens and while it sends, and looks at the chips and the pins from
outside whenever the program waits.

    cargo firmware --example outside_test
    run.py target/thumbv7em-none-eabihf/release/examples/outside_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It ends with 0 when all was right, 1 when it was not, and 4
when the emulator did not run. It does all of it twice: with the select on pin 4 and an amplifier on 7, and with the select
on pin 7.
"""

import argparse
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import CHECK, MARK, PATIENCE, STATE, NoEmulator, Trial, tell  # noqa: E402

REMOTE = 433_940_000
HEARD = "500,-1000,1500,-500,300,-700,2000"
# What the example sends, in microseconds.
SENT = [100, -200, 300, -400, 500, -600, 700, -800, 900]
# The pins that a module is on, by their numbers.
PINS = ["2", "3", "4", "5", "6", "7"]
INSIDE = "subghz"


class Module(Trial):
    def __init__(self, firmware: Path, emulator: Path, select: int):
        super().__init__(firmware, emulator, "--spi", f"cc1101@{select}")
        self.is_right = True
        self.select = select
        self.module = f"peripheral/spi-{select}"

    def tell(self, what: str, got: object, wanted: object) -> None:
        self.is_right &= tell(what, got, wanted)

    def plug(self, fault: str) -> None:
        self.give(self.module, "fault", fault)

    def times(self, part: str, state: str) -> int:
        """How often a chip was in it."""
        return sum(line.endswith(f" {state}") for line in self.look_at(part, "states").splitlines())

    def rest(self, sends: int) -> None:
        """Nobody has the header, so nothing drives it, and both chips are as quiet as they should be."""
        pins = [pin.split(":") for pin in self.look_at("", "header").split()]
        driven = [pin[0] for pin in pins if pin[0] in PINS and not (pin[2][:2] in ("in", "an") and pin[3] == "none")]
        self.tell("  pins that are driven or pulled", driven, [])
        self.tell("  how often the module sent", self.times(self.module, "TX"), sends)
        self.tell("  how often the chip inside sent", self.times(INSIDE, "TX"), 0)
        self.tell("  what the data sheet forbids", self.look_at(self.module, "misuse"), "")

    def answer(self, what: str) -> None:
        """Does what the example waits for."""
        match what:
            case "it waits with nothing on the pins":
                self.plug("absent")
                self.press("right" if self.select == 4 else "left")
            case "it waits with something else there":
                self.rest(0)
                # Whatever is asked, it says 0.
                self.give("", "header", "PA6=0")
                self.press("right")
            case "it waits with the module":
                self.rest(0)
                self.give("", "header", "PA6=z")
                self.plug("none")
                self.press("right")
            case "it waits for a signal":
                self.give(self.module, "rx", f"@{REMOTE},{HEARD}")
            case "it waits for the module to go":
                self.plug("absent")
            case "it waits with the module again":
                self.rest(0)
                self.plug("none")
                self.press("right")
            case "it waits for OK":
                self.rest(0)
                self.press()
            case "it waits for OK again":
                self.rest(1)
                frequency, *pulses = self.look_at(self.module, "tx").split(",")
                near = [other if abs(int(one) - other) <= 1 else int(one) for one, other in zip(pulses, SENT)]
                self.tell("  where it went out", frequency, f"@{REMOTE}")
                self.tell("  what went out", near + pulses[len(SENT) :], SENT)
                self.press()
            case "it waits for the last OK":
                self.rest(2)
                self.press()
            case "it waits with 5 V that break down":
                # Nothing is wrong with a module that was pulled out and is back, only with what it did meanwhile.
                self.rest(3)
                self.give("charger", "overload", "true")
                self.give("charger", "usb", "false")
                self.press("right")
            case "it waits with one that needs no 5 V":
                self.rest(3)
                self.plug("none")
                self.press("right")

    def try_all(self) -> None:
        shown, moved = 0, time.monotonic()
        while time.monotonic() < moved + PATIENCE:
            time.sleep(0.2)
            memory = self.after(MARK)
            if memory is None:
                continue
            is_over, count, _ = STATE.unpack_from(memory)
            for at in range(shown, count):
                what, got, wanted = CHECK.unpack_from(memory, STATE.size + at * CHECK.size)
                what = what.rstrip(bytes(1)).decode()
                self.tell(what, got, wanted)
                self.answer(what)
                shown, moved = count, time.monotonic()
            if is_over:
                self.rest(3)
                return
        self.tell("it gets to its end", self.fault() or "it hangs", "")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    is_right = True
    try:
        for select in (4, 7):
            print(f"The select on pin {select}")
            with Module(given.firmware.resolve(), given.emulator.resolve(), select) as trial:
                trial.try_all()
                is_right &= trial.is_right
    except NoEmulator as trouble:
        print(trouble, file=sys.stderr)
        return 4
    return 0 if is_right else 1


if __name__ == "__main__":
    sys.exit(main())
