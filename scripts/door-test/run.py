#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/door_test.rs in the emulator, and says whether it hears cards and a key at once.

    cargo firmware --example door_test
    run.py target/thumbv7em-none-eabihf/release/examples/door_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It ends with 0 when all is right, 1 when something is not,
and 4 when the emulator did not run.
"""

import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import Trial, judge

KEY = "01 A1 B2 C3 D4 E5 F6"


def hold_a_key(trial: Trial) -> Iterator[None]:
    script = trial.emulator / "scripts/fe_ibutton.py"
    made = subprocess.run([sys.executable, script, "ds1990", *KEY.split()], capture_output=True, text=True, check=True)
    file = Path(trial.scratch.name) / "key"
    file.write_text(made.stdout)
    if answer := trial.ask(f"qom-set /machine/ibutton key file:{file}"):
        raise RuntimeError(answer)
    yield


if __name__ == "__main__":
    sys.exit(judge(__doc__, hold_a_key))
