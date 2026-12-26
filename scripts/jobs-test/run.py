#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/jobs_test.rs in the emulator: the whole firmware, with a made-up area whose jobs have the radios
on. It plays the person, and looks at both chips from outside.

    cargo firmware --example jobs_test
    run.py target/thumbv7em-none-eabihf/release/examples/jobs_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. A job has to start with OK, say more than the screen has
room for, hold the charger still and end with Back, and both chips have to be at rest after it, and after a panic with one of
them on. What the person chose has to be there after a restart. It ends with 0 when all was right, 1 when it was not, and 4
when the emulator did not run.
"""

import argparse
import struct
import sys
import time
from collections.abc import Callable
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import PATIENCE, NoEmulator, Trial  # noqa: E402

MARK = b"oxi trial of job"
WORDS = struct.Struct("<5I")
NOT_YET = 0xFFFF_FFFF
"""How loud the device is before it looked."""
LISTEN, READ_CARDS, FAIL, BREAK_LISTENING, BREAK_READING = range(5)
"""The rows of the made-up area."""
FACTS = 4
"""For how many the screen has room."""


class Stuck(Exception):
    pass


class Device(Trial):
    is_right = True
    row = 0

    def __init__(self, firmware: Path, emulator: Path):
        # It counts instructions, because the drivers wait for the chips by them, and it sleeps as long as it says. In no
        # time at all, the display would be dark before the next key.
        super().__init__(firmware, emulator, counts=False, parts=("-icount", "shift=4,sleep=on"))

    def tell(self, what: str, is_right: bool, more: str = "") -> None:
        self.is_right &= is_right
        print(f"  {'ok ' if is_right else 'BAD'} {what}{f': {more}' if more else ''}", flush=True)

    def report(self) -> dict[str, int] | None:
        memory = self.after(MARK)
        if memory is None:
            return None
        return dict(zip(("began", "ended", "said", "volume", "charges"), WORDS.unpack_from(memory)))

    def until(self, what: str, is_so: Callable[[dict[str, int]], bool]) -> dict[str, int]:
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end:
            report = self.report()
            if report and is_so(report):
                return report
            time.sleep(0.05)
        raise Stuck(f"{what} did not come. {self.fault()} {self.report()}")

    def press_all(self, *keys: str, long: bool = False) -> None:
        for key in keys:
            self.ask(f"sendkey {key} {800 if long else 60}")
            # Longer than it is down, or the emulator takes two for one.
            time.sleep(1.2 if long else 0.25)

    def is_up(self) -> None:
        """After a start, when the picture of it is over."""
        self.until("the start", lambda report: report["volume"] != NOT_YET)
        time.sleep(4)
        self.row = 0

    def choose(self, row: int) -> None:
        self.press_all(*["down"] * (row - self.row))
        self.press_all(*["up"] * (self.row - row))
        self.row = row

    def chips(self) -> dict[str, str]:
        return {chip: self.ask(f"qom-get /machine/{chip} radio").strip().strip('"') for chip in ("subghz", "nfc")}

    def are_at_rest(self, what: str) -> None:
        chips = self.chips()
        is_at_rest = "state=sleep" in chips["subghz"] and chips["nfc"] == "idle"
        self.tell(what, is_at_rest, f"{chips['subghz']}, {chips['nfc']}")

    def go_round(self, row: int, chip: str) -> None:
        before = self.until("the report", lambda _: True)
        self.choose(row)
        self.press_all("ret")
        on = self.until("what it says", lambda report: report["said"] > before["said"] + 3 * FACTS)
        self.tell("it began once, and the screen hears it", on["began"] == before["began"] + 1)
        self.tell("its chip works", self.is_on(chip), str(self.chips()[chip]))
        self.until("the charger that is still", lambda report: not report["charges"])
        self.tell("the charger is still meanwhile", True)
        self.press_all("backspace")
        self.until("the end", lambda report: report["ended"] == report["began"])
        self.tell("Back ends it", True)
        self.are_at_rest("both chips rest after it")
        self.until("the charger", lambda report: bool(report["charges"]))
        self.tell("and the battery charges again", True)

    def was_right(self) -> None:
        """Whether the data sheets allow all that was done, as far as the emulator knows."""
        misuse = {chip: self.look_at(chip, "misuse") for chip in ("subghz", "nfc")}
        self.tell("nothing that the data sheets forbid", not any(misuse.values()), str(misuse))

    def is_on(self, chip: str) -> bool:
        state = self.chips()[chip]
        return "sleep" not in state and "idle" not in state.split(",")[0]

    def crash(self, row: int, chip: str) -> None:
        self.choose(row)
        self.press_all("ret")
        self.until("a job that is on its way", lambda report: report["said"] > 1)
        self.tell("its chip works", self.is_on(chip), str(self.chips()[chip]))
        # What the report counts starts again with the firmware.
        self.until("the restart after the panic", lambda report: report["began"] == 0 and report["volume"] != NOT_YET)
        self.are_at_rest("both chips rest after the panic")
        self.is_up()

    def try_all(self) -> None:
        self.is_up()
        self.are_at_rest("nothing is on before a person asks")
        self.ask("qom-set /machine/charger usb on")
        self.until("the charger", lambda report: bool(report["charges"]))
        for row, chip in ((LISTEN, "subghz"), (READ_CARDS, "nfc")):
            print(f"a job with {chip}", flush=True)
            self.go_round(row, chip)
        print("one that fails at once", flush=True)
        self.choose(FAIL)
        self.press_all("ret")
        self.until("its end", lambda report: report["ended"] == report["began"] == 3)
        # The screen changed by itself, and does not take a key for a moment.
        time.sleep(1)
        self.tell("it is not begun again", self.until("the report", lambda _: True)["began"] == 3)
        self.go_round(LISTEN, "subghz")
        for row, chip in ((BREAK_LISTENING, "subghz"), (BREAK_READING, "nfc")):
            print(f"a panic with {chip} on", flush=True)
            self.crash(row, chip)
        self.was_right()

        print("what the person chose", flush=True)
        before = self.until("the volume", lambda report: report["volume"] > 0)["volume"]
        # The quick panel, and its third row.
        self.press_all("backspace", long=True)
        self.press_all("down", "down", "left", "left")
        after = self.until("less volume", lambda report: report["volume"] < before)["volume"]
        self.tell("it counts at once", True, f"{before} to {after}")
        # It is kept a while after the last key.
        time.sleep(4)
        self.ask("system_reset")
        time.sleep(0.5)
        again = self.until("the start", lambda report: report["volume"] != NOT_YET)["volume"]
        self.tell("it is there after a restart", again == after, str(again))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    try:
        with Device(given.firmware.resolve(), given.emulator.resolve()) as device:
            device.try_all()
            return 0 if device.is_right else 1
    except Stuck as stuck:
        print(stuck, file=sys.stderr)
        return 1
    except NoEmulator as trouble:
        print(trouble, file=sys.stderr)
        return 4


if __name__ == "__main__":
    sys.exit(main())
