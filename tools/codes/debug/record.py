#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what crates/swd is compared with, in crates/golden/recorded/apps.

    python3 tools/codes/debug/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. Free-DAP is compiled as it is. Of SWD Probe it is everything but the display, with one word changed: its log for
the computer hands a va_list to a function that wants the numbers themselves, and writes an address in their place.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
FLAGS = ["-std=gnu11", "-O1", "-w"]
MADE = "# Made by tools/codes/debug/record.py, from Momentum-Apps 85b0cdb.\n"

DAP = """# Packets of a computer to Free-DAP, as DAP Link has it, with the chip of tools/codes/debug/chip.h on the wire.
# chip: pulses when the line changes hands, whether a word follows what was not taken, how often it is busy, missing.
# wire: one sign for each pulse. For SWD 0 and 1 are what we put on the line, and l and h what was there when we let go.
# For JTAG it is a digit: TMS, twice TDI, and four times TDO.
"""
SCRIPTS = """# Scripts of SWD Probe, with the chip of tools/codes/debug/chip.h.
# setup: what a person answers, and whether the chip calculates with fractions.
"""


def without_includes(path):
    return "\n".join(line for line in path.read_text().splitlines() if not line.startswith("#include"))


def build(place, name):
    program = place / name
    command = ["gcc", *FLAGS, f"-I{HERE}", f"-I{place}", HERE / f"{name}.c", "-lm", "-o", program]
    subprocess.run(command, check=True)
    return program


def answer(program, *words):
    return subprocess.run([program, *map(str, words)], capture_output=True, check=True, text=True).stdout


def write(path, comment, cases):
    text = comment + MADE + "".join(f"\n[{name}]\n{body}" for name, body in cases)
    path.write_text("\n".join(line.rstrip() for line in text.splitlines()) + "\n")


# Packets

def words(*values):
    return b"".join(value.to_bytes(4, "little") for value in values).hex()


def read(register, port=False):
    return f"{register | 2 | port:02x}"


def put(register, value, port=False):
    return f"{register | port:02x}" + words(value)


def match(register, value, port=False):
    return f"{register | 0x12 | port:02x}" + words(value)


def mask(value):
    return "20" + words(value)


def transfer(*requests, place=0):
    return f"05{place:02x}{len(requests):02x}" + "".join(requests)


def block(request, count, *values, place=0):
    return f"06{place:02x}{count:02x}00{request:02x}" + words(*values)


POWER = 0x50000000
SELECT, CONTROL, BUFFER = 8, 4, 12
WIDTH, ADDRESS, DATA = 0, 4, 12
ROW, WORD = 0x23000012, 0x23000002
RAM, FLASH, NOWHERE = 0x20000000, 0x08000000, 0x40000000
RESET = "1240" + "ff" * 7 + "00"
SWITCH = ["1238" + "ff" * 7, "12109ee7", RESET]
WAKE = [transfer(read(0)), transfer(put(CONTROL, POWER), read(CONTROL))]


def dap(program):
    def case(name, requests, turn=1, always=0, busy=0, missing=0, lengths=""):
        chip = f"chip: {turn} {always} {busy} {missing}\n"
        return name, chip + answer(program, turn, always, busy, missing, lengths, *requests)

    asks = [f"00{what:02x}" for what in [*range(1, 11), 0xF0, 0xF1, 0xFB, 0xFC, 0xFD, 0xFE, 0xFF]]
    yield case("who it is", asks)
    yield case(
        "small things",
        ["010001", "010100", "010201", "0201", "03", "0200", "0202", "0203", "09f401", "0900ff", "07", "1100093d00", "80"]
        + [ "81", "9f", "17", "1b", "7e", "7f", "a0", "fe", "ff", "20"],
    )
    yield case("no port", [transfer(read(0)), block(2, 1), "0800" + words(1), "1d0108ff", "140108ff", "1600"])

    memory = [
        transfer(put(SELECT, 0), put(WIDTH, ROW, True), put(ADDRESS, RAM, True)),
        block(DATA | 1, 14, *(0x01020304 * i for i in range(14))),
        transfer(put(ADDRESS, RAM, True), read(DATA, True)),
        transfer(*[read(DATA, True)] * 5, read(CONTROL), read(DATA, True), read(ADDRESS, True)),
        block(DATA | 3, 15),
        block(CONTROL | 2, 3),
        transfer(put(ADDRESS, RAM + 8, True), read(DATA, True), put(ADDRESS, RAM + 16, True), read(DATA, True)),
    ]
    identity = [transfer(put(SELECT, 0xF0), read(12, True), read(8, True)), transfer(put(SELECT, 0))]
    compare = [
        transfer(mask(0xF0000000), match(CONTROL, 0xF0000000)),
        "0400640003" + "00",
        transfer(match(CONTROL, 0x10000000), read(0)),
        transfer(mask(0xFFFFFFFF), put(ADDRESS, RAM + 4, True), match(ADDRESS, RAM + 4, True), read(0)),
        transfer(match(ADDRESS, 0, True)),
        transfer(mask(0)),
        transfer(),
    ]
    # After it nothing is taken until the error is cleared.
    error = [
        transfer(put(ADDRESS, NOWHERE, True), put(DATA, 1, True)),
        transfer(read(CONTROL)),
        transfer(put(SELECT, 0), read(0)),
        "0800" + words(0x1E),
        transfer(read(CONTROL), put(SELECT, 0)),
    ]
    sequences = [
        "13" + "00",
        RESET,
        "1d03" + "08a5" + "a6" + "01" + "00",
        "1d01" + "80",
        "1220" + "00000000",
    ]
    swd = ["0201", *SWITCH, *WAKE, *memory, *identity, *compare, *error, *sequences]
    yield case("swd", swd)
    busy = ["0201", *SWITCH, *WAKE, *memory, *identity]
    yield case("swd busy", busy, busy=2)
    yield case("swd busy too long", ["0201", "0400020000" + "00", *SWITCH, *WAKE, *memory[:1]], busy=5)
    for turn in range(1, 5):
        for always in range(2):
            how = f"13{always << 2 | turn - 1:02x}"
            name = f"swd turn {turn}{' always' if always else ''}"
            idle = "0403640064" + "00"
            requests = ["0201", how, idle, *SWITCH, *WAKE, *memory[:4], *error]
            yield case(name, requests, turn=turn, always=always, busy=1)
    yield case("swd missing", ["0201", *SWITCH, transfer(read(0), read(0))], missing=1)

    for lengths in ["4", "54", "45", "548", "448"]:
        place = lengths.index("4")
        at = {"place": place}
        shape = f"15{len(lengths):02x}" + "".join(f"0{length}" for length in lengths)
        requests = [
            "0202",
            "1205ff",
            "120100",
            shape,
            *(f"16{other:02x}" for other in range(len(lengths) + 1)),
            transfer(put(CONTROL, POWER), read(CONTROL), read(CONTROL), **at),
            transfer(put(SELECT, 0), put(WIDTH, ROW, True), put(ADDRESS, RAM, True), **at),
            block(DATA | 1, 6, *(0x81020304 + i for i in range(6)), **at),
            transfer(put(ADDRESS, RAM, True), read(DATA, True), read(DATA, True), read(CONTROL), **at),
            block(DATA | 3, 4, place=place),
            block(CONTROL | 2, 2, place=place),
            transfer(mask(0xFFFFFFFF), match(ADDRESS, RAM + 28, True), **at),
            f"08{place:02x}" + words(0x1E),
            "1403" + "4203" + "8155" + "0a5501",
            "1402" + "8a5502" + "c001020304050607" + "08",
            "1401" + "0100",
            transfer(read(0), place=7),
            "0300",
        ]
        yield case(f"jtag {' '.join(lengths)}", requests, lengths=lengths)
    slow = ["0202", "1205ff", "120100", "150104", "0402640064" + "00"]
    slow += [transfer(put(CONTROL, POWER)), transfer(put(ADDRESS, RAM, True), read(ADDRESS, True))]
    yield case("jtag busy", slow, busy=2, lengths="4")
    yield case("jtag too many", ["0202", "1509" + "04" * 9])


# Scripts. Each has files of its own, of which the first one is run.

BASIC = """# Reads and writes.
ap_select 0
mem_write 0x20000000 0xdeadbeef
mem_read 0x20000000
mem_read 536870912
mem_ldmst 0x20000000 0x00001234 0xFFFF0000
mem_read 0x20000000

mem_read 0x08000010
mem_write 0x20000ffc 1
mem_read 0xE000ED00
core_cpuid
"""
PORTS = """dp_read 0
dp_read 1 0
dp_read 1 1
dp_read 1 2
dp_read 1 3
dp_read 1 4
ap_read 0xFC
ap_read 0xF8
ap_read 0
ap_write 0x20000040 4
ap_write 0x55AA55AA 0xC
ap_read 4
ap_read 0xC
dp_write 0x010000F0 2
dp_read 1
dp_write 0x00000002 2
dp_read 1
mem_read 0x20000040
ap_select 1
ap_read 0xFC
ap_read 0xF8
"""
JUMP = """beep 1
goto there
beep 0
mem_write 0x20000000 1
.label here
mem_write 0x20000004 2
.label there
mem_write 0x20000008 3
"""
CALLS = """swd_idle_bits 4
max_tries 3
call "second one"
mem_read 0x30000000
beep 0
"""
SECOND = """# It begins with one try, and stops here.
errors ignore
mem_read 0x40000000
errors fail
call third
beep 1
"""
THIRD = "mem_write 0x20000000 7\nmem_read 0x20000000\n"
TALK = """message 0 "gonna call call_test_2" dialog
message 1500 Hello
status 0
message 20 "not shown"
status 1
# "a quote in a comment
message 0 "is it still here" dialog
"""
CORE = """core_reg_get 0
errors ignore
core_regs
core_step
errors fail
core_halt
core_reg_get 15
core_step
core_reg_get 15
core_reg_set 3 0x11223344
core_reg_get 3
core_reg_get 0x40
core_reg_set 0x5F 77
core_reg_get 0x5F
core_regs
core_continue
"""
SETTINGS = """swd_idle_bits 33
swd_idle_bits 12
swd_clock_delay 2000000
swd_clock_delay 100
max_tries 0
max_tries 3
block_size 2
mem_read 0x30000000
mem_read 0x20000000
"""


def dump(where, length, flags="", size=256, tries=1):
    return f"max_tries {tries}\nblock_size {size}\nmem_dump /ext/out.bin {where} {length} {flags}\nbeep 0\n"


def scripts(program):
    def case(name, *files, yes=1, has_float=1):
        with tempfile.TemporaryDirectory() as card:
            folder = Path(card) / "ext"
            folder.mkdir()
            shown = f"setup: {yes} {has_float}\n"
            for file, text in files:
                (folder / file).write_text(text)
                quoted = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
                shown += f'script: {file} "{quoted}"\n'
            return name, shown + answer(program, "script", card, f"/ext/{files[0][0]}", yes, has_float)

    def one(name, text, **how):
        return case(name, ("a.swd", text), **how)

    yield one("basic", BASIC)
    yield one("ports", PORTS)
    yield one("all ports", "status 0\nap_scan\nap_select 0\nmem_read 0x08000000\n")
    yield one("no port", "beep 0\nap_select 3\nbeep 1\n")
    yield one("jump", JUMP)
    yield case("calls", ("a.swd", CALLS), ("second one.swd", SECOND), ("third.swd", THIRD))
    yield case("calls what fails", ("a.swd", "beep 1\n\ncall b\nbeep 0\n"), ("b.swd", "\n\nmem_read 0x40000000\nbeep 1\n"))
    yield one("talk", TALK)
    yield one("talk no", TALK, yes=0)
    yield one("core", CORE.replace("core_reg_get 0\n", "", 1))
    yield one("core runs", CORE)
    yield one("core without fractions", "core_halt\ncore_regs\ncore_reg_get 0x40\n", has_float=0)
    yield one("settings", SETTINGS)
    yield one("unknown", "beep 0\nblink 3\n")
    yield one("nothing there", "abort\nmem_read 0x40000000\nbeep 0\n")
    yield one("nothing there ignored", "errors ignore\nmem_read 0x40000000\nmem_read 0x08000000\n")
    yield one("dump", dump("0x08000000", "0x400"))
    yield one("dump words", dump("0x08000100", 32, size=4))
    yield one("dump past the end", dump("0x08000F00", "0x200"))
    yield one("dump with holes", dump("0x08000F00", "0x200", 1))
    yield one("dump a part", dump("0x08000F00", "0x200", 2, size=128, tries=2))
    yield one("dump nothing", dump("0x40000000", "0x200", 2))


def main(apps, folder):
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        link = apps / "dap_link"
        (place / "dap.c.inc").write_text((link / "lib/free-dap/dap.c").read_text())
        (place / "dap.h").write_text((link / "lib/free-dap/dap.h").read_text())
        (place / "usb_winusb.h").write_text((link / "usb/usb_winusb.h").read_text())
        usb = (link / "usb/dap_v2_usb.c").read_text()
        start, end = usb.index("#define HID_EP_IN"), usb.index("typedef struct {\n    FuriSemaphore*")
        (place / "usb.c.inc").write_text(usb[start:end])
        cases = [*dap(build(place, "dap")), ("usb", answer(build(place, "usb")))]
        write(folder / "dap.golden", DAP, cases)

        swd = apps / "swd_probe"
        source = without_includes(swd / "swd_probe_app.c")
        display = source.index("/************************** UI functions")
        loop, talk = source.index("static void app_init("), source.index("static bool swd_message_process(AppFSM* ctx) {")
        source = source[:display] + source[loop:talk]
        wrong = "furi_string_cat_printf(buffer, format, argp)"
        assert source.count(wrong) == 1
        source = source.replace(wrong, "furi_string_cat_vprintf(buffer, format, argp)")
        names = (swd / "jep106.c").read_text().replace('#include "jep106.h"', "")
        (place / "jep106.inc").write_text((swd / "jep106.inc").read_text())
        parts = ["swd_probe_app.h", "adi.h"]
        parts = [without_includes(swd / part) for part in parts]
        (place / "probe.c.inc").write_text("\n".join([*parts, source, names, without_includes(swd / "adi.c")]))
        probe = build(place, "probe")
        write(folder / "swd_scripts.golden", SCRIPTS, scripts(probe))
        pairs = [(clock, data) for clock in range(8) for data in range(8) if clock != data]
        cases = [(f"find {clock} {data}", answer(probe, "find", clock, data)) for clock, data in pairs]
        cases += [("inside", answer(probe, "list")), ("names", answer(probe, "names"))]
        write(folder / "swd_chips.golden", "# What SWD Probe finds on its pins and in the chip there, and its names.\n", cases)


if __name__ == "__main__":
    apps, folder = map(Path, sys.argv[1:])
    folder.mkdir(parents=True, exist_ok=True)
    main(apps, folder)
