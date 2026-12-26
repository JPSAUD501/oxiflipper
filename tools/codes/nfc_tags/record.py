#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/nfc_maker_tags.golden: the files of the tags that NFC Maker makes.

    python3 -I tools/codes/nfc_tags/record.py MOMENTUM_APPS

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4. The oracle
(tools/oracle) has to have its Momentum, by fetch.sh.

A case is a tag with one of the messages of nfc_maker.golden:

    tag       as our app calls it
    message   the case of nfc_maker.golden that says what is on it
    file      the file that Momentum saves, quoted. Chance gives 1, 2, 3 and so on for the number of the tag
"""

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
RECORDED = ROOT / "crates/golden/recorded/apps"
COMMENT = """# The files of the tags that NFC Maker makes. tools/codes/nfc_tags/record.py says what is in the lines.
# Made by it, from Momentum-Apps 85b0cdb.
"""
TAGS = {
    "NTAG 413 DNA": ("CardNtag413DNA", ["a number"]),
    "NTAG 424 DNA": ("CardNtag424DNA", ["a number"]),
    "DESFire": ("CardMfDesfire", ["a number", "a person with a long link"]),
    "Type 4 Tag": ("CardType4Generic", ["a number", "a person with a long link"]),
    "SLIX": ("CardSlix", ["a number", "a network with WPA2"]),
    "SLIX-S": ("CardSlixS", ["a number", "a network with WPA2"]),
    "SLIX-L": ("CardSlixL", ["a number"]),
    "SLIX2": ("CardSlix2", ["a number", "a long text"]),
}


def between(text, start, end):
    """The source from the only `start` to the `end` after it, which is left out."""
    assert text.count(start) == 1, start
    return start + text.split(start)[1].split(end)[0]


def cut(app):
    function = "static void nfc_maker_scene_save_generate_populate_device_"
    source = (app / "scenes/nfc_maker_scene_save_generate.c").read_text()
    cards = (app / "nfc_maker.h").read_text().split("} Card;")[0].rsplit("typedef enum {", 1)[1]
    slix = between(source, function + "slix(", "void nfc_maker_scene_save_generate_submenu_callback")
    return f"typedef enum {{{cards}}} Card;\n" + between(source, function + "t4t(", function) + slix


def messages():
    cases = (RECORDED / "nfc_maker.golden").read_text().split("\n[")[1:]
    named = (case.split("]\n", 1) for case in cases)
    return {name: fields.rsplit("tag: ", 1)[1].strip() for name, fields in named}


def main():
    oracle = ROOT / "target/oracle"
    place = oracle / "objects/nfc_tags"
    place.mkdir(parents=True, exist_ok=True)
    (place / "cut.h").write_text(cut(Path(sys.argv[1]) / "nfc_maker"))
    make = ["make", "-j8", "-C", ROOT / "tools/oracle", "-f", "../codes/nfc_tags/Makefile", "nfc_tags"]
    subprocess.run(make, check=True)
    said, out = messages(), [COMMENT]
    for tag, (card, names) in TAGS.items():
        for name in names:
            file = subprocess.run([oracle / "nfc_tags", card, said[name]], check=True, stdout=subprocess.PIPE).stdout
            text = file.decode("ascii").replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
            out.append(f'\n[{tag}, {name}]\ntag: {tag}\nmessage: {name}\nfile: "{text}"\n')
    (RECORDED / "nfc_maker_tags.golden").write_text("".join(out))


main()
