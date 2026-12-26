#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what Yatzee, Rubik's Cube Scrambler and Color Guess of Momentum answer, for crates/golden/recorded/apps.

    python3 tools/codes/dice.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. Each app is compiled with a small C file from here, which presses its keys.
"""

import itertools
import random
import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# {what}
# Made by tools/codes/dice.py, from Momentum-Apps 85b0cdb.
"""
BOXES = 13
FULL_HOUSE, YATZEE = 8, 12
SCRAMBLES = 20000


def build(place, harness, name, *sources):
    """Compiles sources of an app, without what they include, inside of a program of ours."""
    lines = [line for source in sources for line in source.read_text().splitlines()]
    (place / name).write_text("\n".join(line for line in lines if not line.startswith(("#include", "#pragma"))) + "\n")
    program = place / harness.removesuffix(".c")
    here = Path(__file__).with_name(harness)
    options = ["-std=gnu11", "-O1", "-w", "-iquote", place]
    copy = place / f"harness_{harness}"
    copy.write_text(here.read_text())
    subprocess.run(["gcc", *options, copy, "-lm", "-o", program], check=True)
    return program


def ask(program, lines=(), *more):
    text = "".join(f"{line}\n" for line in lines)
    return subprocess.run([program, *more], input=text, capture_output=True, text=True, check=True).stdout.splitlines()


def record_yatzee(apps, place, folder):
    program = build(place, "yatzee.c", "yatzee.c", apps / "yatzee" / "yatzee.c")
    out = [COMMENT.format(what="Yatzee: what every five dice are worth in each box, and whole games.")]

    hands = ["".join(hand) for hand in itertools.combinations_with_replacement("123456", 5)]
    asked = [f"r{hand} s{box}" for hand in hands for box in range(BOXES)]
    answers = [answer.split("\t")[1].split() for answer in ask(program, asked)]
    for at, hand in enumerate(hands):
        boxes = [answers[at * BOXES + box][2 + box] for box in range(BOXES)]
        out.append(f"\n[{hand}]\nboxes: {' '.join(boxes)}\n")

    chance = random.Random(2026)
    games = []
    for game in range(24):
        # Some games have many of a kind, for the bonuses, and more than one Yatzee.
        luck = [0, 0.4, 0.8, 1][game % 4]
        wants, open_boxes, more_yatzees = [], list(range(BOXES)), 0
        while open_boxes:
            face = chance.choice("123456")
            throw = lambda count: "".join(face if chance.random() < luck else chance.choice("123456") for _ in range(count))
            dice, kept = list(throw(5)), set()
            turn = ["r" + "".join(dice)]
            for _ in range(chance.randint(0, 2)):
                for at in range(5):
                    if (at in kept) != (dice[at] == max(dice, key=dice.count)) or chance.random() < 0.05:
                        kept ^= {at}
                        turn.append(f"k{at}")
                rolled = [at for at in range(5) if at not in kept]
                if not rolled:
                    break
                for at, fell in zip(rolled, throw(len(rolled)), strict=True):
                    dice[at] = fell
                turn.append("r" + "".join(dice[at] for at in rolled))
            alike = sorted(map(dice.count, set(dice)))
            if alike == [5] and YATZEE not in open_boxes and more_yatzees < 3:
                more_yatzees += 1
                wants += [*turn, f"s{YATZEE}"]
                continue
            if alike == [5] and YATZEE in open_boxes:
                box = YATZEE
            elif int(dice[0]) - 1 in open_boxes and luck and dice.count(dice[0]) > 2:
                box = int(dice[0]) - 1
            else:
                box = chance.choice(open_boxes)
            # Momentum takes three alike for a full house with nearly any other two, as the first part of the file shows. That is a
            # mistake, and nothing to follow in a whole game.
            if box == FULL_HOUSE and alike in ([1, 4], [1, 1, 3]):
                continue
            open_boxes.remove(box)
            wants += [*turn, f"s{box}"]
        games.append(wants)
    # Three of each face are 63, the least that has the bonus.
    games.append([want for face in "123456" for want in (f"r{face * 3}{'12' if face > '2' else '34'}", f"s{int(face) - 1}")])
    games[-1] += [want for box in range(6, BOXES) for want in ("r12346", f"s{box}")]
    for game, (wants, answer) in enumerate(zip(games, ask(program, map(" ".join, games)), strict=True)):
        out.append(f"\n[game {game}]\n")
        for want, after in zip(wants, answer.split("\t"), strict=True):
            dice, kept, *boxes, upper, total, is_over = after.split()
            place_, told = int(want[1:]), {"r": "roll", "k": "keep", "s": "score"}[want[0]]
            if told == "roll":
                out.append(f"roll: {dice}\n")
            elif told == "keep":
                out.append(f"keep: {place_ + 1}, now {kept}\n")
            else:
                out.append(f"score: {place_ + 1}, boxes {' '.join(boxes)}, upper {upper}, total {total}\n")
        assert is_over == "1"
    (folder / "yatzee.golden").write_text("".join(out))


def record_scrambler(apps, place, folder):
    program = build(place, "scrambler.c", "scrambler_app.c", apps / "rubiks_cube_scrambler" / "scrambler.c")
    scrambles = [line.split() for line in ask(program, (), str(SCRAMBLES))]
    [length] = {len(scramble) for scramble in scrambles}
    turns = sorted({move[1:] or "none" for scramble in scrambles for move in scramble})
    out = [COMMENT.format(what=f"Rubik's Cube Scrambler: what is in {SCRAMBLES} scrambles, and which face comes after two.")]
    out.append(f"\n[scramble]\nmoves: {length}\nturns: {' '.join(turns)}\nfirst: {' '.join(scrambles[0])}\n")
    after = {}
    for scramble in scrambles:
        faces = [move[0] for move in scramble]
        for one, other, then in zip(faces, faces[1:], faces[2:]):
            after.setdefault((one, other), set()).add(then)
    for (one, other), then in sorted(after.items()):
        out.append(f"\n[after {one} {other}]\nnext: {' '.join(sorted(then))}\n")
    (folder / "rubiks-cube-scrambler.golden").write_text("".join(out))


def record_color_guess(apps, place, folder):
    app = apps / "color_guess"
    parts = ["helpers/color_guess_custom_event.h", "views/color_guess_play.h", "helpers/color_guess_colors.h"]
    program = build(place, "color_guess.c", "color_guess_app.c", *(app / part for part in [*parts, "views/color_guess_play.c"]))
    words = ask(program)[0].split()
    levels = {}
    for word in words:
        if word.islower():
            colors = levels[word] = []
        else:
            colors.append(word)
    out = [COMMENT.format(what="Color Guess: the colors of each level, and how close each step of a round is.")]
    for level, colors in levels.items():
        out.append(f"\n[{level}]\n" + "".join(f"color: {color}\n" for color in colors))

    chance = random.Random(2026)
    rounds = []
    for at in range(24):
        level = list(levels)[at % 3]
        color = chance.randrange(len(levels[level]))
        keys = "".join(chance.choice("uudlr") for _ in range(30)) if at % 2 else ""
        digits, place_ = [0] * 6, 0
        for key in keys:
            place_ = (place_ + {"l": -1, "r": 1}.get(key, 0)) % 6
            digits[place_] = (digits[place_] + {"u": 1, "d": -1}.get(key, 0)) % 16
        for _ in range(6):
            up = (int(levels[level][color][place_], 16) - digits[place_]) % 16
            keys += "u" * up if up <= 8 else "d" * (16 - up)
            keys += "r"
            place_ = (place_ + 1) % 6
        # The game opens on the normal level, and OK goes to the next one.
        rounds.append(((at % 3 - 1) % 3, color, keys, level))
    lines = [f"{changes} {color} {keys}" for changes, color, keys, _ in rounds]
    for at, (answer, (*_, level)) in enumerate(zip(ask(program, lines)[1:], rounds, strict=True)):
        color, *steps = answer.split("\t")
        out.append(f"\n[round {at}, {level}]\ncolor: {color}\n")
        for step in steps:
            out.append(f"key: {step}\n")
            if step.endswith("found"):
                break
        else:
            # The first color is the one of the digits, so the app never says that it was found.
            assert color == "000000", color
    (folder / "color-guess.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory() as place:
        record_yatzee(apps, Path(place), folder)
        record_scrambler(apps, Path(place), folder)
        record_color_guess(apps, Path(place), folder)
