#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/pinball0.golden, which our pinball is compared with.

    python3 tools/codes/pinball0.py MOMENTUM_APPS MOMENTUM crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and MOMENTUM
what scripts/reference.sh brings, for its reader of settings. It needs g++ with its 32-bit libraries (g++-multilib):
in 64 bits the app reads a damaged table in another way. CXXFLAGS and LDFLAGS are added, when those lie elsewhere.

The app has no license, so whoever writes ours does not look into it, and nothing of it is here. It runs whole, with
handheld.cxx in the place of the firmware: a table, keys and time go in, and what it draws, plays and saves comes out. The
tables are ours, each made to show one rule. It is built twice, and no answer may depend on how.
"""

import json
import os
import shlex
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
ANSWERED = """furi.h gui/gui.h gui/canvas.h input/input.h dolphin/dolphin.h storage/storage.h core/check.h
core/common_defines.h notification/notification.h notification/notification_messages.h toolbox/args.h
toolbox/dir_walk.h toolbox/path.h""".split()
SETTINGS = "/data/.pinball0.conf"
SAVED = "Filetype: Pinball0 Settings File\nVersion: 1\nSound: 1\nLED: 1\nVibrate: 1\nDebug: 0\n"
COMMENT = """# Pinball0, run whole. tools/codes/pinball0.py made this from Momentum-Apps 85b0cdb, with tables of ours.
# `do` is what happens, one after the other: a key says one thing in a turn, and `wait N` is N turns with no key. The turn
# in which the table opens is 0. A turn takes 34 ms, but the one after a lost ball, which is longer by the 600 ms of its
# sound. `balls` has the middle of each ball after a turn, ten to a dot, and `tip` the dot where the flipper ends. `score`
# is there when it changes, and `signals` when there is one. `opens` says whether a file gives a game.
"""


def build(place, apps, momentum, flags):
    place.mkdir()
    for name in ANSWERED:
        path = place / "empty" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.touch()
    app = apps / "pinball0"
    icons = "".join(f'static const Icon I_{icon.stem} = {{"{icon.stem}"}};\n' for icon in app.glob("images/*.png"))
    (place / "empty/pinball0_icons.h").write_text(icons)
    lib = momentum / "lib"
    settings = ["flipper_format/flipper_format.c", "flipper_format/flipper_format_stream.c", "toolbox/hex.c"]
    settings += ["toolbox/strint.c", "toolbox/stream/stream.c", "toolbox/stream/string_stream.c"]
    options = "-m32 -msse2 -mfpmath=sse -funsigned-char -fshort-enums -fsingle-precision-constant -fno-math-errno".split()
    options += ["-fno-builtin-roundf", "-w", *flags, f"-I{place / 'empty'}", f"-I{app}", f"-I{lib}"]
    options += ["-include", HERE / "handheld.h", *shlex.split(os.environ.get("CXXFLAGS", ""))]
    objects = []
    sources = [HERE / "handheld.cxx", *sorted(app.glob("*.cxx")), app / "nxjson/nxjson.c", *(lib / s for s in settings)]
    for source in sources:
        objects.append(place / f"{source.stem}.o")
        compiler = ["gcc", "-std=gnu2x"] if source.suffix == ".c" else ["g++", "-std=gnu++20", "-DAPP=pinball0_app"]
        subprocess.run([*compiler, *options, "-c", source, "-o", objects[-1]], check=True)
    program = place / "program"
    link = ["g++", "-m32", *shlex.split(os.environ.get("LDFLAGS", "")), *objects, "-Wl,--wrap=roundf", "-o", program]
    subprocess.run(link, check=True)
    return program


def quote(text):
    plain = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\r", "\\x0D")
    assert plain.isascii()
    return f'"{plain}"'


def ball(x, y, *velocity):
    return {"position": [x, y], **({"velocity": list(velocity)} if velocity else {})}


class Player:
    def __init__(self, programs):
        self.programs = programs
        self.cases = []

    def run(self, files, steps):
        """What the app answers, as (turn, what, the rest), and whether it crashed."""
        text = "\n".join([f"file {path} {quote(text)}" for path, text in files.items()] + steps) + "\n"
        one, two = (subprocess.run([p], input=text, capture_output=True, text=True) for p in self.programs)
        assert (one.stdout, one.returncode) == (two.stdout, two.returncode), f"it depends on how it was built:\n{text}"
        answers = [(line.split(" ", 2) + [""])[:3] for line in one.stdout.splitlines()]
        return [(int(turn), what, rest) for turn, what, rest in answers], one.returncode < 0

    def write(self, name, **fields):
        self.cases.append(f"\n[{name}]\n" + "".join(f"{key}: {value}\n" for key, value in fields.items()))

    def game(self, name, steps, settings=None, tips=False, **parts):
        """Opens a table with these parts, does the steps, and writes down what came of it."""
        table = json.dumps({"score": {"display": True}, **parts})
        files = {"/assets/tables/01_T.json": table, **({SETTINGS: settings} if settings else {})}
        asked = ["press ok", *steps.split(", ")]
        if tips:
            asked = [one for step in asked for one in (["picture", "wait 1"] * int(step[5:]) if "wait" in step else [step])]
        answers, is_broken = self.run(files, asked)
        assert not is_broken, table
        radii = {one.get("radius", 20) for one in parts["balls"]}
        balls, score, signals, tip = [], [], [], {}
        for turn, what, rest in answers:
            turn -= 1
            if turn < 0:
                continue
            if what == "at":
                numbers = [float(number) * 10 for number in rest.split()]
                discs = zip(numbers[::3], numbers[1::3], numbers[2::3])
                # The disc inside a bumper that was hit is drawn as a ball is, but larger than any ball of these tables.
                places = [f"{x:.2f} {y:.2f}" for x, y, radius in discs if round(radius) in radii]
                balls.append(" ".join([str(turn), *places]))
            elif what == "number":
                score.append(f"{turn} {rest}")
            elif what in ("signal", "waits-for"):
                signals.append(f"{turn} {rest}")
            elif what == "drawn" and rest.startswith("disc"):
                tip[turn] = " ".join(rest.split()[1:3])
        fields = {"do": steps}
        if tips:
            fields["tip"] = " | ".join(f"{turn} {place}" for turn, place in tip.items())
        else:
            fields["balls"] = " | ".join(balls)
        fields |= {"score": " | ".join(score), "signals": " | ".join(signals)}
        settings = {"settings": quote(settings)} if settings else {}
        self.write(name, table=quote(table), **settings, **{key: value for key, value in fields.items() if value})


def record_games(player):
    game = player.game
    floor = {"start": [0, 1000], "end": [630, 1000]}

    game("falls", "press ok, wait 75, press ok, wait 5", balls=[ball(300, 100)])
    game("is thrown", "press ok, wait 60", balls=[ball(100, 1000, 6.0, -12.0)])

    game("bumped", "press ok, wait 30, press up, wait 8, release up, wait 10", balls=[ball(300, 300)])
    game("bumped too soon", "press ok, wait 5, press up, wait 8, release up, wait 10", balls=[ball(300, 300)])
    bumps = "press up, wait 2, release up, wait 32, "
    tilt = f"press ok, wait 30, {bumps * 2}press up, release up, press left, wait 60, press ok, press left, wait 5"
    edge = {"start": [0, 1000], "end": [500, 1100]}
    under = {"position": [300, 1300], "side": "LEFT"}
    game("tilted", tilt, balls=[ball(30, 600)], rails=[edge, {**edge, "start": [500, 1100], "end": [500, 900]}], flippers=[under])
    game("never tilted", f"press ok, wait 30, {bumps * 4}wait 1", balls=[ball(300, 960)], rails=[floor], tilt_detect=False)

    game("rail", "press ok, wait 90", balls=[ball(300, 800)], rails=[floor])
    game("rail with half a bounce", "press ok, wait 90", balls=[ball(300, 800)], rails=[{**floor, "bounce": 0.5}])
    game("rail that throws", "press ok, wait 90", balls=[ball(300, 800)], rails=[{**floor, "bounce": 1.1}])
    game("rail from behind", "press ok, wait 90", balls=[ball(300, 1100, 0.0, -6.0)], rails=[floor])
    both = {**floor, "double_sided": True}
    game("rail with two sides", "press ok, wait 30", balls=[ball(300, 1100, 0.0, -6.0)], rails=[both])
    slope = {"start": [100, 900], "end": [500, 1100]}
    game("rail that slants", "press ok, wait 70", balls=[ball(200, 700)], rails=[slope])
    game("rail at its end", "press ok, wait 60", balls=[ball(509, 900)], rails=[{**floor, "end": [500, 1000]}])

    game("bumper", "press ok, wait 60", balls=[ball(300, 800)], bumpers=[{"position": [310, 1000]}])
    big = {"position": [290, 1000], "radius": 90, "bounce": 0.1}
    game("bumper with a size", "press ok, wait 60", balls=[ball(300, 700)], bumpers=[big])
    game("bumper on the ball", "wait 3, press ok, wait 5", balls=[ball(300, 950)], bumpers=[{"position": [310, 1000]}])

    half = {"position": [300, 1000], "radius": 100, "start_angle": 0, "end_angle": 180}
    game("arc", "press ok, wait 60", balls=[ball(280, 700)], arcs=[half])
    game("arc on its open side", "press ok, wait 60", balls=[ball(280, 1200, 0.0, -8.0)], arcs=[half])
    bowl = {"position": [300, 800], "radius": 200, "start_angle": 180, "end_angle": 360, "surface": "INSIDE"}
    game("arc from inside", "press ok, wait 90", balls=[ball(200, 750)], arcs=[bowl])
    ring = {"position": [300, 600], "radius": 280, "start_angle": 300, "end_angle": 240, "surface": "INSIDE"}
    game("arc past zero", "press ok, wait 90", balls=[ball(100, 600, 9.0, -9.0)], arcs=[ring])

    portal = {"a_start": [100, 900], "a_end": [500, 900], "b_start": [630, 300], "b_end": [630, 100]}
    game("portal", "press ok, wait 60", balls=[ball(200, 700)], portals=[portal])
    game("portal the other way", "press ok, wait 60", balls=[ball(500, 150, 8.0, -2.0)], portals=[portal])
    game("portal from behind", "press ok, wait 60", balls=[ball(200, 1000, 0.0, -9.0)], portals=[portal])

    game("turbo", "press ok, wait 60", balls=[ball(300, 700)], turbos=[{"position": [310, 900]}])
    fast = {"position": [310, 900], "angle": 120, "boost": 8.5, "radius": 40}
    game("turbo with all", "press ok, wait 60", balls=[ball(300, 700)], turbos=[fast])

    game("rollover", "press ok, wait 50", balls=[ball(300, 900)], rollovers=[{"position": [325, 1000], "symbol": "AB"}])
    game("rollover beside", "press ok, wait 50", balls=[ball(300, 900)], rollovers=[{"position": [331, 1000]}])
    guard = {"position": [300, 1100], "physical": False, "hidden": True, "signal": {"tx": 2, "rx": 1}}

    def letters(places, **more):
        return [{"position": place, "signal": {"tx": 1, "rx": 2, **more}} for place in places]

    game("signal of all, but one", "press ok, wait 70", balls=[ball(300, 800)], rollovers=letters([[300, 900], [9, 9]]), bumpers=[guard])
    game("signal of all", "press ok, wait 70", balls=[ball(300, 800)], rollovers=letters([[300, 900], [300, 1000]]), bumpers=[guard])
    game("signal of any", "press ok, wait 70", balls=[ball(300, 800)], rollovers=letters([[300, 900], [9, 9]], any=True), bumpers=[guard])

    left = {"position": [130, 1200], "side": "LEFT"}
    right = {"position": [490, 1200], "side": "RIGHT"}
    game("left flipper, still", "press ok, wait 90", balls=[ball(200, 1000)], flippers=[left])
    game("right flipper, still", "press ok, wait 90", balls=[ball(420, 1000)], flippers=[right])
    for side, x, flipper in [("left", 200, left), ("right", 420, right)]:
        for name, first in [("early", 20), ("in time", 27), ("late", 33)]:
            steps = f"press ok, wait {first}, press {side}, wait 12, release {side}, wait 30"
            game(f"{side} flipper, {name}", steps, balls=[ball(x, 1000)], flippers=[flipper])
    game("left flipper from under", "press ok, wait 20", balls=[ball(190, 1320, 0.0, -5.0)], flippers=[left])
    game("left flipper with a size", "press ok, wait 27, press left, wait 40", balls=[ball(260, 1000)], flippers=[{**left, "size": 200}])
    swing = "wait 1, press left, wait 9, long left, wait 4, release left, wait 10"
    game("left flipper alone", swing, tips=True, balls=[ball(600, 100)], flippers=[left])
    game("right flipper alone", swing.replace("left", "right"), tips=True, balls=[ball(20, 100)], flippers=[right])

    game("two balls", "press ok, wait 40", balls=[ball(200, 600, 5.0, 0.0), ball(400, 600, -5.0, 0.0)])
    game("two balls, one over the other", "press ok, wait 60", balls=[ball(300, 600, 0.0, -5.0), ball(285, 300)])
    game("one ball of two", "press ok, wait 60", balls=[ball(200, 1200), ball(400, 800)])
    game("a big ball", "press ok, wait 60", balls=[{**ball(300, 800), "radius": 50}], rails=[floor])
    over = "press ok, wait 40, press ok, wait 40, press ok, press left, wait 3"
    game("lost", over, balls=[ball(300, 1000)], lives={"value": 2}, flippers=[left])

    by_hand = "press right, long right, repeat right, press left, press up, press down, long down, press ok, wait 50, press left, wait 2"
    game("moved by hand", by_hand, settings=SAVED.replace("Debug: 0", "Debug: 1"), balls=[ball(300, 1000)], flippers=[left])


def record_files(player):
    """How a table may be written, and what is not one."""
    fine = '{"balls": [{"position": [300, 100]}]}'
    start = '"balls": [{"position": [300, 100]}]'
    signals = '"rollovers": [{"position": [9, 9], "signal": %s}, {"position": [99, 9], "signal": %s}]'
    tables = {
        "fine": fine,
        "with notes": '// one\n{/* two */"balls": [{"position": [300, 100]}]}',
        "with no commas": '{"balls": [{"position": [300 100] "radius": 30}]}',
        "with too many commas": '{,,"balls": [,{"position": [300,, 100,]},],}',
        "something after it": fine + " and more",
        "a position with one number": '{"balls": [{"position": [300, 100]}, {"position": [300]}]}',
        "a position with three numbers": '{"balls": [{"position": [300, 100]}, {"position": [300, 100, 5]}]}',
        "a position of texts": '{"balls": [{"position": ["300", "100"]}]}',
        "a position given twice": '{"balls": [{"position": [300, 100], "position": [400, 200]}]}',
        "a position as a two": '{"balls": [{"position": 2}]}',
        "a number that starts with 0x": '{"balls": [{"position": [0x12C, 100]}]}',
        "a number that starts with 0": '{"balls": [{"position": [0100, 100]}]}',
        "numbers with an exponent": '{"balls": [{"position": [3e2, 1.0E+2]}]}',
        "a number with a plus": '{"balls": [{"position": [+300, 100]}]}',
        "a number that is too large": '{"lives": {"value": 99999999999}, %s}' % start,
        "negative with a point": '{"balls": [{"position": [300, 100], "velocity": [0, -5.0]}]}',
        "negative with no point": '{"balls": [{"position": [300, 100], "velocity": [0, -5]}]}',
        "lives as a number": '{"lives": 5, %s}' % start,
        "lives as a negative number": '{"lives": -5, %s}' % start,
        "the largest": fine + " " * (8191 - len(fine)),
        "too large by one": fine + " " * (8192 - len(fine)),
        "empty": "",
        "cut short": fine[:-3],
        "a note with no end": fine[:-1] + "// one }",
        "no list of balls": "{}",
        "no ball in the list": '{"balls": []}',
        "a ball with no position": '{"balls": [{"radius": 20}]}',
        "sent to nobody": "{%s, %s}" % (start, signals % ('{"tx": 1}', '{"tx": 2, "rx": 2}')),
        "waits for nobody": "{%s, %s}" % (start, signals % ('{"rx": 1}', '{"tx": 2, "rx": 2}')),
        "all and any for one number": "{%s, %s}" % (start, signals % ('{"tx": 1, "any": true}', '{"tx": 1, "rx": 1}')),
    }
    for name, table in tables.items():
        steps = ["press ok", "picture", "wait 1", "press ok", "wait 9"]
        answers, is_broken = player.run({"/assets/tables/01_T.json": table}, steps)
        is_error = any(what == "drawn" and rest.startswith("icon") for _, what, rest in answers)
        fields = {"opens": "crashes" if is_broken else "no" if is_error else "yes"}
        if fields["opens"] == "yes":
            places = {turn - 1: rest.split() for turn, what, rest in answers if what == "at"}
            balls = [[f"{float(number) * 10:.7g}" for at, number in enumerate(places[turn]) if at % 3 < 2] for turn in (1, 3)]
            fields["balls"] = f"1 {' '.join(balls[0])} | 3 {' '.join(balls[1])}"
        spaces = len(table) - len(table.rstrip())
        player.write(f"file, {name}", file=quote(table.rstrip()), **({"spaces": spaces} if spaces else {}), **fields)

    # A number that is too large spoils all the tables after it, until the app closes.
    files = {"/assets/tables/01_A.json": tables["a number that is too large"], "/assets/tables/02_B.json": fine}
    for name, steps in [("a good one", []), ("a good one after a number that is too large", ["press ok", "press back"])]:
        answers, _ = player.run(files, [*steps, "press down", "press ok", "picture", "wait 1"])
        is_error = any(what == "drawn" and rest.startswith("icon") for _, what, rest in answers)
        player.write(f"file, {name}", opens="no" if is_error else "yes")


def record_names(player):
    """Which files are in the list, by which name, and in which order."""
    names = ["02_Two.json", "01_One.json", "Plain.json", "1_x.json", "ab_c.json", "03_dbg Three.json", "dbg.json"]
    names += ["Four.JSON", "Five.txt", "12_.json", "readme"]
    files = {f"/{folder}/tables/{name}": "{}" for folder in ("assets", "data") for name in names}
    files["/data/tables/more/Six.json"] = "{}"
    for shows_tests in (False, True):
        files[SETTINGS] = SAVED.replace("Debug: 0", "Debug: 1") if shows_tests else SAVED
        steps = ["picture", "wait 1"]
        for _ in range(20):
            steps += ["press down", "release down", "picture", "wait 1"]
        answers, _ = player.run(files, steps)
        chosen = [rest.split('"')[1] for _, what, rest in answers if what == "drawn" and rest.startswith("text 32 49")]
        around = chosen.index("SETTINGS") + 1
        assert chosen[around:] == chosen[: len(chosen) - around]
        fields = {f"file {at}": quote(name) for at, name in enumerate(names)}
        player.write("list, tests shown" if shows_tests else "list", **fields, shown=" | ".join(chosen[:around]))


def record_settings(player):
    """What is on after opening a file of settings, and what is saved."""
    files = {
        "none": None,
        "as saved": SAVED,
        "all the other way": "Filetype: Pinball0 Settings File\nVersion: 1\nSound: 0\nLED: 0\nVibrate: 0\nDebug: 1\n",
        "large numbers": SAVED.replace("Sound: 1", "Sound: 7").replace("Debug: 0", "Debug: 4294967295"),
        "one that is no number": SAVED.replace("LED: 1", "LED: no").replace("Debug: 0", "Debug: 1"),
        "one is missing": SAVED.replace("Sound: 1\n", "").replace("Vibrate: 1", "Vibrate: 0").replace("Debug: 0", "Debug: 1"),
        "another order": SAVED.replace("Sound: 1\nLED: 1", "LED: 0\nSound: 0"),
        "one twice": SAVED.replace("LED: 1", "LED: 0\nLED: 1"),
        "version 2": SAVED.replace("Version: 1", "Version: 2").replace("LED: 1", "LED: 0"),
        "another type": SAVED.replace("Pinball0", "Pinball").replace("LED: 1", "LED: 0"),
        "empty": "",
        "with a note, and lines that end as in Windows": SAVED.replace("Sound: 1", "# mine\nSound: 0").replace("\n", "\r\n"),
    }
    for name, text in files.items():
        steps = ["press up", "press ok", "picture", "wait 1", "press back", f"show {SETTINGS}", "wait 1"]
        answers, _ = player.run({} if text is None else {SETTINGS: text}, steps)
        on = {int(rest.split()[2]) for _, what, rest in answers if what == "drawn" and rest.startswith("disc 55 ")}
        fields = {} if text is None else {"file": quote(text)}
        fields["on"] = " ".join(name for at, name in enumerate(["sound", "light", "vibration", "debug"]) if 33 + 12 * at in on)
        saved = [rest for _, what, rest in answers if what == "file"]
        player.write(f"settings, {name}", **fields, saved=saved[0])


if __name__ == "__main__":
    apps, momentum, folder = map(Path, sys.argv[1:4])
    with tempfile.TemporaryDirectory() as place:
        programs = [
            build(Path(place) / "one", apps, momentum, ["-O2", "-ftrivial-auto-var-init=zero"]),
            build(Path(place) / "two", apps, momentum, ["-O0", "-ftrivial-auto-var-init=pattern"]),
        ]
        player = Player(programs)
        record_games(player)
        record_files(player)
        record_names(player)
        record_settings(player)
        (folder / "pinball0.golden").write_text(COMMENT + "".join(player.cases))
