#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our songs, Tuning Fork and DTMF Dolphin are compared with, in crates/golden/recorded/apps.

    python3 tools/codes/tones/record.py MOMENTUM MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM is what scripts/reference.sh gets, MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at
85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is needed. The songs are read by the parser of Momentum's music player,
and the tables of the two apps are printed as they are in their source.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# {what}
# Made by tools/codes/tones/record.py, from {source}.
"""
# As the compiler of the firmware has it: a number with a point is a float, also without an f.
FLAGS = ["-std=gnu11", "-O1", "-w", "-fsingle-precision-constant", "-msse2", "-mfpmath=sse"]

RTTTL = {
    "as it is most often": "Scale:d=4,o=5,b=100:c,d,8e,8f,g.,p,2a,b,c6",
    "sharps, dots and lengths": "x:d=8,o=4,b=63:a#,2f_5,1p.,16c7..,128e,4b#",
    "space and capitals": "Name with space: d=16, o=6, b=140 : C , 8D ,\tE5, P",
    "space and no commas": "x:d=4,o=5,b=120:c d e",
    "a comma at the end": "x:d=4,o=5,b=120:c,d,",
    "something after a note": "x:d=4,o=5,b=120:c-,d5!,e",
    "a note that is none": "x:d=4,o=5,b=120:c,h,d",
    "a note without a letter": "x:d=4,o=5,b=120:c,8,d",
    "too long a part": "x:d=4,o=5,b=120:c,129d",
    "too high an octave": "x:d=4,o=5,b=120:c17",
    "no notes at all": "x:d=4,o=5,b=120",
    "not a song": "Hello, there is nothing to play here",
}
FMF = {
    "in the other format": (130, 8, 5, "E6, P, E, B, 4P, E, A, G, A, E, B, P, G, A, D6, 4P, 1C#4..., 2G7."),
    "slow, with a default of none": (7, 0, 0, "4C4, 3D, 1P"),
    "a default that is needed and is none": (120, 0, 4, "C"),
}


def quote(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\t", "\\t").replace("\n", "\\n") + '"'


def run(place, program, *words):
    binary = place / program
    if not binary.exists():
        source = HERE / f"{program}.c"
        subprocess.run(["gcc", *FLAGS, source, f"-I{place}", "-lm", "-o", binary], check=True)
    return subprocess.run([binary, *words], capture_output=True, check=True, text=True).stdout


def cut(text, start, end):
    begin = text.index(start)
    return text[begin : text.index(end, begin)]


def songs(place, momentum):
    source = (momentum / "lib/music_worker/music_worker.c").read_text()
    parser = cut(source, "static bool is_digit(", "bool music_worker_load(")
    parser += cut(source, "bool music_worker_load_rtttl_from_string(", "void music_worker_set_callback(")
    (place / "parser.c").write_text(parser)
    (place / "length.c").write_text(cut(source, "float note_from_a4", "uint32_t next_tick"))
    out = [COMMENT.format(what="Songs, and the notes that Momentum's music player finds.", source="Momentum e1784e7")]
    for name, text in RTTTL.items():
        out.append(f"\n[{name}]\nformat: rtttl\ntext: {quote(text)}\n{run(place, 'songs', text)}")
    for name, (tempo, part, octave, notes) in FMF.items():
        head = f"Filetype: Flipper Music Format\nVersion: 0\nBPM: {tempo}\nDuration: {part}\nOctave: {octave}\n"
        answer = run(place, "songs", notes, str(tempo), str(part), str(octave))
        out.append(f"\n[{name}]\nformat: fmf\ntext: {quote(head + f'Notes: {notes}')}\n{answer}")
    return "".join(out)


def table(place, apps, program, folder, files, what):
    for file in files:
        (place / file).write_text((apps / folder / file).read_text())
    return COMMENT.format(what=what, source="Momentum-Apps 85b0cdb") + run(place, program)


def main(momentum, apps, folder):
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        (folder / "songs.golden").write_text(songs(place, momentum))
        headers = ["constants.h", "types.h", "notes.h", "tunings.h", "instruments.h"]
        what = "Every tuning of Tuning Fork, with its notes in hertz."
        (folder / "tuning_fork.golden").write_text(table(place, apps, "tunings", "tuning_fork", headers, what))
        what = "Every key of DTMF Dolphin. tools/codes/tones/dolphin.c says what is in the lines."
        files = ["dtmf_dolphin_data.h", "dtmf_dolphin_data.c"]
        (folder / "dtmf_dolphin.golden").write_text(table(place, apps, "dolphin", "dtmf_dolphin", files, what))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
