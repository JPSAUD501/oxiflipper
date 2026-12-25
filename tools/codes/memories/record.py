#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what crates/flash-chips and crates/avr are compared with, in crates/golden/recorded/apps.

    python3 tools/codes/memories/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. The sources of the two apps run as they are, over chips that are made up here.
"""

import json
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
                asked = f"text: {json.dumps(words[1])}\n" if words[0] == "hex" else ""
                out.append(f"\n[{case}]\n{asked}{answer}")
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

        page = bytes(range(128))
        across = bytes(255 - value for value in range(128))
        said = [
            "3020", "3020", "3120", "418020", "418120", "418220", "419320", "418920",
            # ATmega328P: pages of 128 bytes, 1024 bytes of EEPROM and 32768 of flash.
            "42" "8600000101010103ffffffff" "0080" "0400" "00008000" "20", "450504d7c20020",
            "5020", "7520", "565000000020", "56ac80000020", "5020",
            "55000020", f"64008046{page.hex()}20", "7400804620",
            # From the middle of a page to the middle of the next one.
            "55600020", f"64008046{across.hex()}20", f"64000446{page[:4].hex()}20",
            "55000020", "7401004620", "7400804620",
            "55040020", f"64000545{page[1:6].hex()}20", "7400084520", "7400045820",
            "20", "3031", "5320", "5355", "5120", "5120", "3020",
        ]  # fmt: skip
        good = ":100000000C9434000C943E000C943E000C943E0082\r\n:00000001FF\r\n"
        texts = [
            good, good.lower(), good.replace("\r", ""), "; a note :020000040001F9\r\n" + good, good.split("\n")[0] + "\n",
            good.replace("82\r", "83\r"), good.replace("0C94", "0G94", 1), good.replace("3E0082", ""), "a note\r\n" + good,
        ]  # fmt: skip
        jobs = [
            ("enter", "ATmega328P", 1000000, 1000000),
            ("enter", "ATmega328P", 250000, 400000),
            ("enter", "ATmega328P", 1000, 1000),
            ("enter", "ATmega328P", 0, 5000),
            ("detect", "ATmega328P", "62D9FFFF"),
            ("detect", "ATtiny13A", "6AFF00FF"),
            ("detect", "ATtiny10", "FF0000FF"),
            ("read", "ATtiny13A", "6AFF00FF"),
            ("read", "ATtiny441", "62DFFFFC"),
            ("segments", "ATmega2560"),
            ("write", "ATtiny13A", 1024),
            ("write", "ATmega8", 1000),
            ("fuses", "ATmega328P", "62D9FFFF", "FFDEFDCF"),
            ("fuses", "ATtiny13A", "6AFF00FF", "7AFF00FF"),
        ]
        record(
            "AVR chips",
            "avr",
            join(apps / "avr_isp", AVR),
            [
                ("table", ["table"]),
                *((" ".join(map(str, words)), words) for words in jobs),
                *((f"hex {at}", ["hex", text]) for at, text in enumerate(texts)),
                ("serial ATmega328P", ["serial", "ATmega328P", *said]),
            ],
        )


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
