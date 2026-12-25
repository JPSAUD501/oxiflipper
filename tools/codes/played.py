#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes the plays of Snake 2.0 and Pong in crates/golden/recorded/apps, which ours are compared with.

    python3 tools/codes/played.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed.

These apps have no license beside them, so nobody who writes ours opens their source. Here each one runs whole, in
played.c, and what comes out is only what it does: where things are, and when. Whoever plays is made up.
"""

import random
import re
import struct
import subprocess
import sys
import tempfile
from collections import deque
from pathlib import Path

COMMENT = """# {what}
# Made by tools/codes/played.py, from Momentum-Apps 85b0cdb.
# Times are in milliseconds from the start of the app. In `keys`, 350+R is Right going down (U D L R, O for OK, B for
# Back) and 420-R is its coming up. It is long after 300 ms, and repeats every 150 ms from then on. A play ends at `until`.
"""
FLAGS = "-std=gnu11 -O1 -w -fshort-enums -funsigned-char -fsingle-precision-constant".split()


def build(place, app, kept):
    """The app without its includes, and with 4 bytes where it keeps an address, as on a Flipper."""
    [source] = app.glob("*.c")
    begins = re.search(r'entry_point="(\w+)"', (app / "application.fam").read_text())[1]
    text = re.sub(r"^#include.*$", "", source.read_text(), flags=re.M)
    (Path(place) / "app.c").write_text(re.sub(r"FuriMutex\* (\w+);", r"FuriMutex \1;", text))
    program = Path(place) / "program"
    here = Path(__file__).with_name("played.c")
    subprocess.run(["gcc", *FLAGS, f"-DAPP={begins}", f"-DKEPT={kept}", f"-I{place}", here, "-o", program], check=True)
    return program


class Play:
    """What came of one play."""

    def __init__(self, program, read, until, keys, chance, file=None):
        self.until, self.keys = until, keys
        pressed = ",".join(f"{at}{way}{key}" for at, way, key in keys)
        question = f"{until};{'-' if file is None else file.hex()};{','.join(map(str, chance))};{pressed}\n"
        answer = subprocess.run([program], input=question, capture_output=True, text=True)
        assert answer.returncode == 0, answer.stdout[-200:]
        self.states, self.ticks, self.signals, self.files, self.texts = [], [], [], [], []
        self.closed, self.ties = None, set()
        for line in answer.stdout.splitlines():
            kind, _, rest = line.partition(" ")
            at, _, rest = rest.partition(" ")
            match kind:
                case "state":
                    self.states.append((int(at), read(bytes.fromhex(rest))))
                case "tick":
                    self.ticks.append(int(at))
                case "signal":
                    self.signals.append((int(at), rest))
                case "file":
                    self.files.append((int(at), bytes.fromhex(rest)))
                case "text":
                    self.texts.append(rest.partition(" ")[2])
                case "closed":
                    self.closed = int(at)
                case "tie":
                    self.ties.add(int(rest))
                case "end":
                    self.used = int(at)

    def after(self, time):
        """How it was once all of this moment had happened."""
        return [state for at, state in self.states if at <= time][-1]


def fields(**all):
    return "".join(f"{key}: {value}\n" for key, value in all.items() if value not in (None, ""))


def times(play, name):
    return " ".join(str(at) for at, names in play.signals if name in names)


def told(keys):
    return " ".join(f"{at}{way}{key}" for at, way, key in keys)


def cell(place):
    return f"{place[0]},{place[1]}"


def someone(chance, until, names, weights, longest):
    """The keys of somebody who presses anything, now and then two at once. Back is never held."""
    at, keys, up = 100, [], dict.fromkeys(names, 0)
    while at < until - longest - 800:
        at += chance.randrange(20, 700)
        key = chance.choices(names, weights)[0]
        if at > up[key]:
            is_held = chance.randrange(2) and key != "B"
            up[key] = at + (chance.randrange(300, longest) if is_held else chance.randrange(40, 200))
            keys += [(at, "+", key), (up[key], "-", key)]
            at = max(at, up[key] - chance.choice([0, 0, 0, 90]))
    return sorted(keys)


# Snake

WIDE, HIGH = 31, 15
SIDES = {"U": (0, -1), "R": (1, 0), "D": (0, 1), "L": (-1, 0)}
STATES = ["plays", "paused", "blocked", "over"]
# Of the types of what a key does, the last one, which Snake does not listen to.
REPEAT = 4
SNAKE = struct.Struct("<I930sHBBBBBBxxII")


class Snake:
    def __init__(self, kept):
        _, cells, self.length, goes, wants, x, y, state, self.endless, _, self.seconds = SNAKE.unpack(kept)
        self.body = [tuple(cells[at * 2 : at * 2 + 2]) for at in range(self.length)]
        self.goes, self.wants = "URDL"[goes], "URDL"[wants]
        self.fruit, self.state = (x, y), STATES[state]


def way_to(snake):
    """The keys of the shortest way to the fruit, or of any step that is free."""
    head, taken = snake.body[0], set(snake.body)
    seen, line, any_step = {head}, deque([(head, "")]), ""
    while line:
        (x, y), way = line.popleft()
        if (x, y) == snake.fruit:
            return way
        for key, (right, down) in SIDES.items():
            place = x + right, y + down
            if place not in seen | taken and 0 <= place[0] < WIDE and 0 <= place[1] < HIGH:
                seen.add(place)
                line.append((place, way + key))
                any_step = any_step or key
    return any_step


def snake_that_eats(play, chance, fruits, keys):
    """Somebody who goes for the fruit, and holds the key where the way is straight. Until when, and the keys."""
    at = keys[-1][0] if keys else 0
    while True:
        now = play(at + 1200, keys)
        at = next(tick for tick in now.ticks if tick > at)
        snake = now.after(at)
        if snake.state == "over" or snake.length - 7 >= fruits:
            return at + 1, keys
        way = way_to(snake)
        if not way:
            continue
        straight = len(way) - len(way.lstrip(way[0]))
        if way[0] != snake.goes or straight > 6:
            down = at + chance.randrange(5, 60)
            held = 310 + 125 * (straight - 5) if straight > 6 else chance.randrange(40, 130)
            keys = [*keys, (down, "+", way[0]), (down + held, "-", way[0])]
            at = down + held


def snake_file(length, goes, fruit, seconds, state=1, endless=0):
    """A snake that goes over the field row by row, as somebody who is about to win may have it."""
    way = [(x if y % 2 == 0 else WIDE - 1 - x, y) for y in range(HIGH) for x in range(WIDE)]
    body = b"".join(map(bytes, reversed(way[:length])))
    goes = "URDL".index(goes)
    return SNAKE.pack(0, body, length, goes, goes, *way[fruit], state, endless, 0, seconds)


def snake_case(name, play, file=None):
    end = play.after(play.until)
    steps, states, fruits, before = [], [], [], None
    for at, snake in play.states:
        if before and snake.body[0] != before.body[0]:
            steps.append(f"{at}:{cell(snake.body[0])}{'*' if snake.length > before.length else ''}")
        if before and snake.length > before.length and snake.fruit != before.fruit:
            fruits.append(cell(snake.fruit))
        if not before or snake.state != before.state:
            states.append(f"{at}:{snake.state}")
        before = snake
    return f"\n[{name}]\n" + fields(
        opens=file and file.hex(),
        until=play.until,
        keys=told(play.keys),
        fruits=" ".join(fruits),
        steps=" ".join(steps),
        states=" ".join(states),
        bumps=times(play, "note_ds4"),
        eats=times(play, "note_c7"),
        saves=" ".join(str(at) for at, _ in play.files),
        closed=play.closed,
        score=end.length - 7,
        endless=end.endless,
        seconds=end.seconds,
        # Who wins has one cell more than the snake, and it is whatever was there.
        body=" ".join(map(cell, end.body)) if end.length < WIDE * HIGH - 1 else None,
    )


def record_snake(apps, folder):
    chance = random.Random(2026)
    out = [COMMENT.format(what="Plays of Snake 2.0, its files, and what it says of each score.")]
    out.append("# In `steps` the head comes to a cell, with a star where it eats. `fruits` are those that chance gave.\n")
    out.append("# The clock that `seconds` come from begins on a whole second. What has nothing in it is left out.\n")
    # Pause, turn the endless mode on, and go on.
    endless = [(20, "+", "B"), (90, "-", "B"), (150, "+", "R"), (210, "-", "R"), (270, "+", "O"), (330, "-", "O")]

    with tempfile.TemporaryDirectory() as place:
        program = build(place, apps / "snake_2", SNAKE.size)
        numbers = [chance.randrange(1 << 31) for _ in range(300)]

        def play(until, keys, file=None, numbers=numbers):
            return Play(program, Snake, until, keys, numbers, file)

        plays = []
        for fruits, begins in [(12, []), (25, []), (12, endless)]:
            until, keys = snake_that_eats(play, chance, fruits, begins)
            plays.append(play(until, keys))
        for begins in [[]] * 6 + [endless] * 4:
            while True:
                keys = someone(chance, 25_000, "URDLOB", [4, 4, 4, 4, 3, 1], 900)
                one = play(25_330, begins + [(at + 330, way, key) for at, way, key in keys])
                if one.ties <= {REPEAT}:
                    break
            plays.append(one)
        # Nothing at all, and then the ways out.
        plays.append(play(6001, []))
        plays.append(play(9001, [(1103, "+", "B"), (1203, "-", "B"), (5003, "+", "O"), (5103, "-", "O")]))
        plays.append(play(9001, [(1303, "+", "B"), (2303, "-", "B")]))
        # Back at a wall, short and then held, and held again at the end.
        backs = [(6090, 6130), (6140, 6530), (7333, 7733)]
        plays.append(play(9001, endless + [(at, way, "B") for back in backs for at, way in zip(back, "+-")]))
        assert all(one.ties <= {REPEAT} for one in plays)
        out += [snake_case(f"play {at}", one) for at, one in enumerate(plays)]

        # A snake with nearly all cells, and both cells that the last fruit can take.
        for last in range(2):
            file = snake_file(462, "R", 462, 4000 + last)
            out.append(snake_case(f"win {last}", play(3001, [], file, [last, last]), file))

        # A game that was over, a file with more in it than there should be, and one that lost its last byte.
        whole = snake_file(40, "L", 100, 59, 3, 1)
        for name, file in [("over", whole), ("long", whole + b"more"), ("short", whole[:-1])]:
            out.append(snake_case(f"open {name}", play(1001, [], file), file))

        files = [file for one in plays for _, file in one.files]
        files += [snake_file(462, "R", 462, 86_399), whole]
        for at, file in enumerate(dict.fromkeys(files)):
            kept = Snake(file)
            opened = play(1, [], file).after(1)
            assert (opened.body, opened.fruit, opened.state) == (kept.body, kept.fruit, "plays")
            out.append(f"\n[file {at}]\nfile: {file.hex()}\n")
            out.append(fields(state=kept.state, endless=kept.endless, score=kept.length - 7, seconds=kept.seconds))
            out.append(fields(goes=kept.goes, wants=kept.wants, fruit=cell(kept.fruit)))
            out.append(fields(body=" ".join(map(cell, kept.body))))

        says = []
        for length in range(7, 465):
            texts = play(200, [(20, "+", "B"), (90, "-", "B")], snake_file(length, "R", 464, 0)).texts
            assert f"Score: {length - 7}" in texts
            says.append(next(text.split("%")[0].strip() for text in texts if "%" in text))
        out.append(f"\n[percents]\nsays: {' '.join(says)}\n")
    (folder / "snake.golden").write_text("".join(out))


# Pong

PONG = struct.Struct("<IBBBBHHBBBBBB")


class Pong:
    def __init__(self, kept):
        _, _, self.person, _, self.rival, *self.score, x, y, _, _, right, down = PONG.unpack(kept)
        self.ball, self.goes = (x, y), f"{['left', 'right'][right]} {['up', 'down'][down]}"


def pong_that_follows(play, until):
    """Somebody who looks at the ball five times a second and taps towards it."""
    keys = []
    for at in range(170, until - 200, 200):
        now = play(at, keys).after(at)
        off = now.ball[1] + 2 - (now.person + 4)
        if "right" in now.goes and abs(off) > 6:
            key = "U" if off < 0 else "D"
            keys = [*keys, (at, "+", key), (at + 60, "-", key)]
    return keys


def pong_case(name, play, chance):
    first, end = play.states[0][1], play.after(play.until)
    each = [play.after(at) for at in play.ticks]
    speeds = chance[2 : play.used]
    return f"\n[{name}]\n" + fields(
        until=play.until,
        keys=told(play.keys),
        begins=first.goes,
        speeds=" ".join(f"{across},{down}" for across, down in zip(speeds[::2], speeds[1::2])),
        ball=" ".join(cell(one.ball) for one in each),
        person=" ".join(str(one.person) for one in each),
        rival=" ".join(str(one.rival) for one in each),
        lights=" ".join(f"{at}:{names.split('_')[3]}" for at, names in play.signals if "only" in names),
        score=f"{end.score[0]} - {end.score[1]}",
        closed=play.closed,
    )


def record_pong(apps, folder):
    chance = random.Random(2026)
    out = [COMMENT.format(what="Plays of Pong. `ball`, `person` and `rival` have a place for each 50 ms.")]
    out.append("# The person is on the right, at x 124, and the rival on the left, at x 1. The score has the person first.\n")
    out.append("# `speeds` are those that chance gave, across and down, in the order in which the ball took them.\n")
    with tempfile.TemporaryDirectory() as place:
        program = build(place, apps / "pong", PONG.size)
        for at in range(8):
            numbers = [at & 1, at >> 1 & 1] + [chance.randrange(1, 4) for _ in range(600)]

            def play(until, keys):
                return Play(program, Pong, until, keys, numbers)

            until = 40_010
            if at < 4:
                keys = pong_that_follows(play, until)
            else:
                # In the middle of a step, so that no key comes at the moment of the ball.
                keys = someone(chance, until if at < 7 else 15_000, "UD", [1, 1], 1500)
                keys = [(time // 50 * 50 + 20, way, key) for time, way, key in keys]
            if at == 7:
                keys += [(17_020, "+", "B"), (17_120, "-", "B")]
            one = play(until, keys)
            assert not one.ties
            out.append(pong_case(f"play {at}", one, numbers))
    (folder / "pong.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    record_snake(apps, folder)
    record_pong(apps, folder)
