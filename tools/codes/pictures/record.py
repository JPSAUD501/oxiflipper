#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our apps to draw with and to watch are compared with, in crates/golden/recorded/apps.

    python3 tools/codes/pictures/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. Each one is the whole source of Momentum's app, over the stand-ins of tools/codes/arcade.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# {name}. tools/codes/pictures/{file}.c says what is in the lines.
# Made by tools/codes/pictures/record.py, from Momentum-Apps 85b0cdb.
"""
FLAGS = ["-std=gnu11", "-O1", "-w", "-msse2", "-mfpmath=sse"]
SPACE = ["vec2", "list", "settings", "planet", "debri", "asteroid"]


def main(apps, folder):
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)

        def record(name, file, sources, cases):
            texts = [(apps / source).read_text() for source in sources]
            lines = [line for text in texts for line in text.splitlines() if not line.startswith("#include")]
            (place / "game.c").write_text("\n".join(lines))
            includes = [f"-I{path}" for path in (place, HERE, HERE.parent / "arcade")]
            subprocess.run(["gcc", *FLAGS, HERE / f"{file}.c", *includes, "-lm", "-o", place / file], check=True)
            out = COMMENT.format(name=name, file=file)
            for case, words in cases:
                words = [str(word) for word in words]
                answer = subprocess.run([place / file, *words], capture_output=True, check=True, text=True).stdout
                out += f"\n[{case}]\n" + "".join(f"{line.rstrip()}\n" for line in answer.splitlines())
            (folder / f"{file}.golden").write_text(out)

        drawings = [(f"drawing {seed}", (seed, length)) for seed, length in enumerate([20, 60, 200, 400])]
        record("Drawings in Paint", "paint", ["paint/paint.c"], drawings)
        record("Drawings in Etch A Sketch", "etch", ["etch_a_sketch/etch_a_sketch.c"], drawings)
        letters = [(1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1), (1, 1, 1, 1), (0, 1, 0, 1)]
        columns = [(0, 3, 1), (-20, 10, 3), (5, 1, 20), (-63, 7, 2)]
        record(
            "The rain of fmatrix",
            "fmatrix",
            ["fmatrix/fmatrix.c"],
            [("letters " + "".join(map(str, words)), ("letters", *words)) for words in letters]
            + [("column {} {} {}".format(*words), ("column", *words)) for words in columns],
        )
        ways = [
            (50, 0, 10, 30, 0, 64, 32, 3),
            (50, -2, 32, 20, 5, 64, 32, 2),
            (100, 130, 50, -30, -20, 21, 30, 3, 64, 12, 2, 106, 55, 3),
            (1, 40, -2, 10, 25, 64, 32, 3),
            (30, 64, 66, 15, -40, 32, 20, 3, 96, 40, 2),
        ]
        files = [(50, 3, 1, 16, 16, 1, 2, 10), (1, 1, 5, 1, 1, 0, 1, 0), (100, 8, 0, 32, 32, 5, 5, 50)]
        record(
            "Ways among the planets of Space Playground, and its options",
            "fzspground",
            [f"space_playground/{part}.h" for part in SPACE],
            [(f"way {at}", ("way", *words)) for at, words in enumerate(ways)]
            + [(f"file {at}", ("file", *words)) for at, words in enumerate(files)],
        )


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
