#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/secrets_test.rs in the emulator, and says whether the random numbers and the keys that nobody can
read come through their ports as they should.

    cargo firmware --example secrets_test
    run.py target/thumbv7em-none-eabihf/release/examples/secrets_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. Its keys are not those of the factory, but it says for them
what upstream expects. It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge

if __name__ == "__main__":
    sys.exit(judge(__doc__))
