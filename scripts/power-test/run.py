#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/power_test.rs in the emulator, and says whether the battery, the cable, the alarms and the log
reach whoever asks.

    cargo firmware --example power_test
    run.py target/thumbv7em-none-eabihf/release/examples/power_test

The example says what it waits for, such as `do charger usb true`, and this does it. It takes about a minute.

It ends with 0 when all of it held, 1 when it did not, and 4 when the emulator did not run.
"""

import argparse
import struct
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "emulator"))
from boot import NO_EMULATOR, Failure, Flipper

MARK = b"oxi power test 1"


def read(flipper: Flipper) -> list[str]:
    """The lines that are whole."""
    ram = flipper.ram()
    at = ram.find(MARK)
    if at < 0:
        return []
    (length,) = struct.unpack_from("<I", ram, at + len(MARK))
    said = ram[at + len(MARK) + 4 :][:length]
    return said.decode(errors="replace").split("\n")[:-1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    given = parser.parse_args()

    flipper = Flipper(given.firmware, None, [], 10)
    said: list[str] = []
    try:
        flipper.connect()
        # Nothing in it takes longer than the wait for one thing.
        moved = time.monotonic()
        while "end" not in said and time.monotonic() < moved + 90:
            time.sleep(0.2)
            now = read(flipper)
            for line in now[len(said) :]:
                moved = time.monotonic()
                print(line, flush=True)
                if line.startswith("do "):
                    flipper.set(*line.split()[1:])
            said = now
        flipper.check()
    except Failure as failure:
        print(failure, file=sys.stderr)
        return failure.code
    finally:
        flipper.close()
    if "end" not in said:
        print("It never got to its end.", file=sys.stderr)
        return 1
    return int(any(line.startswith("BAD") for line in said))


if __name__ == "__main__":
    sys.exit(main())
