#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what Slot Machine and Multi-Dice of Momentum answer, for crates/golden/recorded/apps.

    python3 tools/codes/apps.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc and
objcopy are needed.

The authors of these apps gave no license, so nothing of theirs is here. outside.c runs each app whole, presses its keys
and gives it random numbers, and this program reads what it draws. It learns by trying which number does what.
"""

import functools
import itertools
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# {what}
# Made by tools/codes/apps.py, from Momentum-Apps 85b0cdb.
"""
SYMBOLS = 5
START_MONEY, START_BET = 1500, 300
# More than the longest spin takes.
UNTIL_IT_STOPS = "." * 40


class App:
    """An app of Momentum, as somebody who holds the device knows it."""

    def __init__(self, folder, place):
        manifest = (folder / "application.fam").read_text()
        entry = re.search(r'entry_point="(\w+)"', manifest)[1]
        [source] = folder.glob("*.c")
        code = "\n".join(line for line in source.read_text().splitlines() if not line.startswith("#include"))
        icons = [picture.stem for picture in sorted((folder / "assets").glob("*.png"))]
        code = "".join(f'static const Icon I_{icon} = {{"{icon}"}};\n' for icon in icons) + code
        copy = Path(place) / f"{folder.name}.c"
        copy.write_text(code)
        self.program = Path(place) / folder.name
        whole = copy.with_suffix(".o")
        options = [f'-DAPP="{copy}"', f"-DENTRY={entry}"]
        here = Path(__file__).with_name("outside.c")
        subprocess.run(["gcc", "-std=gnu11", "-Os", "-w", "-fno-pie", *options, "-c", here, "-o", whole], check=True)
        # The firmware loads an app into memory that can be written, its texts too, and Multi-Dice writes there.
        writable = ".rodata.str1.1=.data.texts,alloc,load,data,contents"
        subprocess.run(["objcopy", "--rename-section", writable, whole], check=True)
        subprocess.run(["gcc", "-no-pie", whole, "-o", self.program], check=True)

    def play(self, happens, numbers=(), saved="-"):
        """The lines that it answers, each app from its start."""
        numbers = ",".join(map(str, numbers))
        run = subprocess.run([self.program, numbers, saved], input=happens, capture_output=True, text=True, check=True)
        return run.stdout.splitlines()


def items(picture):
    """What is in a picture, as x, y and what it is."""
    found = [item.split(",", 2) for item in picture.split("\t")]
    return [(int(x), int(y), what) for x, y, what in found]


def reels(picture):
    """The symbols and how far down each is, from left to right."""
    found = [(x, y, what[1:-1]) for x, y, what in items(picture) if re.fullmatch(r"<x\w+>", what)]
    return [(y, what) for _, y, what in sorted(found)]


def stopped(pictures):
    """The last picture that has the reels, because a win takes their place."""
    return next(picture for picture in reversed(pictures) if reels(picture))


def text(picture, pattern):
    """What a text of the picture has at the place in brackets, or nothing."""
    return next((found[1] for *_, what in items(picture) if (found := re.fullmatch(pattern, what))), None)


def amounts(picture):
    """The money and the bet that Slot Machine shows."""
    return [what[1:] for *_, what in items(picture) if what.startswith("$")]


def bets(steps):
    """The keys that move the bet by so many steps of 10. A tap is three, and a held key as many as one likes."""
    key = "U" if steps > 0 else "D"
    assert steps == 0 or abs(steps) >= 3
    return f"({key}{abs(steps) - 3})" if steps else ""


def record_slotmachine(app, folder):
    @functools.cache
    def last_numbers(count):
        """Which random numbers of a spin of so many reels are the ones that stay, one for each reel."""
        numbers = [count - 2] + [0] * (10 * count)
        still = stopped(app.play("!O" + UNTIL_IT_STOPS, numbers))
        places = [None] * count
        for at in range(1, len(numbers)):
            tried = numbers.copy()
            tried[at] = 1
            now = stopped(app.play("!O" + UNTIL_IT_STOPS, tried))
            for reel, (before, after) in enumerate(zip(reels(still), reels(now), strict=True)):
                if before != after:
                    places[reel] = at
        return places

    def spin_numbers(symbols):
        numbers = [len(symbols) - 2] + [0] * (10 * len(symbols))
        for at, symbol in zip(last_numbers(len(symbols)), symbols, strict=True):
            numbers[at] = symbol
        return numbers

    out = [COMMENT.format(what="Slot Machine: what each spin gives, how long it takes, and whole games.")]

    for count in range(2, 5):
        # The first one is of the key that goes down, before the spin.
        _, *pictures = app.play("!O" + UNTIL_IT_STOPS, spin_numbers([0, 1, 2, 3][:count]))
        rows = [[y for y, _ in reels(picture)] for picture in pictures]
        moves = next(at for at in range(len(rows)) if all(row == rows[-1] for row in rows[at:])) + 1
        out.append(f"\n[spin {count}]\npictures: {moves}\n")
        for reel in range(count):
            out.append(f"reel: {' '.join(str(row[reel]) for row in rows[:moves])}\n")

    chance = random.Random(2026)
    for count in range(2, 5):
        for symbols in itertools.combinations_with_replacement(range(SYMBOLS), count):
            symbols = chance.sample(symbols, count)
            steps = chance.choice([-29, -28, -20, -17, -11, -7, -3, 0, 3, 7, 13, 50, 120])
            pictures = app.play(f".{bets(steps)}!.O{UNTIL_IT_STOPS}", spin_numbers(symbols))
            pictures = [line for line in pictures if not line.startswith("file")]
            after, bet = pictures[-1], amounts(pictures[0])[1]
            names = " ".join(what for _, what in reels(stopped(pictures)))
            money, best = amounts(after)[0], text(after, r"HS:\$(\d+)")
            out.append(f"\n[{names} for {bet}]\nreels: {names}\nbet: {bet}\nmoney before: {START_MONEY}\n")
            out.append(f"win: {text(after, r'You win: .(.*)!') or 0}\nmoney after: {money}\nbest: {best}\n")

    for game in range(6):
        happens, numbers, told, bet = ".?", [], [], START_BET
        for _ in range(40):
            picture = [line for line in app.play(happens, numbers) if "\t" in line][-1]
            money = int(amounts(picture)[0])
            if money < 10:
                break
            # Below what is shown, which may be more than there is.
            most = (money - 1) // 10 * 10
            wanted = max(10, min(most, 10 * chance.randint(1, max(1, most // (30 if game < 3 else 10)))))
            steps = (wanted - bet) // 10
            if abs(steps) < 3:
                steps = -3 if bet >= 40 and bet > most - 30 else 3 if bet + 30 <= most else 0
            # A bet that is over what is left can only go down.
            if bet + 10 * steps > most:
                continue
            bet += 10 * steps
            symbols = [chance.randrange(SYMBOLS) for _ in range(chance.randint(2, 4))]
            happens += bets(steps) + "O" + UNTIL_IT_STOPS + "?"
            numbers += spin_numbers(symbols)
            after = [line for line in app.play(happens, numbers) if "\t" in line][-1]
            win = text(after, r"You win: .(.*)!") or "0"
            happens += "O?" if win != "0" or text(after, "(You lose.*)") else ""
            shown = [line for line in app.play(happens, numbers) if "\t" in line][-1]
            names = " ".join(what for _, what in reels(shown))
            money, there = amounts(shown)
            assert there == str(bet)
            told.append(
                f"spin: {bet} on {names} wins {win}, money {money}, best {text(shown, r'HS:.(\d+)')}\n"
            )
        out.append(f"\n[game {game}]\n" + "".join(told))
    (folder / "slotmachine.golden").write_text("".join(out))


def record_multi_dice(app, folder):
    def result(picture):
        """The line under the one that says what was rolled and when."""
        return next(what for x, y, what in items(picture) if (x, y) in [(64, 20), (64, 18)])

    out = [COMMENT.format(what="Multi-Dice: its kinds as Right goes through them, their faces, and its card game.")]
    out.append("\n[kinds]\n")
    kinds = []
    while True:
        [picture] = app.play("t" + "R" * len(kinds) + "?")
        kind = text(picture, "Right: (.*)")
        if kind in kinds:
            assert kind == kinds[0]
            break
        kinds.append(kind)
        out.append(f"kind: {kind}, OK says {text(picture, 'OK: (.*)')}\n")

    for at, kind in enumerate(kinds):
        if kind.startswith("d"):
            rolls = [result(app.play("R" * at + "O?", [number])[0]) for number in range(120)]
            faces = rolls.index(rolls[0], 1)
            assert rolls == [str(number % faces + 1) for number in range(120)]
            out.append(f"\n[{kind}]\nlowest: {rolls[0]}\nhighest: {rolls[faces - 1]}\n")
            six = result(app.play("R" * at + "LLLLL" + "O?", [faces - 1] * 6)[0])
            out.append(f"six of the highest: {six}\n")

    war = "R" * kinds.index("WAR") + "O?"
    # The first number is not used, the second one is the first card, and the third is the other among those left.
    # The app spoils the name of the first card, so each name is taken from where it is the other one.
    draw = functools.cache(lambda one, other: result(app.play(war, [0, one, other])[0]).split())
    names = [draw(51, other)[2] for other in range(51)] + [draw(0, 50)[2]]
    assert len(set(names)) == 52
    out.append(f"\n[cards]\nlowest to highest: {' '.join(names)}\n")
    for one, name in enumerate(names):
        signs = [draw(one, other - (other > one))[1] if other != one else "-" for other in range(52)]
        out.append(f"\n[{name}]\nagainst each: {''.join(signs)}\n")
    (folder / "multi-dice.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory() as place:
        record_slotmachine(App(apps / "slots", place), folder)
        record_multi_dice(App(apps / "multi_dice", place), folder)
