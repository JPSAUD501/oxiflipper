#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/pictures_test.rs in the emulator, and says how long each kind of screen takes to draw.

    cargo firmware --locked --example pictures_test
    run.py target/thumbv7em-none-eabihf/release/examples/pictures_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. Each line has two times: with the words that a person mostly
finds there, and with the hardest ones that we know. The numbers in brackets say which those were, by their places in the
example, and the last one is the theme: 0 for ours. The emulator counts instructions, 16 ns for each, so they do not depend on how busy this computer is, and a real
core takes longer. It ends with 0 when no picture takes more than 8 ms, or than what the example allows for the four kinds that
need more, 1 when one does, and 4 when the emulator did not run.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge

if __name__ == "__main__":
    sys.exit(judge(__doc__))
