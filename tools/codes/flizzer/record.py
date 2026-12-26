#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our Flizzer Tracker is compared with, in crates/golden/recorded/apps.

    python3 tools/codes/flizzer/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. The engines and the files are the source of the app, over the stand-ins of flizzer.c.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# Songs of Flizzer Tracker. tools/codes/flizzer/flizzer.c says what is in the lines.
# Made by tools/codes/flizzer/record.py, from Momentum-Apps 85b0cdb.
"""
# As the compiler of the firmware has it: a number with a point is a float, also without an f, and a number that is too
# large goes round.
FLAGS = ["-std=gnu11", "-O1", "-w", "-fsingle-precision-constant", "-msse2", "-mfpmath=sse", "-fwrapv"]
SOURCES = [
    "sound_engine/freqs.h",
    "sound_engine/freqs.c",
    "sound_engine/sound_engine_defs.h",
    "sound_engine/sound_engine_osc.c",
    "sound_engine/sound_engine_adsr.c",
    "sound_engine/sound_engine_filter.c",
    "sound_engine/sound_engine.c",
    "macros.h",
    "tracker_engine/tracker_engine_defs.h",
    "tracker_engine/do_effects.c",
    "tracker_engine/tracker_engine.c",
    "tracker_engine/diskop.c",
]
# The headers have the functions of files that come later.
DECLARED = """
uint16_t sound_engine_osc(SoundEngine*, SoundEngineChannel*, uint32_t);
uint16_t sound_engine_triangle(uint32_t);
"""
BEFORE_EFFECTS = """
void tracker_engine_trigger_instrument_internal(TrackerEngine*, uint8_t, Instrument*, uint16_t);
"""


def text_of(path):
    lines = path.read_text().splitlines()
    return "\n".join(line for line in lines if not line.startswith(("#include", "#pragma once"))) + "\n"


def main(apps, folder):
    app = apps / "flizzer_tracker"
    source = ""
    for name in SOURCES:
        source += DECLARED if name.endswith("osc.c") else BEFORE_EFFECTS if name.endswith("effects.c") else ""
        source += text_of(app / name)
    # What a channel gave last is what another one is modulated with. On the stack it is only there by luck.
    before = "int32_t channel_output[NUM_CHANNELS];"
    assert source.count(before) == 1
    source = source.replace(before, "static " + before)
    # The source shifts by -1 for the highest octave, which the compiler of the firmware takes for none at all.
    shift = "(2 << (((NUM_OCTAVES) - ((note >> 8) / 12)) - 2))"
    assert source.count(shift) == 2
    source = source.replace(shift, "(1 << (((NUM_OCTAVES) - ((note >> 8) / 12)) - 1))")
    source = source.replace(
        "(2 << (((NUM_OCTAVES) - (((note >> 8) + 1) / 12)) - 2))",
        "(1 << (((NUM_OCTAVES) - (((note >> 8) + 1) / 12)) - 1))",
    )
    disk = text_of(app / "diskop.c")
    save = disk[: disk.index("bool save_instrument(")]
    save += disk[disk.index("bool save_song(") : disk.index("bool load_song_util(")]

    # One song for each effect, and then songs with all of them.
    songs = [(effect + 1, effect, 200) for effect in range(36)] + [(100 + at, -1, 400) for at in range(30)]
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        (place / "flizzer_source.c").write_text(source)
        (place / "flizzer_save.c").write_text(save)
        program = place / "flizzer"
        command = ["gcc", *FLAGS, HERE / "flizzer.c", f"-I{place}", "-lm", "-o", program]
        subprocess.run(command, check=True)
        out = [COMMENT]
        for seed, effect, ticks in songs:
            # A song that nobody hears, or that is over at once, says nothing. Neither does one with a program that never
            # ends, where the device would stand still.
            for more in range(20):
                words = [str(word) for word in (seed + 1000 * more, effect, ticks)]
                try:
                    done = subprocess.run([program, *words], capture_output=True, check=True, text=True, timeout=10)
                except subprocess.TimeoutExpired:
                    continue
                if not any(line.endswith(":") for line in done.stdout.splitlines()):
                    break
            else:
                raise SystemExit(f"no song for {seed}")
            name = f"effect {effect}" if effect >= 0 else f"song {seed}"
            out.append(f"\n[{name}]\n{done.stdout}")
    text = "\n".join(line.rstrip() for line in "".join(out).splitlines())
    (folder / "flizzer_tracker.golden").write_text(text + "\n")


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
