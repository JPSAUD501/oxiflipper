#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/climate.golden, which protocols/climate is compared with.

    python3 tools/codes/climate/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. Each remote is the whole app of Momentum over the stand-ins of remote.c, with somebody who presses its buttons.

A case begins with a maker and has these lines, in the order in which things happened:

    before    the settings that are there as the app opens, if there are any
    opened    what the clock says then, in seconds
    press     a button of the app, by the name that its source has for it
    hold      the same, for long
    time      the clock says this now, and the app gets its tick
    set       the side, the step or the automatic mode in the settings of Hitachi, and the number of its new value
    reset     the settings go back to the start
    sent      what went out after that: the bytes, each with its lowest bit first in the air
    after     the settings that the app left

A case that ends in "signal" has one signal as it went out: the wave, the bytes, and every length in microseconds.
"""

import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# Momentum's three remotes for air conditioners, with their buttons pressed. tools/codes/climate/record.py says what is
# in the lines.
# Made by it, from Momentum-Apps 85b0cdb.
"""
HEADERS = [
    "core/check.h", "furi.h", "furi_hal.h", "infrared_transmit.h", "infrared_worker.h", "storage/storage.h",
    "flipper_format/flipper_format.h", "notification/notification_messages.h", "gui/gui.h", "gui/view.h",
    "gui/view_stack.h", "gui/view_dispatcher.h", "gui/scene_manager.h", "gui/modules/dialog_ex.h",
    "gui/modules/variable_item_list.h",
]
# A char has no sign on the chip, and one of the apps counts on it. Its compiler takes a number with a point for a float.
FLAGS = ["-std=gnu11", "-O1", "-w", "-funsigned-char", "-fsingle-precision-constant"]
# How each maker sends: the lead, the mark, the spaces of a zero and a one, the end of a code, and how often it goes out.
SHAPES = {
    "hitachi": ([3350, 1650], 450, 400, 1250, [430], 1),
    "midea": ([4400, 4400], 560, 560, 1600, [560, 5000], 2),
    "mitsubishi": ([3400, 1750], 450, 420, 1300, [440, 17100], 2),
}
SETTINGS = ["side", "step", "auto"]
DAY = 24 * 60


def build(apps, maker, place):
    app = apps / f"{maker}_ac_remote"
    for header in HEADERS:
        (place / header).parent.mkdir(parents=True, exist_ok=True)
        (place / header).write_text('#include "firmware.h"\n')
    icons = "".join(f"static const Icon I_{one.stem};\n" for one in sorted((app / "assets").glob("*.png")))
    (place / f"{maker}_ac_remote_icons.h").write_text(f'#pragma once\n#include "firmware.h"\n{icons}')
    library = app / "lib" / f"hvac_{maker}"
    sources = [HERE / "remote.c", app / "ac_remote_app.c", *sorted((app / "scenes").glob("*.c")), *library.glob("*.c")]
    program = place / maker
    subprocess.run(["gcc", *FLAGS, f"-I{HERE}", f"-I{place}", f"-I{library}", *sources, "-o", program], check=True)
    scene = (app / "scenes" / f"ac_remote_scene_{maker}.c").read_text()
    names = re.search(r"typedef enum \{([^}]*)\} button_id;", scene)[1]
    return program, [name.strip() for name in names.split(",") if name.strip()]


def bytes_of(maker, lengths):
    """What the lengths say. It is strict, so nothing but what SHAPES says ever went out."""
    lead, mark, zero, one, end, times = SHAPES[maker]
    size = len(lengths) // times
    code = lengths[:size]
    assert lengths == code * times and code[: len(lead)] == lead and code[-len(end) :] == end
    pairs = code[len(lead) : -len(end)]
    assert set(pairs[::2]) == {mark} and set(pairs[1::2]) <= {zero, one} and len(pairs) % 16 == 0
    bits = [int(space == one) for space in pairs[1::2]]
    return bytes(sum(bit << at for at, bit in enumerate(bits[i : i + 8])) for i in range(0, len(bits), 8))


class Remote:
    def __init__(self, apps, maker, place):
        self.maker = maker
        self.program, self.buttons = build(apps, maker, place)
        self.signals = {}
        self.out = []

    def words(self, what, value):
        """What remote.c is told for a step."""
        if what in ("press", "hold"):
            return [f"{what} {self.buttons.index(f'button_{value}')}"]
        if what == "time":
            return [f"time {value}"]
        settings = f"press {self.buttons.index('button_settings')}"
        if what == "set":
            name, value = value
            return [settings, f"set {SETTINGS.index(name)} {value}", "back"]
        return [settings, "enter 3", "yes"]

    def play(self, name, steps, before=None, opened=1_000_000):
        script = [(step, self.words(*step)) for step in steps]
        command = [self.program, str(opened), *([] if before is None else [before])]
        text = "".join(f"{line}\n" for _, lines in script for line in lines)
        answer = subprocess.run(command, input=text, capture_output=True, check=True, text=True).stdout
        happened, after = answer.split("file\n")
        happened = iter(happened.splitlines())
        out = [f"\n[{self.maker} {name}]"]
        if before is not None:
            out.append(f"before: {quote(before)}")
        out.append(f"opened: {opened}")
        for (what, value), lines in script:
            value = " ".join(map(str, value)) if isinstance(value, tuple) else value
            out.append(f"{what}: {value}")
            for _ in lines:
                while (line := next(happened)) != "done":
                    out.append(f"sent: {self.heard(line)}")
        out.append(f"after: {quote(after)}")
        self.out += out

    def heard(self, line):
        _, frequency, duty, *lengths = line.split()
        lengths = [int(length) for length in lengths]
        code = bytes_of(self.maker, lengths)
        self.signals[len(code)] = (frequency, duty, code, lengths)
        return code.hex()

    def signal(self):
        """The longest that went out."""
        frequency, duty, code, lengths = self.signals[max(self.signals)]
        pulses = " ".join(str(-length if at % 2 else length) for at, length in enumerate(lengths))
        self.out += [f"\n[{self.maker} signal]", f"carrier: {frequency} {duty}", f"bytes: {code.hex()}"]
        self.out += [f"pulses: {pulses}"]


def quote(text):
    """As crates/golden has it."""
    return '"' + "".join("\\n" if letter == "\n" else letter for letter in text) + '"'


def file(*fields, version=1):
    lines = [f"Filetype: AC Remote\nVersion: {version}\n# \n"]
    # Hitachi's has one more comment, before what is not about the machine.
    lines += [("# \n" if key == "Side" else "") + f"{key}: {value}\n" for key, value in fields]
    return "".join(lines)


def hitachi_file(**changes):
    fields = {"Power": 0, "Mode": 2, "Temperature": 23, "Fan": 0, "Vane": 0, "TimerState": 0}
    fields |= {"TimerPresetOn": 0, "TimerPresetOff": 0, "TimerPauseOn": 0, "TimerPauseOff": 0}
    fields |= {"TimerOnExpiresAt": 0, "TimerOffExpiresAt": 0, "Side": 0, "TimerStep": 6, "AllowAuto": "false"}
    assert set(changes) <= set(fields)
    return file(*(fields | changes).items())


def presses(*names):
    return [("press", name) for name in names]


def hitachi(remote):
    remote.play("nothing", [])
    remote.play("everything while off", presses("mode", "fan", "vane", "temp_up", "temp_down", "reset_filter"))
    every = ["power"] + ["mode"] * 6 + ["fan"] * 4 + ["vane"] * 9 + ["temp_up"] * 9 + ["temp_down"] * 15
    remote.play("everything while on", presses(*every, "reset_filter", "power"))
    remote.play("the automatic mode", [("set", ("auto", 1)), *presses("power", *["mode"] * 6), ("set", ("auto", 0))])
    sides = [("set", ("side", 1)), *presses("power", "timer_reset", "reset_filter"), ("set", ("side", 0))]
    remote.play("the other side", [*sides, ("press", "power")])
    steps = [step for at in range(7) for step in [("set", ("step", at)), ("press", "timer_off_m_inc")]]
    remote.play("the steps of the timer", [*steps, *presses("timer_set")])
    longest = [*["timer_on_h_inc"] * 70, "timer_on_m_inc", *["timer_off_h_dec"] * 2, "timer_off_m_dec"]
    remote.play("the longest timer", presses("power", *longest, "timer_set"))
    down = ["timer_on_h_inc", "timer_on_m_inc", "timer_on_m_dec", "timer_on_h_dec", "timer_on_h_dec", "timer_off_h_inc"]
    remote.play("a timer back to nothing", presses(*down, "timer_off_m_dec", "timer_off_h_dec", "timer_set"))

    now = 1_000_000
    runs = presses("power", "timer_off_h_inc", "timer_set")
    times = [("time", now + after) for after in (1, 59, 60, 61, 1800)]
    held = presses("timer_off_h_inc", "timer_off_m_dec")
    remote.play("a timer that runs", [*runs, *times, *held, ("time", now + 3599), ("time", now + 3600)])
    pause = [("time", now + 100), *presses("timer_set", "timer_off_m_inc", "timer_on_m_inc", "timer_set")]
    end = [("time", now + 200), *presses("timer_reset", "timer_reset", "timer_set")]
    remote.play("a timer that rests", [*runs, *pause, *end])
    both = presses("timer_on_h_inc", "timer_off_m_inc", "timer_set")
    remote.play("both timers", [*both, ("time", now + 1800), ("press", "mode"), ("time", now + 3600)])
    for name, on in (("on", ["timer_on_h_inc", "timer_off_m_inc"]), ("off", ["timer_on_m_inc", "timer_off_h_inc"])):
        remote.play(f"both timers over at once, {name} last", [*presses(*on, "timer_set"), ("time", now + 9000)])
    same = presses("power", "timer_on_h_inc", "timer_off_h_inc", "timer_set")
    remote.play("both timers over in the same second", [*same, ("time", now + 9000)])
    remote.play("no timer at all", [*presses("timer_set"), ("time", now), *presses("timer_set")])
    test = [("hold", "timer_set"), ("time", now + 60)]
    remote.play("a test", [*test, ("hold", "timer_set"), *presses("timer_set", "timer_reset")])
    set_first = presses("timer_on_h_inc", "timer_off_h_inc", "mode", "temp_up")
    remote.play("a test with a timer of its own", [*set_first, *test, *presses("timer_reset")])
    remote.play("back to the start", [*presses(*every[:9]), *both, ("press", "timer_reset"), ("reset", "settings")])

    running = {"Power": 1, "TimerState": 2, "TimerPresetOn": 60, "TimerPresetOff": 90, "TimerPauseOn": 40}
    running |= {"TimerPauseOff": 70, "TimerOnExpiresAt": now + 2400, "TimerOffExpiresAt": now + 4200}
    saved = hitachi_file(**running, Side=1, AllowAuto="true")
    remote.play("opened with a timer that runs", presses("mode", "timer_set", "timer_set"), saved)
    remote.play("opened after one timer", presses("power"), saved, now + 3000)
    remote.play("opened after both timers", presses("timer_set"), saved, now + 5000)
    rests = hitachi_file(TimerState=1, TimerPresetOn=5, TimerPauseOn=4095, TimerPauseOff=1, TimerStep=0)
    remote.play("opened with a timer that rests", presses("timer_on_m_dec", "timer_set", "timer_reset"), rests)
    alone = hitachi_file(TimerState=2, TimerPresetOff=60, TimerPauseOff=60, TimerOffExpiresAt=now + 3600)
    remote.play("opened with only the timer that turns off", [("time", now + 1)], alone)
    wrong = {"Mode": 5, "Temperature": 31, "Fan": 3, "TimerState": 3, "TimerPresetOn": 4096, "TimerPauseOff": 4096}
    for key, value in wrong.items():
        remote.play(f"a file with a wrong {key}", [], hitachi_file(**{key: value}))
    whole = hitachi_file(Mode=4)
    remote.play("a file without its last line", [], whole[: whole.index("AllowAuto")])
    remote.play("a file of another version", [], whole.replace("Version: 1", "Version: 2"))

    chance = random.Random(1)
    main = ["power", "mode", "fan", "vane", "temp_up", "temp_down", "reset_filter"]
    changes = [f"timer_{which}_{unit}_{way}" for which in ("on", "off") for unit in "hm" for way in ("inc", "dec")]
    for walk in range(6):
        steps, now = [], 1_000_000
        for _ in range(120):
            match chance.randrange(10):
                case 0 | 1 | 2 | 3:
                    steps.append(("press", chance.choice(main)))
                case 4 | 5 | 6:
                    steps += [("press", chance.choice(changes))] * chance.randint(1, 3)
                case 7:
                    steps.append((chance.choice(["press", "press", "hold"]), "timer_set"))
                case 8:
                    now += chance.choice([1, 60, 600, 4000, 20000])
                    steps.append(("time", now))
                case _:
                    # Without a timer that runs, because the app takes its own settings for the end of one.
                    name, count = chance.choice([("side", 2), ("step", 7), ("auto", 2)])
                    steps += [("press", "timer_reset"), ("set", (name, chance.randrange(count)))]
        remote.play(f"walk {walk}", steps)


def midea(remote):
    others = ["swing", "turbo", "led", "clean"]
    remote.play("nothing", [])
    holds = [("hold", name) for name in ("fan", "swing", "led")]
    remote.play("everything while off", [*presses("mode", "fan", "temp_up", "temp_down", *others), *holds])
    # Clean turns it off for the remote.
    every = [("press", "power"), *presses(*others), ("press", "power"), *holds, ("hold", "fan")]
    remote.play("everything while on", [*every, ("press", "power")])
    modes = [step for _ in range(6) for step in presses("mode", "fan", "temp_up")]
    remote.play("the modes", [("press", "power"), *modes])
    remote.play("the fan", presses("power", *["fan"] * 5))
    remote.play("the temperatures", presses("power", *["temp_up"] * 9, *["temp_down"] * 15))
    silent = [("press", "power")]
    for name in ("temp_up", "fan", "mode", "turbo", "power", "power", "clean"):
        silent += [("hold", "fan"), ("press", name)]
    remote.play("silent", silent)

    def saved(mode, temperature, fan, power):
        return file(("Mode", mode), ("Temperature", temperature), ("Fan", fan), ("Power", power))

    remote.play("opened while on", presses("temp_up", "power"), saved(3, 28, 1, 1))
    remote.play("opened while off", presses("power"), saved(2, 17, 0, 0))
    for name, values in {"mode": (5, 20, 0, 1), "temperature": (0, 31, 0, 1), "fan": (0, 20, 4, 1)}.items():
        remote.play(f"a file with a wrong {name}", [], saved(*values))
    remote.play("a file without its last line", [], saved(3, 28, 1, 1).replace("Power: 1\n", ""))

    chance = random.Random(2)
    short = ["power", *["mode", "fan", "temp_up", "temp_down"] * 3, *others]
    for walk in range(4):
        steps = [("press", chance.choice(short)) for _ in range(100)]
        steps = [("hold", chance.choice(["fan", "swing", "led"])) if chance.random() < 0.15 else step for step in steps]
        remote.play(f"walk {walk}", steps)


def mitsubishi(remote):
    remote.play("nothing", [])
    every = ["mode"] * 5 + ["fan"] * 7 + ["vane"] * 8 + ["temp_up"] * 10 + ["temp_down"] * 17
    remote.play("everything", presses("power", *every, "power"))

    def saved(mode, temperature, fan, vane):
        return file(("Mode", mode), ("Temperature", temperature), ("Fan", fan), ("Vane", vane))

    remote.play("opened with settings", presses("power", "temp_up"), saved(1, 30, 5, 6))
    wrong = {"mode": (4, 20, 0, 0), "temperature": (0, 32, 0, 0), "fan": (0, 20, 6, 0), "vane": (0, 20, 0, 7)}
    for name, values in wrong.items():
        remote.play(f"a file with a wrong {name}", [], saved(*values))
    remote.play("a file without its last line", [], saved(1, 30, 5, 6).replace("Vane: 6\n", ""))

    chance = random.Random(3)
    for walk in range(3):
        names = ["power", *["mode", "fan", "vane", "temp_up", "temp_down"] * 3]
        remote.play(f"walk {walk}", presses(*(chance.choice(names) for _ in range(100))))


def main(apps, folder):
    out = []
    for maker, play in (("hitachi", hitachi), ("midea", midea), ("mitsubishi", mitsubishi)):
        with tempfile.TemporaryDirectory() as place:
            remote = Remote(apps, maker, Path(place))
            play(remote)
            remote.signal()
            out += remote.out
    (folder / "climate.golden").write_text(COMMENT + "\n".join(out) + "\n")


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
