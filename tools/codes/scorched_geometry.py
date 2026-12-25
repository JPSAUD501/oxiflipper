#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/scorched.golden and geometry.golden, which our games of those names follow.

    tools/codes/scorched_geometry.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. scorched.c and geometry.c play the source of the apps, and say how they are asked.

A match of Scorched Tanks is rounds, and each round is its lines up to the next one:

    chances   what each question to chance gave, from 0 on: where the tanks are, the wind, and then the ground
    round     who begins, the wind, and the columns of the two tanks
    ground    how high the ground is in each column, from the top
    shot      the angle and the power, where it starts, and in how many steps it hits or misses. The wind that follows
              a miss is the last number
    way       each point of it that is on the display

Geometry Flip has levels, with their things as "type x y length" and the column where they end, and runs through them:

    turns     the milliseconds of each turn of the loop, with P when OK goes down, R when it repeats, U when it goes up,
              and - when nothing happens. "25-*40" is 40 times the same
    seen      after each turn, c for the cube or s for the ship, and the top of it
    ends      "win" or "over", with the turn after the last one that is seen
"""

import itertools
import random
import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# {what}. tools/codes/scorched_geometry.py says what is in the lines.
# Made by it, from Momentum-Apps 85b0cdb.{more}
"""


def quote(text):
    plain = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t")
    return f'"{plain}"'


def build(place, source, name, text):
    (place / name).write_text("\n".join(line for line in text.splitlines() if not line.startswith("#include")))
    program = place / source.removesuffix(".c")
    options = ["-std=gnu11", "-O1", "-w", f"-I{place}"]
    subprocess.run(["gcc", *options, Path(__file__).with_name(source), "-o", program, "-lm"], check=True)
    return program


class Asked:
    """A program that answers each line with a line."""

    def __init__(self, *command):
        self.running = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.running.stdin.close()
        self.running.stdout.close()
        self.running.wait()

    def ask(self, what):
        self.running.stdin.write(f"{what}\n")
        self.running.stdin.flush()
        return self.running.stdout.readline().strip()


def match(program, seed, chance):
    """Three rounds. Each one has some shots that miss, and then one that hits."""
    out = []
    with Asked(program, str(seed)) as game:
        for _ in range(3):
            chances, turn, wind, tanks, ground = (part.strip() for part in game.ask("round").split(";"))
            out += [f"chances: {chances}", f"round: {turn} {wind} {tanks}", f"ground: {ground}"]
            for left in range(chance.randrange(4), -1, -1):
                hits = [aim for aim in game.ask("aims").split(",") if aim]
                if left or not hits:
                    aim = f"{chance.randint(20, 90)} {chance.randint(20, 90)}"
                else:
                    aim = chance.choice(hits)
                start, *rest = (part.strip() for part in game.ask(f"fire {aim}").split(";"))
                if rest == ["outside"]:
                    return None
                end, steps, way = rest
                if end == "miss":
                    _, _, wind, _, _ = (part.strip() for part in game.ask("round").split(";"))
                    end += f" {wind}"
                out += [f"shot: {aim}, {start}, {steps} {end}", f"way: {way}"]
                if end == "hit":
                    break
    return out


def record_scorched(apps, folder, place):
    source = (apps / "scorched_tanks/scorched_tanks_game_app.c").read_text()
    rules, _ = source.split("int32_t scorched_tanks_game_app")
    head, tail = rules.split("static void scorched_tanks_draw_tank")
    rules = head + "static void scorched_tanks_increase_power" + tail.split("static void scorched_tanks_increase_power")[1]
    asks = "rand() % ((max + 1) - min)"
    assert rules.count(asks) == 1
    program = build(place, "scorched.c", "scorched_rules.c", rules.replace(asks, "below((max + 1) - min)"))
    chance = random.Random(2026)
    matches = filter(None, (match(program, seed, chance) for seed in itertools.count(1)))
    out = [COMMENT.format(what="Matches of Scorched Tanks", more=" A shot that leaves the display on the left is not here.")]
    for at, lines in enumerate(itertools.islice(matches, 12), 1):
        out.append("\n".join(["", f"[match {at}]", *lines, ""]))
    (folder / "scorched.golden").write_text("".join(out))


# Each line has something that a reader has to know.
ODD = """# comment
b,3,1
b, 5, 2, 4 # spaces, and a comma, and 9
w,9,0,3
1,12,0,7
2,14,-0
2,16,+2
3 is not a letter,18,1
bridge,20,1,200
b,24,3,0
b,26,3,-4
b,28,3,x
0,30,0
z,32,0
2,34
,36,0
 2,38,0

4,40,1,6
5,42,1 # right
2,44,\t3
2,46,2x
6,48,0\r
7,50,1
8,52,1
9,54,1
b,10,5,9
2,56,1"""
# It ends 10 columns after where the platform begins, and not after its end.
END_OF_W = "b,2,0,3\nw,20,0,30\n"


def made_level(chance):
    """Things that can be passed, more often than not."""
    out, x, is_ship = [], 4, False
    while x < 60:
        kind = chance.choice("bbbb2223345" if not is_ship else "b2345899")
        y = chance.choice([0, 0, 0, 1, 2] if not is_ship else [0, 1, 3, 4, 5])
        more = f",{chance.randint(1, 5)}" if kind == "b" else ""
        out.append(f"{kind},{x},{y}{more}\n")
        if chance.random() < 0.1:
            is_ship = not is_ship
            out.append(f"{'6' if is_ship else '7'},{x + 3},{chance.choice([0, 0, 1])}\n")
        x += chance.randint(1, 5)
    return "".join(out)


def packed(words):
    return " ".join(
        word if count == 1 else f"{word}*{count}"
        for word, count in ((word, len(list(same))) for word, same in itertools.groupby(words))
    )


def run(program, level, turns):
    done, seen = [], []
    with Asked(program, level) as game:
        for passed, key in turns:
            done.append(f"{passed}{key}")
            answer = game.ask(f"{passed} {key}")
            if answer in ("win", "over"):
                return [f"turns: {packed(done)}", f"seen: {packed(seen)}", f"ends: {answer}"]
            shape, top = answer.split()
            seen.append(f"{shape[0]}{top}")
    raise ValueError("it did not end")


def someone(chance):
    """Who presses without looking, on a device whose loop takes as long as it likes."""
    is_down = False
    while True:
        passed = chance.choice([chance.randint(1, 99), chance.randint(40, 60), 50])
        key = "-"
        if chance.random() < 0.3:
            key = "P" if not is_down else chance.choice("RU")
            is_down = key != "U"
        yield passed, key


def record_geometry(apps, folder, place):
    app = apps / "geometry_flip"
    program = build(place, "geometry.c", "geometry_app.c", (app / "dash.c").read_text())
    chance = random.Random(2026)
    demo = (app / "Testing.gflvl").read_text()
    # Momentum lets go of a platform of more than five while it is still under the player. Ours holds, so this one is
    # made short.
    short = "".join(
        ",".join([*line.split(",")[:3], "5\n"]) if line.startswith(("b,10,", "w,30,")) else line
        for line in demo.splitlines(keepends=True)
    )
    levels = {"demo": demo, "odd": ODD, "end of w": END_OF_W, "short demo": short}
    levels |= {f"made {at}": made_level(chance) for at in range(1, 13)}
    out = [COMMENT.format(what="Levels of Geometry Flip, and runs through them", more="")]
    for name, text in levels.items():
        level = place / "level.gflvl"
        level.write_bytes(text.encode())
        with Asked(program, level) as game:
            *things, end = game.ask("things").split(", ")
        out.append(f"\n[{name}]\ntext: {quote(text)}\nthings: {', '.join(things)}\nend: {end}\n")
        if name in ("demo", "odd", "end of w"):
            continue
        runs = [run(program, level, someone(chance)) for _ in range(3)]
        for pace in (50, 24):
            with Asked(program, level) as game:
                way = game.ask(f"way {pace}")
            if way != "none":
                runs.append(run(program, level, ((pace, key) for key in way)))
        for lines in runs:
            out.append("\n".join([*lines, ""]))
    (folder / "geometry.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory() as place:
        record_scorched(apps, folder, Path(place))
        record_geometry(apps, folder, Path(place))
