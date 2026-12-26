#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/doom.golden, which our DOOM is compared with.

    tools/codes/doom.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. The levels are ours: the one of the app comes from another game, and is not in the program that this builds.

What is recorded, as it is before the first tick and then after each one, of which there are 12 in a second:

    level     its rows, from the top. P is the person, who looks to the right, E a foe, M a medikit and K a key
    health    what the person has at first
    keys      U is Up, D Down, L Left, R Right, O a press of OK and . none, each with the ticks that it is down for
    people    where the person is and looks: x and y, of which a cell has 65536, and 65536 are a turn to the right
    healths   and `found`, how many keys they have, and `guns`, how high the gun is
    foes      what the first foe does, its health, and its x. It is not there until the person looks at it
    walls     after the last tick, how far the wall is in every second column of the 128, in twentieths of a cell. What
              is closer than one cell is one cell away
"""

import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# DOOM, in levels of ours. tools/codes/doom.py says what is in the lines.
# Made by it, from Momentum-Apps 85b0cdb.
"""
HALL = "############ #P.........# ############"
ROOM = "############ #....#.....# #.P......#.# #...##.....# #..........# ############"


def cases():
    yield "walks and stops", HALL, 100, "U14 .8 D10 .8"
    yield "turns", HALL, 100, "R15 .2 L20"
    for keys in ("U1", "R4 U2", "L7 U6", "R22", "L3 U3 R9"):
        yield f"walls after {keys}", ROOM, 100, keys
    yield "a foe that fires", "########## #P..E....# ##########", 100, ".100"
    yield "a foe within reach", "########## #P.E.....# ##########", 100, "U9 .60"
    for far in (2, 4, 7):
        level = "############ #P" + "." * (far - 1) + "E" + "." * (9 - far) + "# ############"
        for turn in range(4):
            yield f"a shot at {far} cells, {turn} turns aside", level, 100, f".9 R{turn} O1 .2"
    yield "one shot after the other", HALL, 100, ".9" + " O1 .5" * 4
    for health in (30, 70):
        yield f"a medikit with {health}", "########## #P.M.....# ##########", health, "U16"
    yield "a key", "########## #P.K.....# ##########", 100, "U16"


def main(apps, folder):
    here = Path(__file__).parent
    out = [COMMENT]
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        (place / "game").mkdir()
        for name in ("constants.h", "types.h", "types.c", "entities.h", "entities.c", "doom.c"):
            lines = (apps / "doom" / name).read_text().splitlines()
            # Without the song, which takes a thread of its own.
            kept = [line for line in lines if not line.startswith(("#include", "#define SOUND"))]
            (place / "game" / name).write_text("\n".join(kept) + "\n")
        program = place / "doom"
        options = ["-std=gnu11", "-O1", "-w", "-fsingle-precision-constant", f"-I{place}", f"-I{here}"]
        subprocess.run(["gcc", *options, here / "doom.c", "-lm", "-o", program], check=True)
        for name, level, health, keys in cases():
            words = [program, level, str(health), *keys.split()]
            answer = subprocess.run(words, capture_output=True, check=True, text=True).stdout
            answer = "\n".join(line.rstrip() for line in answer.splitlines())
            out.append(f"\n[{name}]\nlevel: {level}\nhealth: {health}\nkeys: {keys}\n{answer}\n")
    (folder / "doom.golden").write_text("".join(out))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
