#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/script_test.rs in the emulator, and says whether scripts run with the code that they ask for
from the card, and how much memory each of them leaves.

    OXIFLIPPER_NO_STORE=1 cargo modules --example script_test
    run.py target/thumbv7em-none-eabihf/release/examples/script_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. Bytes and times are only shown, and each instruction takes
one cycle there. It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge

if __name__ == "__main__":
    sys.exit(judge(__doc__))
