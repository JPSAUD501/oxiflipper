# SPDX-License-Identifier: GPL-3.0-only
"""Where things are in the flash, as firmware/memory.x says it."""

import re
from pathlib import Path

MAP = (Path(__file__).resolve().parents[2] / "firmware/memory.x").read_text()


def pages(name: str) -> slice:
    """The bytes of the flash that one of its regions has, counted from the first one."""
    found = re.search(rf"^ *{name} *: *ORIGIN = 0x08(\w+), LENGTH = (\d+)K$", MAP, re.MULTILINE)
    assert found, f"memory.x does not say where {name} is"
    start = int(found[1], 16)
    return slice(start, start + int(found[2]) * 1024)
