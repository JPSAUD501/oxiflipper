#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what Momentum's 4 in a Row and Game 15 do, which ours are compared with.

    python3 tools/codes/puzzles.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. The authors of the two gave no license, so nothing of their source is here: puzzles.c runs each app whole, with
a pretend firmware, and these are its answers to our keys and files.
"""

import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# {what}
# Made by tools/codes/puzzles.py, from Momentum-Apps 85b0cdb. tools/codes/puzzles.c says how to read them.
"""


def build(place, folder):
    entry = re.search(r'entry_point="(\w+)"', (folder / "application.fam").read_text())[1]
    # The one that the others need comes first, and the one with the entry last.
    sources = sorted(folder.glob("*.[ch]"), key=lambda path: (path.suffix != ".h", path.stem == folder.name))
    lines = [line for path in sources for line in path.read_text().splitlines()]
    text = "\n".join(line for line in lines if not re.match(r"#(include|pragma)", line))
    # A text of one digit needs two letters. The room that 4 in a Row has for one writes over what is beside it.
    text = text.replace("[1];", "[12];")
    (Path(place) / "app.c").write_text(text)
    program = Path(place) / "program"
    here = Path(__file__).with_name("puzzles.c")
    # An enum takes as little room as it can, as on the chip, and so the file is the same.
    options = ["-std=gnu11", "-O1", "-w", "-fshort-enums", f"-I{place}", f"-DENTRY={entry}"]
    subprocess.run(["gcc", *options, here, "-o", program], check=True)

    def ask(keys, file=None, numbers=None):
        """A file of no bytes is there, and None is not."""
        words = ["-" if file is None else file or "0", numbers or "-", keys]
        answer = subprocess.run([program, *words], capture_output=True, check=True, text=True).stdout
        return [word.split("=", 1) for word in answer.split()]

    return ask


def case(name, fields):
    return f"\n[{name}]\n" + "".join(f"{key}: {value}\n" for key, value in fields)


def lines_of_four():
    for y in range(6):
        for x in range(7):
            for across, down in [(1, 0), (0, 1), (1, 1), (1, -1)]:
                cells = [(x + across * i, y + down * i) for i in range(4)]
                if all(0 <= x < 7 and 0 <= y < 6 for x, y in cells):
                    yield frozenset(cells)


def keys_of(columns):
    keys, at = "", 3
    for column in columns:
        keys += (">" if column > at else "<") * abs(column - at) + "o"
        at = column
    return keys


def random_game(chance, lines):
    """Columns of a game that goes on until four are in a row or no place is left, and the lines that ended it."""
    placed, heights, columns = [set(), set()], [0] * 7, []
    while len(columns) < 42:
        column = chance.choice([x for x in range(7) if heights[x] < 6])
        mine = placed[len(columns) % 2]
        cell = (column, 5 - heights[column])
        mine.add(cell)
        heights[column] += 1
        columns.append(column)
        ended = [line for line in lines if cell in line and line <= mine]
        if ended:
            return columns, ended
    return columns, []


def record_four(apps, folder):
    chance = random.Random(4)
    lines = list(lines_of_four())
    shortest, draws, full = {}, [], []
    for _ in range(60000):
        columns, ended = random_game(chance, lines)
        if len(ended) == 1 and len(columns) < len(shortest.get(ended[0], range(99))):
            shortest[ended[0]] = columns
        if not ended:
            draws.append(columns)
        elif len(columns) == 42:
            full.append(columns)
    assert len(shortest) == len(lines) == 69

    cases = []
    for line in sorted(shortest, key=sorted):
        cells = " ".join(f"{x + 1}-{y + 1}" for x, y in sorted(line))
        cases.append((f"line {cells}", keys_of(shortest[line])))
    cases += [(f"draw {at}", keys_of(columns)) for at, columns in enumerate(draws[:4])]
    cases += [(f"won with the last one {at}", keys_of(columns)) for at, columns in enumerate(full[:4])]
    cases += [
        ("nothing pressed", "b"),
        ("up and down do nothing", "^v^vo^v"),
        ("the marker stops at the left", "<<<<<<o"),
        ("the marker stops at the right", ">>>>>>o"),
        ("a held arrow moves once", ">+o<+<+o"),
        ("a held OK drops one", "o+o+"),
        ("a held OK that wins", keys_of([0, 1, 0, 1, 0, 1, 0]) + "+"),
        ("a full column takes no more, and the turn stays", "oooooooo>o"),
        ("Back in the middle of a game", "o>ob"),
    ]
    for at in range(12):
        cases.append((f"any keys {at}", "".join(chance.choices("<>o^v", [5, 5, 6, 1, 1], k=90))))
    # A new game starts with X and with the marker in the middle, whoever won, and the score goes on past nine.
    for at in range(3):
        games = [*chance.sample(list(shortest.values()), 24), draws[4 + at]]
        chance.shuffle(games)
        cases.append((f"many games {at}", "".join(map(keys_of, games)) + "o>o"))

    out = [COMMENT.format(what="Games of 4 in a Row, from the first key to the last.")]
    with tempfile.TemporaryDirectory() as place:
        ask = build(place, apps / "4inrow")
        for name, keys in cases:
            answer = [field for field in ask(keys) if field[0] not in ("random", "closed")]
            out.append(case(name, [("keys", keys), *answer]))
    (folder / "4inrow.golden").write_text("".join(out))


SOLVED = [*range(1, 16), 0]
# From the gap to the tile that goes there.
ARROWS = {"^": 4, "v": -4, "<": 1, ">": -1}


def saved(board, best=0, scene=0, moves=0, clock=0):
    numbers = [(best, 2), (scene, 1), (0, 1), (moves, 2), (0, 2), (clock, 4), *((cell, 1) for cell in board)]
    return b"".join(number.to_bytes(size, "little") for number, size in numbers).hex()


def slid(board, arrow):
    """The board after an arrow, or None when nothing can go that way."""
    gap = board.index(0)
    tile = gap + ARROWS[arrow]
    if not 0 <= tile < 16 or (arrow in "<>" and tile // 4 != gap // 4):
        return None
    board = board[:]
    board[gap], board[tile] = board[tile], 0
    return board


def walk(chance, count):
    """A board some moves away from the end, and the arrows that solve it."""
    back = dict(zip("^v<>", "v^><"))
    board, arrows = SOLVED, ""
    while len(arrows) < count:
        arrow = chance.choice("^v<>")
        after = slid(board, arrow)
        if after and after != SOLVED and not arrows.startswith(arrow):
            board, arrows = after, back[arrow] + arrows
    return board, arrows


def numbers_for(board):
    """The random numbers with which the app comes to a board: from the last place on, which of those before it to take."""
    cells, numbers = SOLVED[:], ""
    for place in range(15, 0, -1):
        taken = cells.index(board[place])
        cells[taken], cells[place] = cells[place], cells[taken]
        numbers += f"{taken:02}"
    return numbers


def deals(ask, chance):
    boards = [SOLVED, [*range(1, 14), 15, 14, 0]]
    for gap in range(16):
        tiles = chance.sample(range(1, 16), 15)
        boards.append([*tiles[:gap], 0, *tiles[gap:]])
        tiles[0], tiles[1] = tiles[1], tiles[0]
        boards.append([*tiles[:gap], 0, *tiles[gap:]])
    for at, board in enumerate(boards):
        # Without a file it deals twice, 15 numbers each time, and what it cannot use is shuffled on with more of them.
        answer = dict(ask("b", numbers=numbers_for(board)))
        is_dealt = answer["random"] == "30"
        assert not is_dealt or answer["saved"] == saved(board), (board, answer)
        yield case(f"deal {at}", [("board", " ".join(map(str, board))), ("dealt", int(is_dealt))])


def games(chance):
    """The name of each game, its keys, the file that is there, and the board that a new game deals."""
    move = "....."
    for at, (count, best) in enumerate([(1, 0), (3, 0), (8, 9), (8, 8), (8, 7), (30, 0), (60, 1000), (90, 65535)]):
        board, arrows = walk(chance, count)
        keys = "".join(arrow + move for arrow in arrows)
        yield f"solved {at}, in {count} with a best of {best}", keys + "b", saved(board, best), None
    board, arrows = walk(chance, 12)
    keys = move.join(arrows)
    yield "solved with moves and time from before", keys + move + "b", saved(board, 40, 0, 20, 1234), None
    yield "Back while the last one slides", keys + "....b", saved(board, 40), None

    middle = [1, 2, 3, 4, 5, 0, 6, 8, 9, 10, 7, 12, 13, 14, 11, 15]
    file = saved(middle, 50, 0, 7, 400)
    dealt = [5, 1, 2, 3, 9, 6, 7, 4, 13, 10, 11, 8, 14, 15, 12, 0]
    for name, keys in [
        ("only opened", "b"),
        ("two seconds", "." * 40 + "b"),
        ("up", "^.....b"),
        ("down", "v.....b"),
        ("left", "<.....b"),
        ("right", ">.....b"),
        ("a held arrow moves once", "<+....................b"),
        ("Back in the middle of a slide", "<...b"),
        ("one tick short", "<....b"),
        ("two at once go last first", "<^..........b"),
        ("three at once go last first", "<v^...............b"),
        ("two while one slides go last first", "<..^>.............b"),
        ("down until nothing is there", "v.....v.....v.....b"),
        ("one that cannot go drops those that wait", "^.....^.....^<v^.....>....................b"),
        ("seventeen at once", "<" + "^v" * 8 + "." * 100 + "b"),
        ("paused in the middle of a slide", "<..o....................o.......b"),
        ("the clock stands still in the menu", "." * 20 + "o" + "." * 60 + "o" + "." * 20 + "b"),
        ("Back leaves the menu and is not felt", "o..b....................b"),
        ("Up and Down both go to the other row", "ov.^.o...b"),
        ("Left and Right do nothing in the menu", "o<.>.o...b"),
        ("a new game from the menu", "<.....ov.o.b"),
        ("a new game from the menu upwards", "o^.o.b"),
        ("the row is remembered after Back", "ov.b.o.o.b"),
        ("the row is the first after a new game", "ov.o.o.o.b"),
        ("a new game while one slides", "<..ov.o......b"),
        ("those that wait are dropped by the menu", "<v^o.o............b"),
        ("an arrow with OK in the menu moves a tile", "o<o............b"),
    ]:
        yield name, keys, file, dealt

    last = saved([*range(1, 15), 0, 15], 5)
    for name, keys in [
        ("OK after the win", "<.....o.b"),
        ("an arrow after the win", "<.....^.b"),
        ("Back after the win", "<.....b"),
        ("the clock stands still after the win", "<....." + "." * 40 + "b"),
        ("one that waits takes the win away", "<...>........b"),
    ]:
        yield name, keys, last, dealt

    yield "no file", "<.....b", None, dealt
    yield "saved after a win", ".b", saved(SOLVED, 5, 1, 1, 0), dealt
    yield "saved with the menu open", ".b", saved(middle, 50, 2, 7, 400), dealt
    yield "a state that there is not", ".b", saved(middle, 50, 200, 7, 400), dealt
    yield "solved, and not yet won", ">.....b", saved(SOLVED, 5, 0, 5, 40), dealt
    for length in [0, 1, 2, 3, 4, 12, 27]:
        yield f"only {length} bytes", ".b", file[: 2 * length], dealt
    yield "more bytes than it takes", ".b", file + "ffffffff", dealt
    yield "no gap", "<.....^.....b", saved([1] * 16, 50), dealt
    yield "two gaps", "<.....^.....b", saved([1, 0, 2, 0, *range(3, 15)], 50), dealt
    yield "a tile that there is not", "<.....b", saved([*range(1, 15), 0, 200], 50), dealt
    yield "the moves go round", "<.....>.....b", saved(middle, 0, 0, 65534, 400), dealt
    yield "the clock goes round", "...b", saved(middle, 0, 0, 1, 2**32 - 2), dealt

    for at in range(30):
        board, _ = walk(chance, 200)
        keys = "".join(chance.choices("^v<>.", [1, 1, 1, 1, 12], k=400))
        yield f"any keys {at}", keys + "b", saved(board, chance.randrange(300), 0, chance.randrange(3), 0), None


def record_fifteen(apps, folder):
    chance = random.Random(15)
    out = [COMMENT.format(what="Boards that Game 15 deals or shuffles again, and games of it. A dot is 50 ms.")]
    with tempfile.TemporaryDirectory() as place:
        ask = build(place, apps / "game15")
        out += deals(ask, chance)
        for name, keys, file, dealt in games(chance):
            answer = ask(keys, file, dealt and numbers_for(dealt))
            assert not dealt or int(dict(answer)["random"]) <= 45, "the board of a new game has to have a solution"
            fields = [("file", "none" if file is None else file or "empty")]
            fields += [("deals", " ".join(map(str, dealt)))] if dealt else []
            fields += [("keys", keys), *(field for field in answer if field[0] not in ("random", "closed"))]
            out.append(case(name, fields))
    (folder / "game15.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    record_four(apps, folder)
    record_fifteen(apps, folder)
