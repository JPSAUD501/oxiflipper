#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what Momentum's apps for the boards on the serial line do, which ours are compared with.

    python3 -m venv venv && venv/bin/pip install numpy==2.5.5 pillow==13.0.0
    venv/bin/python tools/codes/serial/record.py MOMENTUM_APPS HITHERDITHER crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and
HITHERDITHER one of github.com/hbldh/hitherdither at a116d588e7769adbf59c77ed675988c72f14a88c. gcc is needed.

The C is the one of the apps, run as it is or cut out of a file whose rest needs a Flipper. The boards are made up here,
with answers from their documents.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy
from PIL import Image

HERE = Path(__file__).parent
COMMENT = """# {what}
# Made by tools/codes/serial/record.py, from {whence}.
"""
APPS = "Momentum-Apps 85b0cdb"


def cut(source, *names):
    """The functions with these names, each up to the first brace in the first column."""
    text = source.read_text(encoding="utf-8")
    return "\n".join(re.search(rf"^(?:static |void |UHFWorkerEvent ).*\n? *\b{name}\([\s\S]*?^}}$", text, re.M)[0] for name in names)


def header(source):
    """Without what it includes, which is not there."""
    lines = source.read_text(encoding="utf-8").splitlines()
    return "\n".join(line for line in lines if not re.match(r"\s*#\s*include|\s*#pragma", line)) + "\n"


def run(place, *arguments):
    program = Path(place) / "program"
    subprocess.run(["gcc", "-std=gnu11", "-O1", "-w", *arguments, "-o", program], check=True)
    return subprocess.run([program], capture_output=True, check=True).stdout.decode()


def record_cameras(apps, folder):
    suite, mayhem, motion = (apps / name for name in ("camera_suite", "mayhem_camera", "mayhem_motion"))
    parts = {
        "SUITE": header(suite / "views/camera_suite_view_camera.h")
        + header(suite / "helpers/camera_suite_storage.h")
        + cut(
            suite / "views/camera_suite_view_camera.c",
            "get_pixel",
            "draw_image",
            "save_image_to_flipper_sd_card",
            "process_ringbuffer",
        )
        + "\n"
        + cut(suite / "helpers/camera_suite_storage.c", "camera_suite_save_settings"),
        "MAYHEM": header(mayhem / "camera.h").replace("extern", "")
        + "\n#define canvas_draw_icon(...)\n#define canvas_set_font(...)\n#define canvas_draw_str(...)\n"
        + cut(
            mayhem / "camera.c", "camera_view_draw_callback", "get_timefilename", "save_image", "process_ringbuffer"
        ),
        "TEXT": header(motion / "uart_echo.h") + cut(motion / "uart_echo.c", "uart_echo_push_to_list"),
    }
    out = [COMMENT.format(what="What the camera apps show and save of what a board sends.", whence=APPS)]
    for name, text in parts.items():
        with tempfile.TemporaryDirectory() as place:
            theirs = Path(place) / "theirs.c"
            theirs.write_text(text, encoding="utf-8")
            out.append(run(place, f"-D{name}", f'-DTHEIRS="{theirs}"', HERE / "cameras.c"))
    (folder / "cameras.golden").write_text("".join(out))


def record_dither(package, folder):
    sys.path.insert(0, str(package))
    from hitherdither.diffusion import error_diffusion_dithering
    from hitherdither.palette import Palette

    class Dots(Palette):
        """Its own last step wants an older Pillow."""

        def create_PIL_png_from_rgb_array(self, array):
            return self.image_closest_colour(array)

    width, height = 64, 24
    across = numpy.linspace(0, 255, width)
    pictures = {
        "slope": numpy.tile(across, (height, 1)),
        "flat": numpy.full((height, width), 100.0),
        "noise": numpy.random.default_rng(5).integers(0, 256, (height, width)),
    }
    whence = "hitherdither a116d58"
    out = [COMMENT.format(what="Grey pictures of 64 by 24 as dots: a set bit is dark.", whence=whence)]
    for name, picture in pictures.items():
        grey = picture.astype(numpy.uint8)
        out.append(f"\n[{name}]\ngrey: {grey.tobytes().hex().upper()}\n")
        for way in ("floyd-steinberg", "stucki", "jarvis-judice-ninke"):
            image = Image.fromarray(numpy.stack([grey] * 3, axis=2))
            dots = error_diffusion_dithering(image, Dots([0x000000, 0xFFFFFF]), way)
            assert set(dots.flat) <= {0, 1}
            out.append(f"{way}: {numpy.packbits(dots == 0).tobytes().hex().upper()}\n")
    (folder / "dither.golden").write_text("".join(out))


def record_esp(apps, folder):
    flasher = apps / "esp_flasher/lib/esp-serial-flasher"
    names = ["esp_loader", "esp_targets", "md5_hash", "protocol_serial", "protocol_uart", "slip", "esp_stubs"]
    defines = ["SERIAL_FLASHER_INTERFACE_UART=1", "MD5_ENABLED=1", "SERIAL_FLASHER_WRITE_BLOCK_RETRIES=10"]
    with tempfile.TemporaryDirectory() as place:
        talk = run(
            place,
            *(f"-D{define}" for define in defines),
            f"-I{flasher / 'include'}",
            f"-I{flasher / 'private_include'}",
            HERE / "esp.c",
            *(flasher / "src" / f"{name}.c" for name in names),
        )
    whence = f"the esp-serial-flasher in {APPS}, with a board that is made up"
    (folder / "esp_boot.golden").write_text(COMMENT.format(what="Talks with the ROM of an ESP.", whence=whence) + talk)


def record_uhf(apps, folder):
    app = apps / "simultaneous_rfid_reader"
    helpers = app / "helpers"
    whole = ["buffer.h", "uart.h", "tag.h", "module_settings.h", "module.h", "module_cmd.h", "worker.h"]
    whole += ["buffer.c", "uart.c", "tag.c", "module.c"]
    text = "".join(header(helpers / f"yrm100x_{name}") for name in whole)
    text += cut(helpers / "yrm100x_worker.c", "read_bank_till_max_length")
    text += header(helpers / "extract_tag_info.c")
    text += cut(helpers / "uart_process.c", "uart_demo_process_line")
    with tempfile.TemporaryDirectory() as place:
        theirs = Path(place) / "theirs.c"
        theirs.write_text(text, encoding="utf-8")
        talk = run(place, f'-DTHEIRS="{theirs}"', HERE / "uhf.c")
    whence = f"the Simultaneous RFID Reader in {APPS}, with readers and tags that are made up"
    (folder / "uhf.golden").write_text(COMMENT.format(what="Talks with readers of UHF tags.", whence=whence) + talk)


def main():
    apps, package, folder = map(Path, sys.argv[1:])
    record_cameras(apps, folder)
    record_dither(package, folder)
    record_esp(apps, folder)
    record_uhf(apps, folder)


if __name__ == "__main__":
    main()
