#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/nfc_maker.golden and gb_photo.golden, which our NFC Maker and GB Photo follow.

    tools/codes/nfc_files.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. nfc_maker.c and gb_photo.c build parts of the source of the apps, and say how they are asked.

A tag of NFC Maker is what the person says, and what is then in it from page 4 on, in hex:

    kind      which program makes it, as in nfc_maker.c
    with      each thing that the person says, quoted, on a line of its own and in the order of the program
    tag       the bytes

A palette of GB Photo is its short name and its colors, from the lightest to the darkest. The image is of a picture
where byte N is (7 N + 13 (N / 16)) modulo 256, with the colors of the case:

    length    of the whole file
    head      everything before the dots
    row Y     the dots of this row, from the top
"""

import subprocess
import sys
import tempfile
from pathlib import Path

COMMENT = """# {what}. tools/codes/nfc_files.py says what is in the lines.
# Made by it, from Momentum-Apps 85b0cdb.
"""

LONG = "https://example.org/" + "a-long-way-to-go/" * 14
TAGS = {
    "a device": ["bluetooth", "A4C138112233"],
    "a person": ["contact", "Ana", "Souza", "ana@example.org", "+5511999998888", "https://example.org/ana"],
    "a first name": ["contact", "Ana", "", "", "", ""],
    "a person with a long link": ["contact", "Ana", "Souza", "ana@example.org", "+5511999998888", LONG[:247]],
    "nothing": ["empty"],
    "a site": ["https", "example.org/way?to=go"],
    "an address": ["mail", "ana@example.org"],
    "a number": ["phone", "+5511999998888"],
    "a text": ["text", "The key is under the stone"],
    "a long text": ["text", ("The key is under the stone. " * 9)[:247]],
    "a link": ["url", "https://example.org/ana"],
    "a link to an app": ["url", "geo:-23.5,-46.6"],
    "a network with WPA2": ["wifi", "Garden", "under the stone", "32", "8"],
    "a network with WPA": ["wifi", "Garden", "under the stone", "2", "4"],
    "a network with WEP": ["wifi", "Garden", "stone", "4", "2"],
    "a network of a company": ["wifi", "Garden", "under the stone", "16", "8"],
    "an old network of a company": ["wifi", "Garden", "under the stone", "8", "4"],
    "an open network": ["wifi", "Garden", "", "1", "1"],
}


def quote(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def between(text, start, end):
    """The source from the only `start` to the `end` after it, which is left out."""
    assert text.count(start) == 1, start
    return start + text.split(start)[1].split(end)[0]


def build(place, source, parts):
    for name, text in parts.items():
        (place / name).write_text(text)
    program = place / source.removesuffix(".c")
    command = ["gcc", "-std=gnu11", "-O1", "-w", f"-I{place}", Path(__file__).with_name(source), "-o", program]
    subprocess.run(command, check=True)
    return program


def ask(program, *words, given=None):
    return subprocess.run([program, *words], input=given, check=True, stdout=subprocess.PIPE).stdout


def record_nfc_maker(apps, folder, place):
    source = (apps / "nfc_maker/scenes/nfc_maker_scene_save_generate.c").read_text()
    start = "static void nfc_maker_scene_save_generate_populate_ndef_buffer(NfcMaker* app) {"
    end = "static void nfc_maker_scene_save_generate_populate_device_mful"
    program = build(place, "nfc_maker.c", {"nfc_maker_ndef.c": between(source, start, end)})
    out = [COMMENT.format(what="What NFC Maker puts on a tag")]
    for name, (kind, *words) in TAGS.items():
        lines = [f"kind: {kind}", *(f"with: {quote(word)}" for word in words)]
        out.append("\n".join(["", f"[{name}]", *lines, f"tag: {ask(program, kind, *words).hex()}", ""]))
    (folder / "nfc_maker.golden").write_text("".join(out))


def record_gb_photo(apps, folder, place):
    app = apps / "malveke_gb_photo"
    settings = (app / "scenes/boilerplate_scene_settings.c").read_text()
    names = between(settings, "const char* const palette_text[57]", "const char* const info_text")
    chosen = between(
        settings, "static void boilerplate_scene_settings_set_palette", "static void boilerplate_scene_settings_set_info"
    )
    header = (app / "malveke_gb_photo.h").read_text()
    end = "} BoilerplatePaletteState;"
    palettes = "typedef enum {" + header.split(end)[0].rsplit("typedef enum {", 1)[1] + end
    image = (app / "views/boilerplate_scene_1.c").read_text().split("void save_image")[1]
    image = between(image, "bmp_init(bmp, WIDTH, HEIGHT);", "storage_file_write(file, bmp")
    parts = {
        "bmp.h": (app / "helpers/bmp.h").read_text(),
        "bmp.c": (app / "helpers/bmp.c").read_text(),
        "gb_photo_palettes.h": palettes,
        "gb_photo_settings.c": names + chosen,
        "gb_photo_image.c": image,
    }
    program = build(place, "gb_photo.c", parts)
    out = [COMMENT.format(what="The colors of [GB] Photo, and an image that it makes")]
    for at in range(57):
        name, colors = ask(program, str(at)).decode().splitlines()
        out.append(f"\n[palette {at}]\nname: {quote(name)}\ncolors: {colors}\n")
    picture = bytes((7 * at + 13 * (at // 16)) % 256 for at in range(3584))
    made = ask(program, "1", "image", given=picture)
    out.append(f"\n[image with palette 1]\nlength: {len(made)}\nhead: {made[:54].hex()}\n")
    for row in (0, 13, 111):
        start = 54 + 384 * row
        out.append(f"row {row}: {made[start : start + 384].hex()}\n")
    (folder / "gb_photo.golden").write_text("".join(out))


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory() as place:
        record_nfc_maker(apps, folder, Path(place))
        record_gb_photo(apps, folder, Path(place))
