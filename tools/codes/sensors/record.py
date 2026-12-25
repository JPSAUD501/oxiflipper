#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our sensors are compared with, crates/golden/recorded/apps/unitemp.golden.

    python3 tools/codes/sensors/record.py MOMENTUM_APPS MOMENTUM crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, MOMENTUM is
.reference/momentum, and gcc is needed. All of Unitemp but its screens is built as it is, over the stand-ins of
firmware.h and unitemp.c, which also says what the lines of a chip mean. The search of the 1-Wire bus is Momentum's, and
the distance is from the app HC-SR04.
"""

import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# What Unitemp 1.6 makes of the sensors that tools/codes/sensors/record.py has. unitemp.c beside
# it says what the lines of a chip are. Made from Momentum-Apps 85b0cdb and from Momentum mntm-012.
"""
# As the compiler of the firmware has it: a number with a point is a float, also without an f. What only the screens
# need is not there, and is never called.
FLAGS = ["-std=gnu11", "-O1", "-w", "-fpermissive", "-fsingle-precision-constant", "-msse2", "-mfpmath=sse"]
LINK = ["-lm", "-no-pie", "-Wl,--unresolved-symbols=ignore-all"]


def between(text, start, end):
    at = text.index(start)
    return text[at : text.index(end, at)]


def build(place, apps, momentum):
    unitemp = apps / "unitemp"
    sources = [unitemp / "Sensors.c", unitemp / "unitemp.c"]
    sources += sorted(unitemp.glob("interfaces/*.c")) + sorted(unitemp.glob("sensors/*.c"))
    for source in [*unitemp.glob("*.[ch]"), *unitemp.glob("*/*.[ch]")]:
        for header in re.findall(r"^#include <(.*)>", source.read_text(), re.MULTILINE):
            if header not in ("stdio.h", "stdlib.h", "string.h"):
                (place / header).parent.mkdir(parents=True, exist_ok=True)
                (place / header).write_text('#include "firmware.h"\n')
    host = (momentum / "lib/one_wire/one_wire_host.c").read_text()
    sonar = (apps / "hc_sr04/hc_sr04.c").read_text()
    (place / "parts.c").write_text(
        '#include "firmware.h"\ntypedef struct OneWireHostTimings OneWireHostTimings;\n'
        + between(host, "struct OneWireHost {", "OneWireHost* onewire_host_alloc")
        + "OneWireHost* onewire_host_alloc(const GpioPin* pin) { return malloc(sizeof(OneWireHost)); }\n"
        + between(host, "void onewire_host_reset_search", "void onewire_host_set_overdrive")
        + between(sonar, "float hc_sr04_us_to_m", "static void hc_sr04_measure")
    )
    program = place / "unitemp"
    folders = [f"-I{place}", f"-I{HERE}", f"-I{unitemp}"]
    sources += [HERE / "unitemp.c", place / "parts.c"]
    subprocess.run(["gcc", *FLAGS, *folders, *sources, *LINK, "-o", program], check=True)
    return program


def crc8(data, start=0xFF):
    for byte in data:
        start ^= byte
        for _ in range(8):
            start = (start << 1 ^ (0x31 if start & 0x80 else 0)) & 0xFF
    return start


def dallas(data):
    crc = 0
    for byte in data:
        for bit in range(8):
            crc = crc >> 1 ^ (0x8C if (crc ^ byte >> bit) & 1 else 0)
    return data + bytes([crc])


def modbus(data):
    crc = 0xFFFF
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = crc >> 1 ^ (0xA001 if crc & 1 else 0)
    return data + struct.pack("<H", crc)


def address_of(start):
    return dallas(bytes.fromhex(start)).hex().upper()


def words(*numbers, start=0xFF):
    """Each with its checksum after it, as Sensirion does it."""
    return b"".join((word := struct.pack(">H", number)) + bytes([crc8(word, start)]) for number in numbers)


def broken(data):
    return data[:-1] + bytes([data[-1] ^ 1])


def bits20(first, second):
    """Two numbers of 20 bits."""
    return (first << 20 | second).to_bytes(5, "big")


def has(**answers):
    return [f"has {key.strip('_') or '-'} {answer.hex()}" for key, answer in answers.items()]


def lengths(data, low=50, zero=26, one=70):
    bits = [data[at // 8] >> (7 - at % 8) & 1 for at in range(len(data) * 8)]
    return ["lengths 80 80 " + " ".join(f"{low} {one if bit else zero}" for bit in bits)]


def dht(*data):
    return lengths(bytes([*data, sum(data) & 0xFF]))


def sensors():
    """The name of a case, the line of the file, and the chip."""
    # On one wire. The first of the DHT22 is the example of its datasheet, 65.2 % and 35.1 °C.
    yield "DHT11", "DHT11 0 13", dht(55, 0, 24, 0)
    yield "DHT11 with tenths", "DHT11 0 13", dht(40, 0, 24, 5)
    yield "DHT11 below zero", "DHT11 0 13", dht(80, 0, 5, 0x81)
    yield "DHT11 with a wrong checksum", "DHT11 0 13", lengths(bytes([55, 0, 24, 0, 80]))
    yield "DHT11 that is not there", "DHT11 0 13", []
    yield "DHT12", "DHT12 0 2", dht(56, 8, 26, 6)
    yield "DHT21", "DHT21 0 17", dht(0x02, 0x92, 0x01, 0x0D)
    yield "DHT22", "DHT22 0 17", dht(0x02, 0x8C, 0x01, 0x5F)
    yield "DHT22 below zero", "DHT22 0 17", dht(0x02, 0x8C, 0x80, 0x65)
    yield "DHT22 copy below zero", "DHT22 0 17", dht(0x02, 0x8C, 0xFF, 0x9B)
    yield "DHT22 with a slow clock", "DHT22 0 17", lengths(bytes([0x02, 0x8C, 0x01, 0x5F, 0xEE]), 58, 32, 82)
    yield "AM2320", "AM2320 0 6", dht(0x01, 0xF4, 0x00, 0xFA)

    # On I2C.
    am2320 = modbus(bytes.fromhex("030401F400FA"))
    yield "AM2320_I2C", "AM2320_I2C 0 B8", has(_030004=am2320)
    yield "AM2320_I2C below zero", "AM2320_I2C 0 B8", has(_030004=modbus(bytes.fromhex("030401F48065")))
    yield "AM2320_I2C with a wrong checksum", "AM2320_I2C 0 B8", has(_030004=broken(am2320))
    yield "AM2320_I2C that is not there", "AM2320_I2C 0 B8", []
    aht = bytes([0x18]) + bits20(0x8CCCD, 0x60000)
    aht += bytes([crc8(aht)])
    yield "DHT20", "DHT20 0 70", has(_=b"\x18", _AC3300=aht)
    registers = has(_1B0000=b"\x18\x12\x34", _1C0000=b"\x18\x56\x78", _1E0000=b"\x18\x9A\xBC")
    yield "DHT20 that is not ready", "DHT20 0 70", has(_=b"\x08", _AC3300=aht) + registers
    yield "DHT20 with a wrong checksum", "DHT20 0 70", has(_=b"\x18", _AC3300=broken(aht))
    yield "AHT10", "AHT10 0 72", has(_=b"\x18", _AC3300=aht)
    yield "AHT10 without a checksum", "AHT10 0 70", has(_=b"\x18", _AC3300=aht[:-1] + b"\xff")
    # The two examples of its datasheet for the checksum.
    yield "HTU21x", "HTU21x 0 80", has(_F3=words(0x683A, start=0), _F5=words(0x4E85, start=0))
    yield "HTU21x cold and wet", "HTU21x 0 80", has(_F3=words(0x2F00, start=0), _F5=words(0xC802, start=0))
    yield "HTU21x with a wrong checksum", "HTU21x 0 80", has(
        _F3=broken(words(0x683A, start=0)), _F5=words(0x4E85, start=0)
    )
    # Unitemp fetches what nobody measured, and a chip that measures once is asked with another command.
    for name, numbers in (("", (0x6666, 0x8000)), (" cold and wet", (0x2000, 0xFFFF))):
        yield f"SHT30{name}", "SHT30 0 8A", has(_E000=words(*numbers), _2400=words(*numbers))
        yield f"GXHT30{name}", "GXHT30 0 88", has(_E000=words(*numbers))
    # The examples of its datasheet.
    for number in ("7F00", "7D00", "1900", "0020", "0000", "FFE0", "E700", "C900"):
        yield f"LM75 with {number}", "LM75 0 9E", has(_00=bytes.fromhex(number))
    yield "LM75 with bits that do not count", "LM75 0 90", has(_00=bytes.fromhex("E71F"))
    hdc = has(_FF=b"\x10\x50", _00=b"\x66\x66", _01=b"\x80\x00")
    yield "HDC1080", "HDC1080 0 80", hdc
    yield "HDC1080 that is another chip", "HDC1080 0 80", ["has FF 5449", *hdc[1:]]
    # The numbers of the datasheet, and a cold day.
    factory = struct.pack(">3h3H5h", 408, -72, -14383, 32741, 32757, 23153, 6190, 4, -32768, -8711, 2868)
    for name, temperature, pressure in (("", 27898, 23843), (" on a cold day", 26010, 23000)):
        yield f"BMP180{name}", "BMP180 0 EE", [
            *has(_D0=b"\x55", _AA=factory, _F6=bytes(3)),
            f"turns F42E F6 {struct.pack('>HB', temperature, 0).hex()}",
            f"turns F4F4 F6 {struct.pack('>HB', pressure, 0).hex()}",
        ]
    # The numbers of the datasheet of the BMP280, and those of the humidity from a real BME280. The first of the two has
    # the same number in both halves of the byte that H4 and H5 share, and Unitemp takes the wrong one for H5.
    factory = struct.pack(
        "<H2hH8h", 27504, 26435, -1000, 36477, -10685, 3024, 2855, 140, -7, 15500, -14600, 6000
    )
    state = b"\x00\x4F\x90"
    warm = (415148 << 4).to_bytes(3, "big") + (519888 << 4).to_bytes(3, "big")
    cold = (415148 << 4).to_bytes(3, "big") + (400000 << 4).to_bytes(3, "big")
    yield "BMP280", "BMP280 0 EC", has(_D0=b"\x58", _88=factory, _F3=state, _F7=warm + b"\x80\x00")
    yield "BMP280 on a cold day", "BMP280 0 EE", has(_D0=b"\x58", _88=factory, _F3=state, _F7=cold + b"\x80\x00")
    for name, shared, damp in (("", 0x22, 0x6B00), (" with a wrong half", 0x2D, 0x6B00), (" in dry air", 0x22, 0x4000)):
        humid = struct.pack("<h5B", 367, 0, 19, shared, 3, 30)
        yield f"BME280{name}", "BME280 0 EC", has(
            _D0=b"\x60", _88=factory, _A1=b"\x4B", _E1=humid, _F2=b"\x01", _F3=state, _F7=warm + struct.pack(">H", damp)
        )
    yield "BME280 that is a BMP280", "BME280 0 EC", has(_D0=b"\x58", _88=factory, _F3=state, _F7=warm + b"\x80\x00")
    # Numbers as those that a real one has. No datasheet of Bosch has an example for the BME680.
    first = bytearray(25)
    struct.pack_into("<hb", first, 1, 26469, 3)
    struct.pack_into("<Hhb", first, 5, 36565, -10499, 88)
    struct.pack_into("<hhbb", first, 11, 6761, -123, 40, 30)
    struct.pack_into("<hhB", first, 19, -1400, -2650, 30)
    h1, h2 = 772, 1026
    shared = (h2 & 15) << 4 | h1 & 15
    rest = struct.pack("<3B3bBbH", h2 >> 4, shared, h1 >> 4, 0, 45, 20, 120, -100, 26041) + bytes(6)
    for name, temperature, pressure, damp in (
        ("", 487000, 338000, 21000),
        (" on a cold day", 380000, 330000, 27000),
        (" in very wet air", 487000, 338000, 40000),
    ):
        measured = (pressure << 4).to_bytes(3, "big") + (temperature << 4).to_bytes(3, "big") + struct.pack(">H", damp)
        yield f"BME680{name}", "BME680 0 EE", has(
            _D0=b"\x61", _89=bytes(first), _E1=rest, _72=b"\x00", _74=b"\x4C", _F4=b"\x01\x01", _1D=bytes(2) + measured
        )
    # An interval that is already right is not told again, so the second one has another.
    air = b"".join(words(*struct.unpack(">2H", struct.pack(">f", number))) for number in (439.09, 27.2, 48.8))
    for name, interval, correction in (("", 2, 1), (" that was told something else", 5, 0)):
        yield f"SCD30{name}", "SCD30 0 C2", has(
            _4600=words(interval), _5306=words(correction), _0202=words(1), _0300=air
        )
    yield "SCD30 with a wrong checksum", "SCD30 0 C2", has(
        _4600=words(2), _5306=words(1), _0202=words(1), _0300=broken(air)
    )
    # The example of its datasheet: 500 ppm, 25 °C and 37 %.
    air = words(0x01F4, 0x6667, 0x5EB9)
    yield "SCD40", "SCD40 0 C4", has(_E4B8=words(0x8006), _EC05=air)
    yield "SCD40 with a wrong checksum", "SCD40 0 C4", has(_E4B8=words(0x8006), _EC05=broken(air))

    # On SPI. The table of the datasheet of the MAX31855, and for each fault its bit.
    for number in ("6400", "3E80", "064C", "0190", "0000", "FFFC", "FFF0", "F060"):
        yield f"MAX31855 with {number}", "MAX31855 0 4", [f"spi {number}1900"]
    for name, number in (
        ("that has no thermocouple", "01911901"),
        ("with a short to ground", "01911902"),
        ("with a short to the supply", "01911904"),
        ("with two faults", "01911903"),
        ("that is not there", "FFFFFFFF"),
    ):
        yield f"MAX31855 {name}", "MAX31855 0 4", [f"spi {number}"]
    for number in ("0320", "7FF8", "0008"):
        yield f"MAX6675 with {number}", "MAX6675 0 2", [f"spi {number}"]
    yield "MAX6675 that has no thermocouple", "MAX6675 0 2", ["spi 0004"]
    yield "MAX6675 that is not there", "MAX6675 0 2", ["spi FFFF"]

    # On 1-Wire. The tables of the datasheets of the DS18B20 and the DS18S20, both with their alarm at 75 and 70.
    def chip(family, number, bits, right=True):
        address = dallas(bytes.fromhex(family + "FF641E821603"))
        memory = dallas(struct.pack("<h", number) + bytes([0x4B, 0x46, bits, 0xFF, 0x0C, 0x10]))
        return address.hex().upper(), [f"chip {address.hex()} {(memory if right else broken(memory)).hex()}"]

    for number in (0x07D0, 0x0550, 0x0191, 0x00A2, 0x0008, 0, -0x0008, -0x00A2, -0x0191, -0x0370):
        address, lines = chip("28", number, 0x7F)
        yield f"DS18B20 with {number & 0xFFFF:04X}", f"Dallas 0 17 {address}", lines
    for number in (0x00AA, 0x0032, 0x0001, 0, -0x0001, -0x0032, -0x006E):
        address, lines = chip("10", number, 0xFF)
        yield f"DS18S20 with {number & 0xFFFF:04X}", f"Dallas 0 17 {address}", lines
    address, lines = chip("22", 0x0191, 0x7F)
    yield "DS1822", f"Dallas 0 7 {address}", lines
    address, lines = chip("28", 0x0190, 0x1F)
    yield "DS18B20 with 9 bits", f"Dallas 0 7 {address}", lines
    address, lines = chip("28", 0x0191, 0x7F, False)
    yield "DS18B20 with a wrong checksum", f"Dallas 0 7 {address}", lines
    yield "DS18B20 that is not there", f"Dallas 0 7 {address}", []


LISTS = {
    "with some of each": "Kitchen DHT22 -5 13\n"
    f"Attic Dallas 0 17 {address_of('28FF641E821603')}\n"
    "Out?side BME280 0 EC\nOven MAX31855 20 4\n",
    "with two on a bus": f"a Dallas 0 17 {address_of('28FF641E821603')}\n"
    f"b Dallas -20 17 {address_of('10FF641E821603')}\n",
    "with one on a pin of I2C": "x DHT11 0 16\ny MAX6675 0 2\n",
    "with addresses that cannot be": "a LM75 0 FF\nb SHT30 0 8A\nc BMP180 0 0\n",
    "with a long name": "ABCDEFGHIJ AM2320_I2C 7 B8\n",
    "with lines that are no sensor": "a DHT22 0 13\nb NTC 0 2\n\nc DHT22 0 1\nd DHT22 1 14\n",
}
SETTINGS = {
    "new": "INFINITY_BACKLIGHT 1\nTEMP_UNIT 0\nPRESSURE_UNIT 0\nHEAT_INDEX 0\n",
    "all others": "INFINITY_BACKLIGHT 0\nTEMP_UNIT 1\nPRESSURE_UNIT 3\nHEAT_INDEX 1\n",
    "of an older version": "INFINITY_BACKLIGHT 0\nTEMP_UNIT 1\n",
    "in another order": "PRESSURE_UNIT 2\nSOMETHING 5\nTEMP_UNIT 1\n",
}
BUSES = {
    "nobody": [],
    "one": ["28FF641E821603"],
    "five": ["28FF641E821603", "28FF641E821604", "10A0B0C0D0E0F0", "22000000000001", "28010000000000"],
}


def main(apps, momentum, folder):
    with tempfile.TemporaryDirectory() as place:
        program = build(Path(place), apps, momentum)
        out = []

        def record(case, fields, lines, *asked):
            text = "".join(f"{line}\n" for line in lines)
            asked = [program, *map(str, asked)]
            answer = subprocess.run(asked, input=text, capture_output=True, check=True, text=True).stdout
            out.append("\n".join([f"[{case}]", *fields, answer]))

        def quoted(text):
            return ['read: "' + text.replace("\n", "\\n") + '"'], [f"file {line}" for line in text.splitlines()]

        def shown(lines):
            return [line.replace(" ", ": ", 1) for line in lines], lines

        record("kinds", [], [], "kinds")
        for case, line, chip in sensors():
            record(case, *shown([f"file x {line}", *chip]), "measure")
        for case, text in LISTS.items():
            record(f"list {case}", *quoted(text), "list")
        for case, text in SETTINGS.items():
            record(f"settings {case}", *quoted(text), "settings")
        for case, addresses in BUSES.items():
            chips = [f"chip {address_of(address)} 00" for address in addresses]
            record(f"search {case}", *shown(chips), "search")
        for temperature, humidity, pressure in ((30, 50, 100000), (35, 75, 95000), (41.5, 20, 108500), (20, 50, 30000)):
            fields = [f"temperature: {temperature}", f"humidity: {humidity}", f"pressure: {pressure}"]
            record(f"units at {temperature}", fields, [], "units", temperature, humidity, pressure)
        for us in (0, 150, 1000, 5814, 23200):
            record(f"echo {us}", [], [], "distance", us)
        (folder / "unitemp.golden").write_text(COMMENT + "\n" + "\n".join(out))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
