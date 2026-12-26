#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our Reversi, Tic Tac Toe, 2048, Game of Life and Umpire Indicator are compared with.

    python3 tools/codes/boards.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and it takes
a gcc that also builds for 32 bits. The part of each app that has its rules is compiled without the firmware and asked.
"""

import random
import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# {what}
# Made by tools/codes/boards.py, from Momentum-Apps 85b0cdb. tools/codes/{source} says what is in the lines.
"""
# They are empty. What the rules want from them is in firmware.h.
HEADERS = ["furi.h", "gui/gui.h", "gui/view.h", "input/input.h", "storage/storage.h", "dolphin/dolphin.h"]


def ask(source, theirs, parts, questions):
    """Builds the program with these parts of the app, each up to the function that is named, and gives it the lines."""
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        for header in HEADERS:
            (place / header).parent.mkdir(exist_ok=True)
            (place / header).touch()
        for name, (file, end) in parts.items():
            text = (theirs / file).read_text()
            (place / name).write_text(text[: text.index(end)] if end else text)
        here = Path(__file__).with_name(source)
        folders = [f"-I{here.parent}", f"-I{place}", f"-I{theirs}"]
        flags = ["-std=gnu11", "-O1", "-w", "-m32", "-fshort-enums"]
        subprocess.run(["gcc", *flags, *folders, here, "-o", place / "program"], check=True)
        text = "".join(f"{question}\n" for question in questions)
        answer = subprocess.run([place / "program"], input=text, capture_output=True, check=True, text=True).stdout
    return [line.split() for line in answer.splitlines()]


def write(folder, name, what, source, cases):
    out = [COMMENT.format(what=what, source=source)]
    for case, fields in cases:
        out.append(f"\n[{case}]\n" + "".join(f"{key}: {value}\n" for key, value in fields))
    (folder / f"{name}.golden").write_text("".join(out))


def record_reversi(apps, folder):
    parts = {"reversi_rules.c": ("reversi.c", None), "reversi_app.c": ("game_reversi.c", "bool handle_key_game")}
    seeds = range(1, 61)
    cases = []
    for seed, answer in zip(seeds, ask("reversi.c", apps / "reversi", parts, seeds), strict=True):
        *moves, _, board, file, end = answer
        cases.append((f"game {seed}", [("moves", " ".join(moves)), ("board", board), ("file", file), ("end", end)]))
    write(folder, "reversi", "Games of Reversi against the computer.", "reversi.c", cases)


def record_tictactoe(apps, folder):
    chance = random.Random(2026)
    games = ["".join(chance.choices("012345678", k=60)) for _ in range(40)]
    parts = {"tictactoe_rules.c": ("tictactoe_game.c", "int32_t tictactoe_game_app")}
    answers = ask("tictactoe.c", apps / "tictactoe", parts, games)
    cases = [
        (f"game {at}", [("squares", squares), ("states", " ".join(answer))])
        for at, (squares, answer) in enumerate(zip(games, answers, strict=True))
    ]
    write(folder, "tictactoe", "Rounds of Tic Tac Toe, one after the other.", "tictactoe.c", cases)


def record_2048(apps, folder):
    chance = random.Random(2048)
    boards = []
    for at in range(240):
        # From nearly empty to full, some with few numbers, so that many are equal, and some with large ones.
        tiles = "0" * (at % 12) + ["12", "1234", "123456789abc", "bcde"][at % 4] * (1 + at % 3)
        boards.append("".join(chance.choices(tiles, k=16)))
    # Full, with nothing to join, or only the last two.
    boards += ["1212212112122121", "1234234134124123", "123456789abcdef1", "1212212112122122"]
    parts = {"game_2048_rules.c": ("game_2048.c", "int32_t game_2048_app")}
    file = ("0123456789abcdef", 123456, 789, 3932100)
    *answers, (saved,) = ask("game_2048.c", apps / "2048", parts, [*boards, "file {} {} {} {}".format(*file)])
    ways = ["left", "right", "up", "down", "over"]
    cases = [
        (f"board {at}", [("board", board), *zip(ways, answer, strict=True)])
        for at, (board, answer) in enumerate(zip(boards, answers, strict=True))
    ]
    fields = zip(["board", "score", "moves", "best", "bytes"], [*file, saved], strict=True)
    cases.append(("file", list(fields)))
    write(folder, "2048", "Boards of 2048, and what each key makes of them.", "game_2048.c", cases)


def record_life(apps, folder):
    chance = random.Random(1970)
    questions = []

    def add(generations, columns, rows, one_in):
        cells = [sum(1 << x for x in columns if y in rows and chance.randrange(one_in) == 0) for y in range(64)]
        questions.append((generations, " ".join(f"{row:032x}" for row in cells)))

    # Momentum never counts what is in the first row and the first column. So nothing starts there, and a full field can
    # only be compared for one generation. What is far from them goes on for longer.
    for one_in in [2, 3, 8]:
        add(1, range(1, 128), range(1, 64), one_in)
    add(20, range(40, 128), range(30, 64), 3)
    add(150, range(56, 72), range(28, 36), 2)
    parts = {"life_rules.c": ("game_of_life.c", "static void input_callback")}
    lines = [f"{generations} {rows}" for generations, rows in questions]
    answers = ask("life.c", apps / "game_of_life", parts, lines)
    cases = [
        (f"field {at}", [("generations", generations), ("start", rows), ("then", " ".join(answer))])
        for at, ((generations, rows), answer) in enumerate(zip(questions, answers, strict=True))
    ]
    write(folder, "life", "Fields of the Game of Life.", "life.c", cases)


def record_umpire(apps, folder):
    counts = [f"{balls}{strikes}{outs}" for balls in range(4) for strikes in range(3) for outs in range(3)]
    parts = {"umpire_rules.c": ("umpire_indicator.c", "int32_t umpire_indicator_app")}
    answers = ask("umpire.c", apps / "umpire_indicator", parts, counts)
    keys = ["ball", "strike", "out", "clear"]
    cases = [(count, list(zip(keys, answer, strict=True))) for count, answer in zip(counts, answers, strict=True)]
    write(folder, "umpire", "Every count of balls, strikes and outs, and what each key makes of it.", "umpire.c", cases)


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    for record in [record_reversi, record_tictactoe, record_2048, record_life, record_umpire]:
        record(apps, folder)
