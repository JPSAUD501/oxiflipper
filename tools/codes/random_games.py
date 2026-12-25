#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes three of the games in crates/golden/recorded/apps: Asteroids, Bomberduck and Roots of Life.

    python3 tools/codes/random_games.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is as record.py wants it, and gcc is all that is needed.

The rules are those in the source of each app, compiled as they are, with one change: every `rand() % count` and
`(float)rand() / RAND_MAX` asks the generator of crates/kit. So ours, which begins with the same number and has the same
rules in the same order, gets the same game to the last rock. The C file of each game says who plays, and what is left
out because ours does it better.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# {what}
# Made by tools/codes/random_games.py, from Momentum-Apps 85b0cdb. tools/codes/{program} says what is in the lines.
"""


def between(source, start, end):
    """From the first text to the second one, which is left out."""
    assert start in source, start
    rest = start + source.split(start, 1)[1]
    assert end in rest, end
    return rest.split(end, 1)[0]


def draw_from_kit(rules):
    """No number may come from anywhere else."""
    rules = "\n".join(line for line in rules.splitlines() if not line.startswith("#include"))
    rules = re.sub(r"\(\(float\)rand\(\) / RAND_MAX\)", "share()", rules)
    rules = re.sub(r"rand\(\) & 255", "below(256)", rules)
    rules = re.sub(r"rand(?:om)?\(\) % (\(int\)\w+|\w+|\((?:[^()]|\([^()]*\))*\))", r"below(\1)", rules)
    code = re.sub(r"/\*.*?\*/|//[^\n]*", "", rules, flags=re.DOTALL)
    assert not re.search(r"\brand(?:om)?\(", code), "a random number that is not from the kit"
    return rules


def asteroids(source):
    data = between(source, "#define TAG", "/* ================================ Render")
    return data + between(source, "/* ============================ Game logic", "/* ======================== Flipper")


def roots(source):
    rules = between(source, "#define TAG", "static void draw_root_cell")
    return rules + between(source, "static void ProcessStartInput", "int32_t roots_of_life_game_app")


GAMES = [
    ("asteroids", "asteroids/app.c", asteroids, "Games of Asteroids."),
    ("bomberduck", "bomberduck/bomberduck.c", str, "Games of Bomberduck."),
    ("roots_of_life", "rootoflife/roots_of_life_game.c", roots, "Games of Roots of Life."),
]


def record(apps, folder):
    for name, source, cut, what in GAMES:
        program = f"{name}.c"
        with tempfile.TemporaryDirectory() as place:
            rules = draw_from_kit(cut((apps / source).read_text()))
            (Path(place) / f"{name}_rules.c").write_text(rules)
            binary = Path(place) / "program"
            # As Momentum builds an app: a number with a point is a float.
            options = ["-std=gnu11", "-O1", "-w", "-fsingle-precision-constant", "-ffp-contract=off"]
            subprocess.run(["gcc", *options, HERE / program, f"-I{place}", "-lm", "-o", binary], check=True)
            games = subprocess.run([binary], capture_output=True, check=True).stdout.decode()
        (folder / f"{name}.golden").write_text(COMMENT.format(what=what, program=program) + games)


if __name__ == "__main__":
    record(*map(Path, sys.argv[1:]))
