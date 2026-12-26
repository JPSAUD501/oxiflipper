#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/login_test.rs in the emulator, and says whether the security key makes a key for a site and signs
in with it, and how long that takes and keeps the rest of the device waiting.

    cargo firmware --example login_test
    run.py target/thumbv7em-none-eabihf/release/examples/login_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. Its chip has a made-up key in slot 11 from the start, as
that of a person who used the security key before. The program fills no slot. It ends with 0 when all is right, 1 when
something is not, and 4 when the emulator did not run.
"""

import hashlib
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge

if __name__ == "__main__":
    sys.exit(judge(__doc__, keys={11: hashlib.sha256(b"a key of its own, for a trial").digest()}))
