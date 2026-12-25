#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what crates/flash-chips and crates/avr are compared with, in crates/golden/recorded/apps.

    python3 tools/codes/memories/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. The sources of the two apps run as they are, over chips that are made up here.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# {name}. tools/codes/memories/{file}.c says what is in the lines.
# Made by tools/codes/memories/record.py, from Momentum-Apps 85b0cdb.
"""
# What the apps leave without a value is zero, so that it comes out the same each time.
FLAGS = ["-std=gnu11", "-O1", "-w", "-fsigned-char", "-ftrivial-auto-var-init=zero"]

FLASH = [
    "spi_mem_chip.h", "spi_mem_chip_i.h", "spi_mem_tools.h", "spi_mem_worker.h", "spi_mem_worker_i.h",
    "../../spi_mem_files.h",
    "spi_mem_chip_arr.c", "spi_mem_chip.c", "spi_mem_tools.c", "spi_mem_worker_modes.c",
]  # fmt: skip
AVR = [
    "lib/driver/avr_isp_chip_arr.h", "lib/driver/avr_isp_spi_sw.h", "lib/driver/avr_isp_prog_cmd.h",
    "lib/driver/avr_isp_prog.h", "helpers/avr_isp.h", "helpers/avr_isp_types.h", "helpers/avr_isp_worker_rw.h",
    "helpers/flipper_i32hex_file.h",
    "lib/driver/avr_isp_chip_arr.c", "helpers/avr_isp.c", "lib/driver/avr_isp_prog.c",
    "helpers/flipper_i32hex_file.c", "helpers/avr_isp_worker_rw.c",
]  # fmt: skip


def join(folder, files):
    """The sources one after the other, each once, and without what they include."""
    lines = []
    for file in files:
        text = (folder / file).read_text(errors="replace")
        lines += [line for line in text.splitlines() if not line.startswith(("#include", "#pragma once"))]
        # Two files of the AVR app give another value to one name.
        lines += ["#undef TAG", "#undef AVR_ISP_PROG_TX_RX_BUF_SIZE"]
    return "\n".join(lines) + "\n"


def main(apps, folder):
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)

        def record(name, file, source, cases):
            (place / "app.h").write_text(source)
            program = place / file
            subprocess.run(["gcc", *FLAGS, HERE / f"{file}.c", f"-I{place}", f"-I{HERE}", "-o", program], check=True)
            out = [COMMENT.format(name=name, file=file)]
            for case, words in cases:
                words = [str(word) for word in words]
                answer = subprocess.run([program, *words], capture_output=True, check=True, text=True).stdout
                out.append(f"\n[{case}]\n{answer}")
            text = "\n".join(line.rstrip() for line in "".join(out).splitlines())
            (folder / f"{file}.golden").write_text(text + "\n")

        # Chips that write 256, 128 and 32 bytes at once.
        jobs = [
            ("detect", "W25Q80BL", 0, 0),
            ("read", "AT25DN256", 0, 2),
            ("read", "AT25DN256", 0, 0, "gone", 40),
            ("verify", "W25Q80BL", 10000, 0),
            ("verify", "W25Q80BL", 8192, 0, "other"),
            ("erase", "W25Q80BL", 0, 7),
            ("write", "W25Q80BL", 8192, 3),
            ("write", "M25P10", 4096, 1),
            ("write", "MX25L5121E", 4096, 0),
        ]
        source = join(apps / "spi_mem_manager/lib/spi", FLASH)
        # The app looks for a row of zeros at the end of its table, and forgot to write one.
        last = "SPIMemChipVendorXMC, SPIMemChipWriteModePage}};"
        assert source.count(last) == 1
        source = source.replace(last, last.replace("}};", "}, {0}};"))
        record(
            "Memory chips",
            "flash",
            source,
            [("table", ["table"]), *((" ".join(map(str, words)), words) for words in jobs)],
        )


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
