#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes the plays of Zombiez and Heap Defence in crates/golden/recorded/apps, which ours are compared with.

    python3 tools/codes/followed.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed.

Only the rules of each app are taken from its source, up to where its loop begins, and zombiez.c and heap_defence.c play
them. Whoever plays is made up.
"""

import random
import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# {what}
# Made by tools/codes/followed.py, from Momentum-Apps 85b0cdb.
# tools/codes/{source} says what is in the lines.
"""


def build(place, app, name, ends):
    """The rules come before `ends` in the source of the app."""
    [rules, _] = (app / f"{name}.c").read_text().split(ends)
    rules = "\n".join(line for line in rules.splitlines() if not line.startswith("#include"))
    (Path(place) / f"{name}_rules.c").write_text(rules)
    program = Path(place) / name
    here = Path(__file__).with_name(f"{name}.c")
    subprocess.run(["gcc", "-std=gnu11", "-O1", "-w", f"-I{place}", here, "-o", program], check=True)
    return program


def run(program, *arguments, text=""):
    return subprocess.run([program, *arguments], input=text, capture_output=True, text=True, check=True).stdout


def record_zombiez(apps, folder):
    chance = random.Random(2026)

    def someone(program, steps, aims):
        """With `aims` it goes to the nearest zombie and shoots at it. Without, it presses anything."""
        moves, seed, lives = "", chance.randrange(1 << 16), 20 if aims else 2
        for _ in range(steps):
            keys = "".join(chance.choices("^v!r", [6, 6, 2, 1], k=chance.randrange(4)))
            if aims and moves:
                last = run(program, text=f"{lives} {seed} {moves}\n").splitlines()[-2].split(" ")
                person = int(last[4])
                zombies = [tuple(map(int, place.split(","))) for place in last[6].split(";") if place != "-"]
                height = min(zombies)[1] + 1 if zombies else person
                keys = "^" * min(2, max(0, person - height)) + "v" * min(2, max(0, height - person))
                keys += "r" if chance.randrange(3) == 0 else ""
                keys += "!" if abs(person - height) < 4 and chance.randrange(3) == 0 else ""
            moves += keys + chance.choice(".:")
        return lives, seed, moves

    out = [COMMENT.format(what="Games of Zombiez, with a line for each step.", source="zombiez.c")]
    with tempfile.TemporaryDirectory() as place:
        program = build(place, apps / "zombiez", "zombiez", "int32_t zombiez_game_app")
        for at, (steps, aims) in enumerate([(200, True), (200, True), (300, False)]):
            lives, seed, moves = someone(program, steps, aims)
            out.append(f"\n[game {at}]\nlives: {lives}\nmoves: {moves}\n")
            out += [f"step: {line}\n" for line in run(program, text=f"{lives} {seed} {moves}\n").split("\n") if line]
    (folder / "zombiez.golden").write_text("".join(out))


def record_heap_defence(apps, folder):
    chance = random.Random(2026)
    games = []
    with tempfile.TemporaryDirectory() as place:
        program = build(place, apps / "heap_defence", "heap_defence", "/**\n * #Callback")
        for at in range(400):
            moves, way = "", "L"
            for step in range(1200):
                way = chance.choice("LR") if chance.randrange(20) == 0 else way
                moves += way if chance.randrange(3) == 0 else ""
                moves += "U" if chance.randrange(12) == 0 else ""
                moves += "*" if step % 6 == 0 else ""
                moves += "."
            answer = run(program, str(at + 1), "1" if at % 4 else "0", moves).splitlines()
            games.append((int(answer[-1].split()[0]), len(answer), answer))
    # Some that were over soon, and the longest ones with the most rows.
    games.sort(key=lambda game: game[:2])
    out = [COMMENT.format(what="Games of Heap Defence.", source="heap_defence.c")]
    for at, (_, _, (moves, boxes, *seen)) in enumerate(games[:4] + games[-8:]):
        out.append(f"\n[game {at}]\nmoves: {moves}\nboxes: {boxes}\n")
        out += [f"seen: {line}\n" for line in seen]
    (folder / "heap_defence.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    record_zombiez(apps, folder)
    record_heap_defence(apps, folder)
