#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/rooms_test.rs in the emulator with the parts on its card, and says whether each area came from
there, how long that took, and what was said when it did not come.

    OXIFLIPPER_LARGE_EXAMPLE=1 cargo modules --example rooms_test --features oxiflipper-firmware/begun
    run.py [--pictures FOLDER] target/thumbv7em-none-eabihf/release/examples/rooms_test EMULATOR target/modules

The stack of the example is deeper than the one of the chip, so it is for the emulator alone. EMULATOR is a folder where
scripts/emulator/setup.sh built one, and the last folder has the parts that the firmware was made with. It takes
mkfs.fat and mtools. With --pictures it writes the screens of what went wrong there, as PBM files. It ends with 0 when
all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import os
import struct
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import Trial, judge

WISH = b"oxi rooms' card\0"
CLUSTER = 32 * 1024
CLUSTERS = 4400
"""A card has clusters of this size, and with so many of them it is FAT16, which keeps the image small."""
FREE = 24
"""So many clusters are left, so that it is soon full."""
LAST = """Filetype: Oxiflipper last update
Version: 1
Package: Oxiflipper 0.2
Folder: update/new
Result: done
"""
UPDATE = {"update/.last": LAST, "update/.untold": "", "update/new/news.en.txt": "A new snake.\n"}
"""What an update leaves to be read."""


def card(parts: Path, scratch: Path) -> Path:
    """The parts where the firmware looks for them, and once more to put them back."""
    image, filler = scratch / "card.img", scratch / "filler"
    files = sorted(parts.glob("*.mod"))
    if not files:
        sys.exit(f"There is no part in {parts}: cargo modules makes them")
    make = ["mkfs.fat", "-F", "16", "-s", str(CLUSTER // 512), "-C", image, str(CLUSTERS * CLUSTER // 1024)]
    subprocess.run(make, check=True, stdout=subprocess.DEVNULL)
    # The emulator only takes a card whose size is a power of two.
    os.truncate(image, 256 * 1024 * 1024)

    def tool(name: str, *arguments: object) -> None:
        subprocess.run([name, "-i", image, *arguments], check=True)

    tool("mmd", "::oxiflipper", "::oxiflipper/parts", "::spare")
    for folder in ("oxiflipper/parts", "spare"):
        tool("mcopy", *files, f"::{folder}/")
    tool("mmd", "::update", "::update/new")
    for name, text in UPDATE.items():
        (scratch / "text").write_text(text)
        tool("mcopy", scratch / "text", f"::{name}")
    used = sum(2 * -(-file.stat().st_size // CLUSTER) for file in files) + 4 + len(UPDATE) + 2
    with filler.open("wb") as file:
        file.truncate((CLUSTERS - used - FREE - 8) * CLUSTER)
    tool("mcopy", filler, "::filler")
    filler.unlink()
    return image


class Hand:
    """What pulls the card out, and puts it back."""

    def __init__(self) -> None:
        self.is_out = 0

    def __call__(self, trial: Trial) -> None:
        # The card has to go out while a part comes from it, which is soon over.
        time.sleep(0.002)
        memory = trial.after(WISH)
        if memory is None:
            return
        (is_out,) = struct.unpack_from("<I", memory)
        if is_out != self.is_out:
            self.is_out = is_out
            trial.ask(f"qom-set /machine sd-card {'off' if is_out else 'on'}")


if __name__ == "__main__":
    sys.exit(judge(__doc__, make_card=card, meanwhile=Hand()))
