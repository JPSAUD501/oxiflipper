#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/calls_test.rs in the emulator, and says whether a call of two bytes is like any other, from
wherever it is made.

    cargo firmware --example calls_test
    run.py target/thumbv7em-none-eabihf/release/examples/calls_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It says how many instructions more each call took, and knows
nothing of how long a device takes for them. It ends with 0 when all is right, 1 when something is not, and 4 when the
emulator did not run.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge

if __name__ == "__main__":
    sys.exit(judge(__doc__))
