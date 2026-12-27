#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/app_test.rs in the emulator, and says whether apps run there and hostile ones stay in their cage.

    cargo apps --example app_test
    run.py [--pictures FOLDER] target/thumbv7em-none-eabihf/release/examples/app_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. With --pictures it writes what the apps showed there, as PBM
files. It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge

if __name__ == "__main__":
    sys.exit(judge(__doc__))
