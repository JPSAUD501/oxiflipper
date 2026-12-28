#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/bus_test.rs in the emulator, and says whether the light, the charger and the gauge answer, also
after a transfer to nobody, one that never ended and one that was dropped.

    cargo firmware --example bus_test
    run.py target/thumbv7em-none-eabihf/release/examples/bus_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. A transfer takes no time there and no wire is ever held low,
so what frees one is only seen on a device. It ends with 0 when all is right, 1 when something is not, and 4 when the
emulator did not run.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge

if __name__ == "__main__":
    sys.exit(judge(__doc__))
