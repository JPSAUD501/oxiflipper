#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our viewers of files are compared with, in crates/golden/recorded/apps.

    python3 -m venv venv && venv/bin/pip install heatshrink2==0.13.0
    venv/bin/python tools/codes/viewers.py MOMENTUM_APPS MOMENTUM crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, MOMENTUM is
what scripts/reference.sh gets, and gcc is needed. What is worked out is lines of their source, over viewers.c. The packed
pictures are packed as scripts/asset_packer.py of Momentum does it, with the same library.

In a picture a dot is a bit, the one on the left is the highest, and 1 is dark. It is as the canvas of the firmware draws
it, which takes the lowest bit for the one on the left.
"""

import random
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

import heatshrink2

COMMENT = """# {what}
# Made by tools/codes/viewers.py, from Momentum{of}.
"""


def cut(source, start, end):
    """The lines from the one that has `start` up to the first after it that has `end`, without that one."""
    lines = source.read_text().splitlines()
    first = next(at for at, line in enumerate(lines) if start in line)
    last = next(at for at, line in enumerate(lines) if at > first and re.search(end, line))
    return "\n".join(lines[first:last])


def build(place, apps, momentum):
    viewer = apps / "hex_viewer"
    header = (viewer / "hex_viewer.h").read_text().splitlines()
    parts = {
        "hex_viewer.inc": "\n".join(line for line in header if line.startswith("#define HEX_VIEWER_")),
        "scroll.inc": cut(viewer / "scenes/hex_viewer_scene_scroll.c", "int ipercent", r"hex_viewer_read_file") + "\n}",
        "turn.inc": cut(apps / "image_viewer/src/main.cpp", "uint8_t reverse_bits", r"^static"),
        "marks.inc": "static bool\n"
        + cut(
            momentum / "applications/services/gui/modules/widget_elements/widget_element_text_scroll.c",
            "    widget_element_text_scroll_process_ctrl_symbols(TextScroll",
            r"^void",
        ),
    }
    for name, text in parts.items():
        (place / name).write_text(text)
    program = place / "program"
    here = Path(__file__).with_name("viewers.c")
    subprocess.run(["gcc", "-std=gnu11", "-O1", "-w", here, f"-I{place}", "-o", program], check=True)
    return program


def turned(data):
    return bytes(int(f"{byte:08b}"[::-1], 2) for byte in data)


def drawing(width, height, chance):
    """A few boxes, in rows of whole bytes with the lowest bit on the left."""
    rows = [[False] * width for _ in range(height)]
    for _ in range(6):
        left, top = chance.randrange(width), chance.randrange(height)
        for row in rows[top : top + chance.randrange(3, 30)]:
            for x in range(left, min(width, left + chance.randrange(3, 50))):
                row[x] = not row[x]
    pack = lambda row: bytes(sum(dot << bit for bit, dot in enumerate(row[at : at + 8])) for at in range(0, width, 8))
    return b"".join(map(pack, rows))


def packed(data):
    small = heatshrink2.compress(data, window_sz2=8, lookahead_sz2=4)
    small = b"\x01\x00" + struct.pack("<H", len(small)) + small
    assert len(small) < len(data) + 1
    return small


def write(file, what, of, cases):
    text = COMMENT.format(what=what, of=of)
    for name, fields in cases:
        text += f"\n[{name}]\n" + "".join(f"{key}: {value}\n" for key, value in fields.items())
    file.write_text(text)


def main(apps, momentum, folder):
    chance = random.Random(1)
    sizes = [16, 17, 100, 115, 1000, 4096, 65_537, 1_000_003, 31_457_280]
    places = [(size, percent) for size in sizes for percent in (0, 1, 29, 50, 57, 99, 100)]
    marks = ["plain", "\x1b#Title", "\x1b*12 34", "\x1bcmiddle", "\x1brright", "\x1b#\x1bcboth", "\x1bc\x1b#both"]
    marks += ["\x1b#\x1b*last", "\x1b*\x1b#last", "\x1br\x1bclast", "\x1b!nothing", "\x1b!\x1b#after", "a\x1b#inside"]
    picture = bytearray(chance.randbytes(1024))
    with tempfile.TemporaryDirectory() as place:
        program = build(Path(place), apps, momentum)
        lines = [f"scroll {size} {percent}" for size, percent in places]
        lines += [f"marks {text.encode().hex()}" for text in marks] + [f"turn {picture.hex()}"]
        answers = subprocess.run([program], input="\n".join(lines), capture_output=True, check=True, text=True)
    answers = answers.stdout.splitlines()
    scrolls = [
        (f"{size} at {percent}", {"size": size, "percent": percent, "first": first})
        for (size, percent), first in zip(places, answers)
    ]
    write(folder / "hex_viewer.golden", "Where HEX Viewer goes in a file.", "-Apps 85b0cdb", scrolls)
    looks = []
    for number, (text, answer) in enumerate(zip(marks, answers[len(places) :])):
        font, side, skipped = answer.split()
        shown = text.replace("\x1b", "\\x1B")
        looks.append((f"marks {number}", {"text": f'"{shown}"', "font": font, "side": side, "skips": skipped}))
    write(folder / "text_viewer.golden", "What the marks at the start of a paragraph say.", "", looks)
    shown = turned(bytes.fromhex(answers[-1]))
    cases = [("Image Viewer", {"ends": ".bm", "file": (b"\0" + picture).hex(), "width": 128, "picture": shown.hex()})]
    for ends, width, height in [(".bm", 128, 64), (".bm", 128, 51), (".bmx", 60, 40), (".bmx", 10, 10)]:
        data = drawing(width, height, chance)
        size = struct.pack("<II", width, height) if ends == ".bmx" else b""
        small = packed(data) if width > 10 else b"\0" + data
        fields = {"ends": ends, "file": (size + small).hex(), "width": width, "picture": turned(data).hex()}
        cases.append((f"{ends} of the firmware, {width} x {height}", fields))
    write(folder / "image_viewer.golden", "Pictures, and what is in them.", "-Apps 85b0cdb", cases)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
