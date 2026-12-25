#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what crates/chips is compared with, in crates/golden/recorded/apps.

    python3 tools/codes/chips/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc of
version 13 or later is needed. The drivers are the whole sources of the apps, over a chip that each program here plays.
From what is mixed with a screen, only the functions that count something are taken.
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# {name}. tools/codes/chips/{program} says what is in the lines.
# Made by tools/codes/chips/record.py, from Momentum-Apps 85b0cdb.
"""
# As the compiler of the firmware has it: a number with a point is a float, also without an f.
FLAGS = ["-O1", "-w", "-fpermissive", "-fsingle-precision-constant", "-msse2", "-mfpmath=sse"]
# What calls the firmware and is not used here is left out.
FLAGS += ["-ffunction-sections", "-Wl,--gc-sections"]
HEADERS = ["furi.h", "furi_hal.h", "furi_hal_i2c.h", "furi_hal_gpio.h", "furi_hal_resources.h", "furi_hal_i2c_types.h"]
HEADERS += ["storage/storage.h", "gui/gui.h", "toolbox/saved_struct.h"]


def function(path, name):
    """A function as it is in the source, from the line that names it to the brace that ends it."""
    return re.search(rf"^[^\n#]*\b{name}\([^;]*?\) {{\n.*?^}}\n", path.read_text(), re.M | re.S)[0]


def between(path, start, end):
    text = path.read_text()
    first = text.index(start)
    return text[first : text.index(end, first)]


def main(apps, folder):
    wii = apps / "wiiec"
    air = apps / "airmouse"
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        for header in HEADERS:
            (place / header).parent.mkdir(exist_ok=True)
            (place / header).write_text('#include "firmware.h"\n')

        def record(golden, name, program, folders, cut="", sources=()):
            (place / "cut.c").write_text(cut)
            language = ["-std=gnu2x"] if program.endswith(".c") else ["-std=gnu++20"]
            compiler = "gcc" if program.endswith(".c") else "g++"
            where = [f"-I{path}" for path in (place, HERE, *folders)]
            subprocess.run(
                [compiler, *language, *FLAGS, *where, HERE / program, *sources, "-lm", "-o", place / "program"],
                check=True,
            )
            cases = subprocess.run([place / "program"], capture_output=True, check=True, text=True).stdout
            (folder / f"{golden}.golden").write_text(COMMENT.format(name=name, program=program) + cases)

        ina = apps / "ina_meter"
        cut = function(ina / "app.c", "app_restart_sensor_driver")
        record("ina_meter", "The INA Meter", "ina.c", [ina, ina / "sensor"], cut)

        light = apps / "lightmeter"
        view = light / "gui/views/main_view.c"
        numbers = between(view, "const int iso_numbers", "struct MainView")
        (place / "numbers.c").write_text('#include "lightmeter_config.h"\n' + numbers)
        cut = function(light / "lightmeter.c", "lightmeter_app_set_config")
        record("lightmeter", "The Lightmeter", "light.c", [light, light / "lib/BH1750", light / "lib/MAX44009"], cut)

        uv = apps / "uv_meter_as7331"
        harm = function(uv / "views/uv_meter_data.cpp", "uv_meter_data_calculate_effective_results")
        cut = f"UVMeterEffectiveResults\n{harm}"
        record("uv_meter_as7331", "The UV Meter", "as7331.cpp", [uv], cut)

        record("fm_radio", "The FM Radio", "radio.c", [apps / "fm_radio/TEA5767"])
        cut = between(apps / "fm_transmitter/radio.c", "typedef struct {\n    const char* name;", "// Типы")
        record("fmtx", "The FM Transmitter", "fmtx.c", [], cut)

        nunchuk = wii / "wii_ec_nunchuck.c"
        classic = wii / "wii_ec_classic.c"
        cut = function(wii / "wii_anal_lcd.c", "showJoy")
        cut += function(nunchuk, "nunchuck_decode") + function(nunchuk, "nunchuck_calib")
        cut += between(nunchuk, "#define aw", "//+===") + function(nunchuk, "nunchuck_showAcc")
        cut += function(classic, "classic_decode") + function(classic, "classic_calib")
        cut += function(classic, "classic_show_")
        # What is drawn is only told apart by its name.
        images = sorted(set(re.findall(r"\bimg_\w+", cut)))
        (place / "images.c").write_text("".join(f"static const image_t {image};\n" for image in images))
        record("wii_ec_anal", "The Wii EC Analyser", "wii.c", [wii], cut)

        tracking = air / "tracking"
        record("air_mouse_sensors", "The sensors of the Air Mouse", "imu.c", [tracking, air])
        sources = sorted(path for path in tracking.rglob("*.cc") if path.name != "main_loop.cc")
        record("air_mouse", "The pointer of the Air Mouse", "pointer.cc", [tracking], sources=sources)

        module = apps / "vgm_air_mouse"
        record("vgm_air_mouse", "The VGM Air Mouse", "module.c", [module, module / "sensors"])


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
