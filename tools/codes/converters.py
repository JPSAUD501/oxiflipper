#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our converters are compared with, in crates/golden/recorded/apps.

    python3 tools/codes/converters.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. What works something out is cut from the source of each app and goes into converters.c as it is.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
MADE = "# Made by tools/codes/converters.py, from Momentum-Apps 85b0cdb.\n"
# As the compiler of the firmware has it: a number with a point is a float, also without an f.
FLAGS = ["-std=gnu11", "-O1", "-w", "-fsingle-precision-constant", "-msse2", "-mfpmath=sse"]

KEYS = [("cyfral", key) for key in ["0000", "FFFF", "A35C", "1234", "0F82", "5AA5"]]
KEYS += [("metakom", key) for key in ["274B8D12", "00000000", "FF010203"]]

ODE = "E, E, F, G, G, F, E, D, C, C, D, E, E., 8D, 2D"
SONGS = {
    "a tune": (120, 4, 5, ODE),
    "slower, and lower": (75, 4, 3, ODE),
    "every note of it": (140, 8, 4, "C, C#, D, D#, E, F, F#, G, G#, A, A#, B, P"),
    "each octave": (120, 4, 4, "A0, A1, A2, A3, A4, A5, A6, A7, A8"),
    "each length": (120, 4, 5, "1G, 2G, 4G, 8G, 16G, 32G"),
    "a point before and after the octave": (100, 4, 5, "8F#.6, 8F#6., 8F#., 2P., 4e6, 16g#4"),
    "a whole note, which needs many lines": (60, 1, 5, "B"),
    "a pause has one pulse or a few": (240, 4, 5, "P, 1P, 16P, 32P"),
}

LISTS = ["DC69660F12", "0000000000", "FFFF123456"]

RECORDINGS = {
    "a remote": "361 -1068 1097 -354 363 -1066 361 -1070 1095 -358 1091 -360 361 -11380",
    "a long silence": "-64000 500 -500 1000 -1000 32700",
    "one pulse": "250",
}

# Frequency, bits, pulse, baud, repeats, delay and key. Momentum's app drops what is left of a millisecond before it
# adds the times, so those that are sent again last for whole ones.
CODES = {
    "a gate": (433920000, 24, 400, 0, 0, 0, "000000000095D5D4"),
    "315 MHz, Manchester": (315000000, 64, 250, 2000, 4, 10, "0123456789ABCDEF"),
    "868 MHz, NRZ": (868350000, 40, 500, 1980, 0, 0, "A41F035C77"),
    "3-PWM": (390000000, 36, 500, 6000, 2, 50, "0111111122"),
    "4-PWM that is not quite": (302757000, 12, 250, 15960, 0, 0, "0ABC"),
    "no baud, sent again": (433420000, 20, 250, 0, 5, 30, "0F0F0F"),
    "nothing but a frequency": (928000000, 0, 0, 0, 0, 0, ""),
}


def quote(text):
    plain = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\r", "\\r")
    return f'"{plain}"'


def between(text, start, end):
    """What is from one mark up to the other, which are both there once."""
    assert text.count(start) == 1, start
    text = text[text.index(start) :]
    return text[: text.index(end)]


def build(place, apps):
    # On the chip an uint32_t is a long, and here it is not.
    def source(name):
        return re.sub(r"%(-?)l([ud])", r"%\1\2", (apps / name).read_text())

    ways = source("ibutton_converter/utils/ibutton_converter_utils.c")
    (place / "ways.h").write_text("\n".join(line for line in ways.splitlines() if not line.startswith("#include")))
    song = source("fmf_to_sub/app.c")
    (place / "notes.h").write_text(between(song, "        // process the notes", "        furi_string_free(tmp_string);"))
    generator = source("em4100_generator/key_generator.c")
    (place / "list.h").write_text(between(generator, "        if(ok) {", "        storage_file_close(file);"))
    analyzer = source("sub_analyzer/sub_analyzer.c")
    recording = between(analyzer, "            int positive_count = 0;", "        } else {\n            // Protocol file")
    (place / "recording.h").write_text(recording)
    calculations = between(analyzer, "        // Frequency calculations", "        furi_string_free(raw_data);")
    (place / "calculations.h").write_text(calculations)
    program = place / "converters"
    subprocess.run(["gcc", *FLAGS, HERE / "converters.c", f"-I{place}", "-lm", "-o", program], check=True)
    return program


def main(apps, folder):
    with tempfile.TemporaryDirectory() as place:
        program = build(Path(place), apps)

        def ask(*words):
            answer = subprocess.run([program, *map(str, words)], capture_output=True, check=True)
            return answer.stdout.decode()

        def write(name, comment, cases):
            text = "".join(f"\n[{case}]\n" + "".join(f"{line}\n" for line in lines) for case, lines in cases)
            comment = "".join(f"# {line}\n" for line in comment)
            (folder / f"{name}.golden").write_text(comment + MADE + text)

        def facts(text):
            """Its lines, without those that are only over others."""
            lines = [line.strip() for line in text.splitlines()]
            return [line for line in lines if ": " in line]

        keys = [(f"{kind} {key}", [f"key: {key}", *ask("key", kind, key).splitlines()]) for kind, key in KEYS]
        write("ibutton-converter", ["Each way to turn a key into a Dallas one."], keys)

        songs = []
        for case, (beats, duration, octave, notes) in SONGS.items():
            lines = ask("song", beats, duration, octave, notes).strip().splitlines()
            short = []
            for line in lines:
                pulses = line.removeprefix("RAW_Data:").split()
                assert all(pulses[at] == pulses[at % 2] for at in range(len(pulses))) and len(pulses) % 2 == 0
                if pulses:
                    assert pulses[1] == f"-{pulses[0]}"
                    short.append(f"{pulses[0]}x{len(pulses) // 2}")
                else:
                    short.append("nothing")
            head = [f"tempo: {beats} {duration} {octave}", f"notes: {notes}"]
            songs.append((case, [*head, f"lines: {' '.join(short)}"]))
        comment = ["The pulses of a song. 500x3 is a line with 500 -500 500 -500 500 -500. The tempo is the beats in a"]
        comment += ["minute, and the duration and the octave of a note that does not say them."]
        write("fmf-to-sub", comment, songs)

        lists = [(key, [f"list: {quote(ask('list', key))}"]) for key in LISTS]
        write("em4100-generator", ["The file with the codes for a card."], lists)

        counted = [(case, [f"pulses: {text}", *facts(ask("recording", text))]) for case, text in RECORDINGS.items()]
        names = "frequency bits pulse baud repeats delay".split()
        for case, words in CODES.items():
            given = [f"{name}: {word}" for name, word in zip(names, words)]
            counted.append((case, [*given, *([f"key: {words[6]}"] if words[6] else []), *facts(ask("code", *words))]))
        comment = ["What is worked out of a recording, and of a code. The key goes in without the spaces that it has in a"]
        comment += ["file: Momentum's app counts those as well, and so gives wrong numbers for every key."]
        write("sub-analyzer", comment, counted)


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
