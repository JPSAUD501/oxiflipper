#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/jetpack.golden, which our Jetpack Joyride is compared with.

    tools/codes/jetpack.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. The authors of the app gave no license, so nothing of it is here. This plays it from outside, with flipper.c in
the place of the device, and knows only what a person sees: the pictures, by the names of their files, and the words.

What is recorded, always counted in ticks, of which the app asks for 25 in a second:

    chances   every distance at which the app may send a rocket, up to 6000
    keys      OK is up for so many ticks, then down for so many, then up again, and so on, from the first tick
    heights   where the top of the flyer is after each tick
    came      what came in from the right, with the tick after which it is seen for the first time: "48 wave 4 11" are
              coins in that shape, moved down by 4 and right by 11, "256 rocket 33" has its top, "31 scientist 0.5" is
              how far that one goes to the left in each tick, and "64 vent" and "128 door" are only there to be seen.
              A scientist that came in the last two ticks is missing, because nobody could see its pace yet
    coins     each tick in which coins were picked up, and how many there are then: "81:2"
    knocked   the ticks in which a scientist was knocked over, but for the last one, which nobody sees
    seen      the picture of the last tick before the end, without the flyer and the pillars. A rocket that is not on
              the display yet is "alert", with the place of its mark
    over      the tick in which it ended
    says      the words at the end
    before    the file that is there as the app opens, "none" when there is no file and "empty" when nothing is in it.
              What is kept is `after`, once the game ended
"""

import collections
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

COINS = {9: "square", 8: "wave", 5: "slope"}
COMMENT = """# Jetpack Joyride, played from outside. tools/codes/jetpack.py says what is in the lines.
# Made by it, from Momentum-Apps 85b0cdb.
"""


def build(app, place):
    """The app and what stands in for the firmware, as one program. The names of its pictures are those of the files."""
    about = (app / "application.fam").read_text()
    entry, symbol = (re.search(rf'{key}="(\w+)"', about)[1] for key in ("entry_point", "fap_icon_assets_symbol"))
    pictures = [f"I_{one.stem}" for one in sorted((app / "assets").glob("*.png"))]
    pictures += [f"A_{one.name}" for one in sorted((app / "assets").iterdir()) if one.is_dir()]
    icons = "".join(f'static const Icon {name} = {{"{name[2:]}"}};\n' for name in pictures)
    (place / f"{symbol}_icons.h").write_text(f'#pragma once\n#include "flipper.h"\n{icons}')
    for header in ("furi.h", "gui/gui.h", "gui/icon_animation.h", "input/input.h", "storage/storage.h"):
        (place / header).parent.mkdir(exist_ok=True)
        (place / header).write_text('#include "flipper.h"\n')
    here = Path(__file__).parent
    program = place / "program"
    options = ["-std=gnu11", "-O1", "-w", "-fsingle-precision-constant", f"-DENTRY={entry}", f"-I{here}", f"-I{place}"]
    subprocess.run(["gcc", *options, here / "flipper.c", *sorted(app.rglob("*.c")), "-o", program], check=True)
    return program


class App:
    """The app while it runs. Each thing that happens has a picture as its answer: a list of lists of words."""

    def __init__(self, program, seed, file="none", *more):
        command = [program, str(seed), file, *more]
        self.running = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.first = self.answer()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.running.stdin.close()
        self.running.stdout.close()
        self.running.wait()

    def answer(self):
        return [part.split(" ") for part in self.running.stdout.readline().strip().split(";") if part]

    def say(self, what):
        self.running.stdin.write(f"{what}\n")
        self.running.stdin.flush()
        return self.answer()


def places(picture, *names):
    return [(int(part[1]), int(part[2])) for part in picture if part[0] in names]


def words(picture):
    return [" ".join(part[3:]) for part in picture if part[0] == "text"]


def is_over(picture):
    return not places(picture, "barry")


def coins_of(picture):
    return next(int(text[1:]) for text in words(picture) if text.startswith("$"))


def saved_of(picture):
    return next((part[1] for part in picture if part[0] == "saves"), None)


class Scientists:
    """Who is who among the scientists, from their pictures. They are always drawn in the same order, and only one that
    has just come is at 127."""

    def __init__(self):
        self.all = []

    def look(self, tick, picture):
        """Those whose pace is known since this tick, as (when it came, pace), and how many were knocked over."""
        drawn = [
            (int(part[1]), part[0] == "dead_scientist", part[0] == "scientist_right")
            for part in picture
            if part[0] in ("scientist_left", "scientist_right", "dead_scientist")
        ]
        for one in self.all:
            if one["pace"]:
                one["pace"] = 0.5 if one["x"] < 64 else one["pace"]
                one["x"] -= 1 if one["is_down"] else one["pace"]
        self.all = [one for one in self.all if one["x"] > (-14 if one["is_down"] else -9)]
        for at, (x, _, _) in enumerate(drawn):
            if x == 127:
                self.all.insert(at, {"came": tick, "pace": None, "x": 127, "is_down": False})
        known, knocked = [], 0
        for one, (x, is_down, is_right) in zip(self.all, drawn, strict=True):
            if one["pace"] is None and tick == one["came"] + 2:
                one["pace"], one["x"] = (127 - x) / 2, x
                known.append((one["came"], one["pace"]))
            if is_down and not one["is_down"]:
                # It falls before it moves, so it has already gone at the pace of the ground.
                one["x"] += one["pace"] - 1
                knocked += 1
            assert one["pace"] is None or int(one["x"]) == x, (tick, one, x)
            assert one["pace"] is None or is_down or is_right == (one["pace"] <= 1), (tick, one)
            one["is_down"] = is_down
        return known, knocked


def play(app, press, most):
    """Plays until the end, or for so many ticks. `press` gets the picture and says if OK is down in the next tick."""
    keys, came, coins, knocked, heights = [0], [], [], [], []
    scientists, rockets, before, picture, total, is_down = Scientists(), [], collections.Counter(), app.first, 0, False
    for tick in range(1, most + 1):
        if press(tick, picture) != is_down:
            is_down = not is_down
            app.say("ok press" if is_down else "ok release")
            keys.append(0)
        keys[-1] += 1
        last, picture = picture, app.say("tick")

        now = coins_of(picture)
        if now != total:
            coins.append(f"{tick}:{now}")
            total = now
        if is_over(picture):
            seen = [
                " ".join(part)
                for part in last
                if part[0] not in ("barry", "pillar", "box", "line", "text") and not part[0].endswith("_infill")
            ]
            return {
                "keys": keys, "came": came, "coins": coins, "knocked": knocked, "heights": heights, "over": tick,
                "seen": seen, "says": words(picture), "saved": saved_of(picture),
            }  # fmt: skip
        heights.append(places(picture, "barry")[0][1])

        coins_now = collections.Counter(places(picture, "coin"))
        new = list((coins_now - collections.Counter({(x - 1, y): count for (x, y), count in before.items()})).elements())
        before = coins_now
        if new:
            left, top = min(x for x, _ in new), min(y for _, y in new)
            came.append((tick, f"{COINS[len(new)]} {top} {left - 127}"))
        came += [(tick, "vent") for x, _ in places(picture, "air_vent") if x == 160]
        came += [(tick, "door") for x, _ in places(picture, "door") if x == 151]
        waiting = collections.Counter(y for when, y in rockets if tick - when < 64)
        for y in (collections.Counter(y for _, y in places(picture, "alert")) - waiting).elements():
            rockets.append((tick, y))
            came.append((tick, f"rocket {y}"))
        known, down = scientists.look(tick, picture)
        came += [(when, f"scientist {pace:g}") for when, pace in known]
        knocked += [tick] * down
    return {"keys": keys, "heights": heights}


def pilot():
    """Someone who flies well: away from the rockets that are near, and else to the coins."""
    heights = [32, 32]

    def press(_, picture):
        height = places(picture, "barry")[0][1] if places(picture, "barry") else 32
        heights.append(height)
        speed = height - heights[-2]
        rockets = [(x, y) for x, y in places(picture, "missile") if 24 < x < 110]
        coins = [(x, y) for x, y in places(picture, "coin") if 30 < x < 75]

        def cost(top):
            danger = sum(1000 / x for x, y in rockets if y - 18 <= top <= y + 15)
            coin = min((abs(top + 4 - y) + (x - 30) / 4 for x, y in coins), default=abs(top - 24) / 4)
            return danger * 100 + coin + abs(top - height) / 8

        aim = min(range(2, 48), key=cost)
        return height + speed * 5 > aim

    return press


def by_chance(seed, up, down):
    chance = random.Random(seed)
    state = [False, 0]

    def press(_, __):
        if state[1] == 0:
            state[0] = not state[0]
            state[1] = chance.randint(1, up if state[0] else down)
        state[1] -= 1
        return state[0]

    return press


def chances(program):
    """With numbers that are only 0 or 1 the rockets fly over who stays on the floor, so it never ends."""
    found = set()
    for seed in range(1, 25):
        with App(program, seed, "none", "bits") as app:
            waiting = []
            for tick in range(1, 6001):
                waiting = [when for when in waiting if tick - when < 64]
                if len(places(app.say("tick"), "alert")) > len(waiting):
                    waiting.append(tick)
                    found.add(tick)
    return sorted(found)


def record(program, folder):
    out = [COMMENT]

    def case(name, **fields):
        out.append(f"\n[{name}]\n" + "".join(f"{key}: {value}\n" for key, value in fields.items() if value != ""))

    def told(game):
        """A game as fields."""
        came = [f"{when} {what}" for when, what in sorted(game["came"], key=lambda one: one[0])]
        fields = {"keys": game["keys"], "coins": game["coins"], "knocked": game["knocked"]}
        fields = {key: " ".join(map(str, value)) for key, value in fields.items()}
        return fields | {"came": ", ".join(came), "seen": ", ".join(game["seen"]), "over": game["over"]}

    case("rockets", chances=" ".join(map(str, chances(program))))

    ways = {
        "never": lambda *_: False,
        "always": lambda *_: True,
        "short": by_chance(1, 3, 4),
        "middle": by_chance(2, 9, 11),
        "long": by_chance(3, 30, 25),
    }
    for name, press in ways.items():
        with App(program, 1) as app:
            flight = play(app, press, 250)
        case(f"flight {name}", keys=" ".join(map(str, flight["keys"])), heights=" ".join(map(str, flight["heights"])))

    for seed in range(1, 13):
        with App(program, seed) as app:
            game = play(app, pilot() if seed % 3 else by_chance(seed, 12, 14), 20000)
        case(f"game {seed}", **told(game), says=" | ".join(game["says"]))

    for name, file in {
        "none": "none",
        "empty": "",
        "short": "e8030000070000",
        "whole": "e803000007000000",
        "better": "2823000007000000",
        "longer": "e80300000700000099",
        "below zero": "ffffffff00000000",
    }.items():
        with App(program, 5, file) as app:
            game = play(app, by_chance(5, 12, 14), 20000)
        case(f"file {name}", before=file or "empty", after=game["saved"], says=" | ".join(game["says"]))
    (folder / "jetpack.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory() as place:
        record(build(apps / "jetpack_joyride", Path(place)), folder)
