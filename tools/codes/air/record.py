#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what the games for the Video Game Module are compared with, in crates/golden/recorded/apps.

    python3 tools/codes/air/record.py MOMENTUM_APPS MLIB crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, MLIB is the
folder of m-list.h in Momentum, lib/mlib, and gcc is needed. Each game is Momentum's own source, with its engine,
over the stand-ins in tools/codes/air.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# {name}. tools/codes/air/{file}.c says what is in the lines.
# Made by tools/codes/air/record.py, from Momentum-Apps 85b0cdb.
"""
# As the compiler of the firmware has it: a number with a point is a float, also without an f.
FLAGS = ["-std=gnu11", "-O1", "-w", "-fsingle-precision-constant", "-msse2", "-mfpmath=sse"]
# What the sources take from the firmware. All of it is in firmware.h.
HEADERS = [
    "furi.h",
    "core/record.h",
    "dolphin/dolphin.h",
    "furi_hal_interrupt.h",
    "gui/canvas.h",
    "gui/elements.h",
    "gui/gui.h",
    "gui/modules/variable_item_list.h",
    "input/input.h",
    "notification/notification.h",
    "notification/notification_messages.h",
    "storage/storage.h",
]


def main(apps, mlib, folder):
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        for header in HEADERS:
            (place / header).parent.mkdir(parents=True, exist_ok=True)
            (place / header).write_text('#include "firmware.h"\n')

        def record(name, file, golden, source, cases, more=()):
            program = place / file
            folders = [f"-I{path}" for path in (source, source / "src", place, HERE, mlib)]
            sources = [HERE / f"{file}.c", *more]
            subprocess.run(["gcc", *FLAGS, *sources, *folders, "-lm", "-o", program], check=True)
            out = [COMMENT.format(name=name, file=file)]
            for case, words in cases:
                words = [str(word) for word in words]
                answer = subprocess.run([program, *words], capture_output=True, check=True, text=True).stdout
                out.append(f"\n[{case}]\n{answer}")
            (folder / f"{golden}.golden").write_text("".join(out))

        games = [(f"game {at}", (at, misses, 2500)) for at, misses in ((1, 0), (2, 10), (3, 5))]
        record("Air Arkanoid", "arkanoid", "air_arkanoid", apps / "air_arkanoid", [*games, ("tilt", (1, 0, 0))])
        ways = [("arrows", ("arrows",)), ("tilt", ("tilt",))]
        record("Air Labyrinth", "labyrinth", "air_labyrinth", apps / "air_labyrinth", ways)
        games = [(f"game {at}", (at, at % 4)) for at in range(1, 9)]
        # The level and the engine each have a list with the same name.
        engine = [apps / "quadrastic/src/engine/level.c"]
        record("Quadrastic", "quadrastic", "quadrastic", apps / "quadrastic", games, engine)


if __name__ == "__main__":
    apps, mlib, folder = map(Path, sys.argv[1:])
    main(apps, mlib, folder)
