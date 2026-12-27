#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/codes_test.rs in the emulator, and says whether what remotes sent is heard and said through the
port of the codes as it is on a computer, and what comes from sensors and to pagers through the port of the ears.

    cargo firmware --example codes_test
    run.py target/thumbv7em-none-eabihf/release/examples/codes_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It ends with 0 when all is right, 1 when something is not,
and 4 when the emulator did not run.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge

if __name__ == "__main__":
    sys.exit(judge(__doc__))
