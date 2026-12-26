#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what BPM Tapper and Tasks are compared with, in crates/golden/recorded/apps.

    python3 tools/codes/time/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc and
g++ are needed. The parts of the two apps that count, and that read and write, are taken out of their source as they are.
bpm.c and tasks.cpp have the rest of what those need, and say what is in the lines.
"""

import json
import random
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
# As the compiler of the firmware has it: a number with a point is a float, also without an f.
FLAGS = ["-O1", "-w", "-fsingle-precision-constant", "-msse2", "-mfpmath=sse"]
NEW = "+ New task\nDescribes a new task"


def between(text, start, end):
    _, _, rest = text.partition(start)
    part, found, _ = rest.partition(end)
    assert found, f"no {start!r} with {end!r} after it"
    return start + part


def build(place, name, compiler, standard, parts):
    for file, text in parts.items():
        (place / file).write_text(text)
    program = place / name.partition(".")[0]
    subprocess.run([compiler, standard, *FLAGS, HERE / name, f"-I{place}", "-o", program], check=True)
    return program


def save(folder, file, name, cases):
    out = [f"# {name}. tools/codes/time/{file} says what is in the lines."]
    out.append("# Made by tools/codes/time/record.py, from Momentum-Apps 85b0cdb.")
    for case, text in cases:
        out += ["", f"[{case}]", text.rstrip("\n")]
    golden = {"bpm.c": "bpm_tapper", "tasks.cpp": "tasks"}[file]
    (folder / f"{golden}.golden").write_text("\n".join(out) + "\n")


def record_taps(place, apps, folder):
    source = (apps / "bpmtapper/bpm.c").read_text()
    program = build(place, "bpm.c", "gcc", "-std=gnu11", {
        "queue.inc": between(source, "struct node {", "// TOO SLOW!"),
        "state.inc": between(source, "typedef struct {\n    FuriMutex* mutex;", "static void show_hello()"),
        "tap.inc": between(source, "bpm_state->taps++;", "case InputKeyBack:"),
    })
    chance = random.Random(1)
    around = lambda gap, by, count: [gap + chance.randint(-by, by) for _ in range(count)]
    cases = [
        ("120 a minute", [500] * 12),
        ("a slow song", around(1000, 40, 12)),
        ("a fast song", around(300, 25, 20)),
        ("one that gets faster", list(range(700, 380, -20))),
        ("as fast as a finger goes", around(90, 15, 10)),
        ("two taps", [731]),
    ]
    run = lambda gaps: subprocess.run([program, *map(str, gaps)], capture_output=True, check=True, text=True).stdout
    save(folder, "bpm.c", "Taps", [(name, run(gaps)) for name, gaps in cases])


def record_lists(place, apps, folder):
    source = (apps / "tasks/Scenes/Scenes.cpp").read_text()
    program = build(place, "tasks.cpp", "g++", "-std=c++20", {
        "lists.inc": between(source, "void FTasks::Data::writeContainerString", "void FTasks::Data::save("),
    })
    quoted = lambda text: json.dumps(text).replace("\\u00", "\\x")
    padded = lambda text: text + "\0" * (128 - len(text))
    cases = [
        ("todo, none", "todo", NEW),
        ("todo, two", "todo", f"{NEW}\nBuy milk\nTwo liters\nDentist\nOn Friday"),
        ("todo, as the keyboard left them", "todo", f"{NEW}\n{padded('Buy milk')}\n{padded('Two liters')}"),
        ("todo, renamed, with the end of a longer name", "todo", f"{NEW}\nMilk\0ilk\nTwo liters"),
        ("todo, one without a description", "todo", f"{NEW}\nDentist\n"),
        ("done, one", "done", "Passport\nUntil 2036"),
        ("done, a name alone", "done", "Passport"),
        ("done, three", "done", "One\n1\nTwo\n\nThree\n3"),
    ]
    out = []
    for name, kind, text in cases:
        run = subprocess.run([program], input=text.encode(), capture_output=True, check=True)
        out.append((name, f"list: {kind}\nfile: {quoted(text)}\n{run.stdout.decode()}"))
    save(folder, "tasks.cpp", "The files of Tasks", out)


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory() as place:
        record_taps(Path(place), apps, folder)
        record_lists(Path(place), apps, folder)
