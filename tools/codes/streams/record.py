#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/wav_player.golden, which our WAV Player is compared with.

    python3 tools/codes/streams/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. What the speaker gets is worked out by `fill_data` of Momentum's own source, for each kind of file that it plays.
"""

import random
import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# What Momentum's WAV Player gives its speaker, in 8 bits, for the samples of a file.
# Made by tools/codes/streams/record.py, from Momentum-Apps 85b0cdb.
"""
SAMPLES = 64


def fill_data(source):
    text = source.read_text()
    start = text.index("static bool fill_data(")
    return text[start : text.index("\n}\n", start) + 3]


def main():
    apps, folder = map(Path, sys.argv[1:])
    dice = random.Random(1)
    questions = []
    for channels in (1, 2):
        for bits in (8, 16):
            for downs in (0, 10, 20, 24, 25):
                # Quiet at first, and then as loud as it gets.
                most = [1 << bits >> (9 - at * 9 // SAMPLES) for at in range(SAMPLES) for _ in range(channels)]
                middle = 128 if bits == 8 else 0
                samples = [min(max(dice.randint(-top, top), -(1 << bits - 1)), (1 << bits - 1) - 1) for top in most]
                size, sign = bits // 8, bits > 8
                data = b"".join((sample + middle).to_bytes(size, "little", signed=sign) for sample in samples)
                questions.append((channels, bits, downs, data.hex().upper()))
    with tempfile.TemporaryDirectory() as place:
        (Path(place) / "fill_data.c").write_text(fill_data(apps / "wav_player/wav_player.c"))
        program = Path(place) / "program"
        here = Path(__file__).with_name("wav_player.c")
        define = f'-DFILL_DATA="{place}/fill_data.c"'
        subprocess.run(["gcc", "-std=gnu11", "-O1", "-w", define, here, "-lm", "-o", program], check=True)
        lines = "".join(" ".join(map(str, question)) + "\n" for question in questions)
        answers = subprocess.run([program], input=lines, capture_output=True, check=True, text=True).stdout.split()
    out = [COMMENT]
    for (channels, bits, downs, data), answer in zip(questions, answers, strict=True):
        out.append(f"\n[{channels} of {bits} bits, {downs} down]\nchannels: {channels}\nbits: {bits}\ndown: {downs}\n")
        out.append(f"file: {data}\nspeaker: {answer}\n")
    (folder / "wav_player.golden").write_text("".join(out))


main()
