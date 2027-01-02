#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/home_test.rs in the emulator, and says whether what the person has at home comes with the card,
follows a file, and whether a crash, a hang, other hardware and missing keys are each said once.

    cargo firmware --example home_test
    run.py target/thumbv7em-none-eabihf/release/examples/home_test CARD

CARD is an image with an empty file system. The test writes to a copy of it, which also has the code that `cargo firmware`
puts beside the program. It needs mmd and mcopy. The example says what is to be done with the card, such as `do card off`,
and this does it. It crashes and hangs once each because that is what it is for.

It ends with 0 when all of it held, 1 when it did not, and with the other codes of scripts/emulator/boot.py, which it uses.
"""

import argparse
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from boot import Failure, Flipper

MARK = b"oxi home test 1\0"
PARTS = "::oxiflipper/parts"


def read(flipper: Flipper) -> list[str]:
    """The lines that are whole."""
    ram = flipper.ram()
    at = ram.find(MARK)
    if at < 0:
        return []
    (length,) = struct.unpack_from("<I", ram, at + len(MARK))
    said = ram[at + len(MARK) + 4 :][:length]
    return said.decode(errors="replace").split("\n")[:-1]


def follow(flipper: Flipper) -> list[str]:
    said: list[str] = []
    flipper.connect()
    # Nothing in it takes longer than the wait for one thing.
    moved = time.monotonic()
    while "end" not in said and time.monotonic() < moved + 120:
        time.sleep(0.2)
        now = read(flipper)
        for line in now[len(said) :]:
            moved = time.monotonic()
            print(line, flush=True)
            if line.startswith("do card "):
                if answer := flipper.command(f"qom-set /machine sd-card {line.split()[2]}").strip():
                    raise Failure(2, answer)
        said = now
    return said


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("card", type=Path)
    given = parser.parse_args()

    with tempfile.TemporaryDirectory(prefix="home-test-") as folder:
        card = Path(folder) / "card.img"
        shutil.copyfile(given.card, card)
        code = Path(f"{given.firmware}.pieces").glob("*.piece")
        for call in (["mmd", "-i", card, "::oxiflipper", PARTS], ["mcopy", "-i", card, *code, PARTS]):
            subprocess.run(call, check=True)
        flipper = Flipper(given.firmware, card, [], 10)
        try:
            said = follow(flipper)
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
