#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/whole_test.rs in the emulator with a card, and says whether the device ends as it should.

    cargo firmware --example whole_test
    run.py target/thumbv7em-none-eabihf/release/examples/whole_test CARD

CARD is an image with a file system. The test formats it, and all that is on it is gone. The example says what held over its
four starts, and in the end that the cable is to be pulled. Then the device has to be off, which the emulator is too.

It ends with 0 when all of it held, 1 when it did not, and 4 when the emulator did not run.
"""

import argparse
import struct
import subprocess
import sys
import time
from contextlib import suppress
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from boot import Failure, Flipper

MARK = b"oxi whole test 1"
PATIENCE = 60
"""For how many seconds here nothing may be said."""


def read(flipper: Flipper) -> list[str]:
    """The lines that are whole."""
    ram = flipper.ram()
    at = ram.find(MARK)
    if at < 0:
        return []
    (length,) = struct.unpack_from("<I", ram, at + len(MARK))
    said = ram[at + len(MARK) + 4 :][:length]
    return said.decode(errors="replace").split("\n")[:-1]


def turns_off(flipper: Flipper) -> bool:
    try:
        flipper.process.wait(10)
        return True
    except subprocess.TimeoutExpired:
        return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("card", type=Path)
    given = parser.parse_args()

    flipper = Flipper(given.firmware, given.card, [], 10)
    said: list[str] = []
    try:
        flipper.connect()
        moved = time.monotonic()
        while time.monotonic() < moved + PATIENCE:
            time.sleep(0.2)
            now = read(flipper)
            for line in now[len(said) :]:
                moved = time.monotonic()
                print(line, flush=True)
            said = now
            if said and said[-1] == "now without the cable":
                # It is off before there is an answer to that.
                with suppress(Failure):
                    flipper.command("qom-set /machine/charger usb false")
                break
        else:
            flipper.check()
            print("It never got to its end.", file=sys.stderr)
            return 1
        is_off = turns_off(flipper)
        print("ok" if is_off else "BAD", "without the cable it is off")
    except Failure as failure:
        print(failure, file=sys.stderr)
        return failure.code
    finally:
        flipper.close()
    return int(not is_off or any(line.startswith("BAD") for line in said))


if __name__ == "__main__":
    sys.exit(main())
