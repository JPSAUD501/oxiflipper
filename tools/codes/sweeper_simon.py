#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/minesweeper.golden and simon_says.golden, which our games of those names follow.

    tools/codes/sweeper_simon.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. minesweeper.c and simon_says.c run the source of the apps, and say how they are asked.

Mine Sweeper has fields, and games on some of them:

    field     the width, the height and the difficulty
    mines     each tile, row by row, with * for a mine
    solvable  whether the app takes the field when it has to be one that needs no guess
    does      "open", "around" or "flag", with the column and the row of a tile. Then what came of it, how many tiles are
              to be opened, and how many flags are left
    ends      each tile after the last of them: # is covered, F has a flag, and * is a mine that was opened

Simon Says has games. Each round is a line, and a mistake makes the same round begin again:

    round     its number, what Simon plays, what the player answers, and the lives and the best after that
"""

import itertools
import random
import re
import sys
import tempfile
from pathlib import Path

from scorched_geometry import Asked, build

COMMENT = """# {what}. tools/codes/sweeper_simon.py says what is in the lines.
# Made by it, from Momentum-Apps 85b0cdb.
"""


def function(source, name):
    """The definition, and not the declaration before it."""
    found = re.search(rf"^static [^;{{}}()]*\b{name}\([^;{{}}]*\) \{{\n.*?^\}}\n", source, re.S | re.M)
    return found[0]


def around(tile, width, height):
    x, y = tile % width, tile // width
    near = [(x + right, y + down) for right in (-1, 0, 1) for down in (-1, 0, 1)]
    return [b * width + a for a, b in near if (a, b) != (x, y) and 0 <= a < width and 0 <= b < height]


def play(game, mines, width, height, chance, is_careful):
    """Mostly what a person who knows the field would do."""
    seen, out = "#" * len(mines), []
    while True:
        covered = [at for at, tile in enumerate(seen) if tile == "#"]
        safe = [at for at in covered if mines[at] == "."]
        numbers = [at for at, tile in enumerate(seen) if tile in "12345678"]
        full = [
            at
            for at in numbers
            if sum(seen[near] == "F" for near in around(at, width, height)) >= int(seen[at])
            and any(seen[near] == "#" for near in around(at, width, height))
        ]
        to_flag = [at for at in covered if mines[at] == "*"]
        kind = chance.random()
        if full and kind < 0.4:
            what, at = "around", chance.choice(full)
        elif not is_careful and kind < 0.45:
            what, at = "flag", chance.choice([at for at, tile in enumerate(seen) if tile in "#F"])
        elif numbers and kind < 0.5:
            what, at = "around", chance.choice(numbers)
        elif to_flag and (kind < 0.75 or not safe):
            what, at = "flag", chance.choice(to_flag)
        elif safe:
            what, at = "open", chance.choice(safe)
        else:
            return out, seen
        came, left, flags, seen = game.ask(f"{what} {at % width} {at // width}").split()
        out.append(f"does: {what} {at % width} {at // width}, {came} {left} {flags}")
        if came != "on":
            return out, seen


def record_sweeper(apps, folder, place):
    source = (apps / "minesweeper/views/minesweeper_game_screen.c").read_text()
    begins, ends = source.index("typedef enum"), source.index("static MineSweeperTile board_t")
    names = [
        "setup_board",
        "bfs_tile_clear_verifier",
        "check_board_with_verifier",
        "bfs_tile_clear",
        "try_clear_surrounding_tiles",
        "handle_short_ok_input",
        "handle_long_ok_input",
        "handle_long_back_flag_input",
    ]
    board = "static MineSweeperTile board_t[MINESWEEPER_BOARD_MAX_TILES];\n"
    rules = "\n".join([source[begins:ends], board, *(function(source, name) for name in names)])
    program = build(place, "minesweeper.c", "minesweeper_rules.c", rules)
    chance = random.Random(2026)
    out = [COMMENT.format(what="Fields of Mine Sweeper, and games on them")]
    sizes = [(16, 7, 0)] * 12 + [(16, 7, 1), (16, 7, 2), (16, 16, 0), (16, 16, 1), (20, 9, 2), (17, 31, 0), (32, 32, 2)]
    # Few of them need no guess, so some more of those come after these.
    yes = 0
    for seed, (width, height, difficulty) in enumerate(itertools.chain(sizes, itertools.repeat((16, 7, 0))), 1):
        if yes == 6:
            break
        with Asked(program, *map(str, (width, height, difficulty, seed))) as game:
            mines, solvable = game.running.stdout.readline().split()
            if seed > len(sizes) and solvable == "no":
                continue
            yes += solvable == "yes"
            out.append(f"\n[field {seed}]\nfield: {width} {height} {difficulty}\nmines: {mines}\nsolvable: {solvable}\n")
            if width * height < 200:
                does, seen = play(game, mines, width, height, chance, seed % 3 == 0)
                out.append("\n".join([*does, f"ends: {seen}", ""]))
    (folder / "minesweeper.golden").write_text("".join(out))


def record_simon(apps, folder, place):
    source = (apps / "simonsays/simon_says.c").read_text()
    types = source[source.index("typedef enum game_state") : source.index("/* ============================== Sequences")]
    rules = source[source.index("void save_game(SimonData* app)") : source.index("/* ======================== Main Entry")]
    program = build(place, "simon_says.c", "simon_rules.c", types + rules)
    chance = random.Random(2026)
    out = [COMMENT.format(what="Games of Simon Says")]
    for seed in range(1, 7):
        out.append(f"\n[game {seed}]\n")
        with Asked(program, str(seed)) as game:
            shown, state = "", ["simon"]
            while "over" not in state:
                # The first round has nothing in it, so it is over at once.
                while state[0] == "simon" or state[2] == "0":
                    state = game.ask("none").split()
                    shown += state[1] if state[0] == "simon" and state[1] != "-" else ""
                number, answer = state[2], ""
                for move in shown:
                    key = move if chance.random() > 0.06 else chance.choice("udlr".replace(move, ""))
                    answer += key
                    state = game.ask(key).split()
                    if key != move:
                        break
                lives = "over" if "over" in state else state[3]
                out.append(f"round: {number} {shown} {answer}, {lives} {state[4]}\n")
                # After a mistake the first move of the next time is there at once.
                shown = shown[0] if answer != shown else ""
    (folder / "simon_says.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory() as place:
        record_sweeper(apps, folder, Path(place))
        record_simon(apps, folder, Path(place))
