#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/module_test.rs in the emulator, and says whether the loader did what it should.

    cargo modules --example module_test
    run.py [--pictures FOLDER] target/thumbv7em-none-eabihf/release/examples/module_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. With --pictures it writes what the modules showed there, as
PBM files. It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import argparse
import struct
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import PATIENCE, NoEmulator, Trial

MARK = b"oxi module test1"
CHECKS, CHECK = 48, struct.Struct("<56sII")
STATE = struct.Struct("<III")


def picture(strips: bytes) -> bytes:
    """Each byte of a strip has eight dots, one above the other."""
    dots = [[strips[y // 8 * 128 + x] >> y % 8 & 1 for x in range(128)] for y in range(64)]
    return b"P1 128 64\n" + b"\n".join(bytes(b"01"[dot] for dot in row) for row in dots) + b"\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("--pictures", type=Path)
    given = parser.parse_args()

    shown, moved, is_right = 0, time.monotonic(), True
    try:
        with Trial(given.firmware.absolute(), given.emulator.absolute()) as trial:
            while time.monotonic() < moved + PATIENCE:
                time.sleep(0.2)
                memory = trial.after(MARK)
                if memory is None:
                    continue
                is_over, count, pictures = STATE.unpack_from(memory)
                for at in range(shown, count):
                    what, got, wanted = CHECK.unpack_from(memory, STATE.size + at * CHECK.size)
                    is_right &= got == wanted
                    words = f"{what.rstrip(bytes(1)).decode()}: {got}"
                    print(f"  ok  {words}" if got == wanted else f"  BAD {words}, and not {wanted}", flush=True)
                if count > shown:
                    shown, moved = count, time.monotonic()
                if is_over:
                    break
            else:
                print("It did not get to its end.", trial.fault(), file=sys.stderr)
                return 1 if shown else 4
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4

    if given.pictures:
        given.pictures.mkdir(parents=True, exist_ok=True)
        start = STATE.size + CHECKS * CHECK.size
        for at in range(pictures):
            (given.pictures / f"{at}.pbm").write_bytes(picture(memory[start + at * 1024 :][:1024]))
    return 0 if is_right else 1


if __name__ == "__main__":
    sys.exit(main())
