#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/mods_test.rs in the emulator with our apps on its card, and says whether they open, close and
stay in their place.

    OXIFLIPPER_LARGE_EXAMPLE=1 cargo apps --example mods_test
    run.py [--pictures FOLDER] target/thumbv7em-none-eabihf/release/examples/mods_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. The packages are those that `cargo apps` left in
target/apps, with the one that is up to no good, and the card is made each time, which takes mtools and mkfs.vfat. With
--pictures it writes what the display showed there, as PBM files. It ends with 0 when all is right, 1 when something is not,
and 4 when the emulator did not run.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import judge  # noqa: E402


def tool(*call: object, given: bytes | None = None) -> None:
    subprocess.run([str(part) for part in call], input=given, stdout=subprocess.DEVNULL, check=True)


def make_card(path: Path) -> None:
    tool("truncate", "-s", "64M", path)
    tool("mkfs.vfat", "-F", "32", "-s", "1", path)
    tool("mmd", "-i", path, "::apps", "::apps/Tools", "::apps_data", "::apps_data/hostile", "::apps_data/other")
    packages = [*sorted((ROOT / "target/apps").glob("*.oxi")), ROOT / "target/apps/trial/mods_test/hostile.oxi"]
    tool("mcopy", "-i", path, *packages, "::apps/Tools")
    tool("mcopy", "-i", path, "-", "::apps_data/other/secret.txt", given=b"secret")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        card = Path(folder) / "card"
        make_card(card)
        sys.exit(judge(__doc__, card=card))
