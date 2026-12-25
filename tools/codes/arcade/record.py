#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our arcade games are compared with, in crates/golden/recorded/apps.

    python3 tools/codes/arcade/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. Each game is the whole source of Momentum's app over the stand-ins in tools/codes/arcade, with a player that
looks at the state of the game and chooses keys.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# Games of {name}. tools/codes/arcade/{file}.c says what is in the lines.
# Made by tools/codes/arcade/record.py, from Momentum-Apps 85b0cdb.
"""
# As the compiler of the firmware has it: a number with a point is a float, also without an f.
FLAGS = ["-std=gnu11", "-O1", "-w", "-fsingle-precision-constant", "-msse2", "-mfpmath=sse"]


def build(place, apps, source, file):
    lines = (apps / source).read_text().splitlines()
    (place / "game.c").write_text("\n".join(line for line in lines if not line.startswith("#include")))
    program = place / file
    subprocess.run(["gcc", *FLAGS, HERE / f"{file}.c", f"-I{place}", f"-I{HERE}", "-lm", "-o", program], check=True)
    return program


def main(apps, folder):
    # How well the player plays, and for how long at most.
    arkanoid = [(100, 58, 9000)] * 3 + [(6, 58, 9000)] * 4 + [(55, 64, 9000)] * 6
    flappy = [(bird, 1000, 3000) for bird in range(3)] + [(bird, 995, 3000) for bird in range(3) for _ in range(12)]
    runner = [(100, 6000)] * 3 + [(90, 6000)] * 12
    invaders = [(100, 9000)] * 8 + [(40, 9000)] * 6 + [(0, 9000)] * 2
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)

        def record(name, file, source, games, more=()):
            program = build(place, apps, source, file)
            out = [COMMENT.format(name=name, file=file)]
            for at, words in enumerate(games):
                words = [str(word) for word in (at, *words)]
                answer = subprocess.run([program, *words], capture_output=True, check=True, text=True).stdout
                out.append(f"\n[game {at}]\n{answer}")
            for case, words in more:
                answer = subprocess.run([program, *words], capture_output=True, check=True, text=True).stdout
                out.append(f"\n[{case}]\n{answer}")
            text = "\n".join(line.rstrip() for line in "".join(out).splitlines())
            (folder / f"{file}.golden").write_text(text + "\n")

        record("Arkanoid", "arkanoid", "arkanoid/arkanoid_game.c", arkanoid)
        files = ["", "05", "0501", "05010000", "0501000007", "ffff0000"]
        record(
            "Flappy Bird",
            "flappy_bird",
            "flappy_bird/flappy_bird.c",
            [(*words, "03000000" if at % 2 else "") for at, words in enumerate(flappy)],
            [(f"file {file or 'none'}", ["0", "0", "0", "0", file]) for file in files],
        )
        record("T-Rex Runner", "t_rex_runner", "t_rex_runner/trexrunner.c", runner)
        record("Yappy Invaders", "yapinvaders", "yappy_invaders/space.c", invaders)


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
