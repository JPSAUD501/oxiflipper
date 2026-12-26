# SPDX-License-Identifier: GPL-3.0-only
"""Whether an emulator was built with the patches of this checkout. One without them runs all the same, and then a firmware
that needs one of them stands still, or finds something else than it should, and looks as if it were wrong itself."""

from hashlib import sha256
from pathlib import Path

PATCHES = Path(__file__).parent / "patches"


def complaint(emulator: Path) -> str | None:
    """What to tell whoever wants to use it, or nothing when it has them all. It may have more."""
    try:
        # setup.sh writes this at its end, one line for each patch, with its hash first.
        has = {line.split()[0] for line in (emulator / "our-patches").read_text().splitlines()}
    except FileNotFoundError:
        return f"Nothing in {emulator} says which of our patches it was built with. Run scripts/emulator/setup.sh again."
    lacks = [patch.name for patch in sorted(PATCHES.glob("*.patch")) if sha256(patch.read_bytes()).hexdigest() not in has]
    if not lacks:
        return None
    return f"{emulator} was built without {', '.join(lacks)}. Run scripts/emulator/setup.sh again."
