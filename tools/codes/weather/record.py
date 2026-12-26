#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what our weather and tire sensors are compared with, in crates/golden/recorded/apps/weather.golden.

    python3 tools/codes/weather/record.py MOMENTUM MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM is what scripts/reference.sh fetches. MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at
85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is needed. The decoders are the whole C of the two apps, over the
stand-ins in tools/codes/weather.

The apps cannot send, so this makes the signals, from the lengths that each decoder describes. The field that proves a
message is found by asking the C with every value it can have, so no sum is worked out twice.
"""

import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# What Weather Station and TPMS Reader hear in a signal, and the file that they save for each message.
# "file" has the fields of the app. Where there is "celsius" (in tenths) and "humidity", the C misses a message, and they
# say what is in it. "saved" is a file that Momentum has for the same signal.
# Made by tools/codes/weather/record.py, from Momentum-Apps 85b0cdb and Momentum e1784e7.
"""
FLAGS = ["-std=gnu11", "-O1", "-w", "-funsigned-char", "-fshort-enums", "-fsingle-precision-constant", "-msse2"]
FLAGS += ["-mfpmath=sse"]
FORWARDED = [
    "furi.h",
    "furi_hal.h",
    "core/check.h",
    "locale/locale.h",
    "lib/flipper_format/flipper_format.h",
    "lib/flipper_format/flipper_format_i.h",
    "lib/toolbox/stream/stream.h",
]
BLOCKS = ["const.h", "decoder.h", "decoder.c", "encoder.h", "encoder.c", "math.h", "math.c"]
TAKEN = ["lib/subghz/types.h", "lib/subghz/registry.h", "lib/subghz/protocols/base.h", "lib/subghz/protocols/base.c"]
TAKEN += [f"lib/subghz/blocks/{name}" for name in BLOCKS]
TAKEN += [f"lib/toolbox/{name}" for name in ("manchester_decoder.h", "manchester_decoder.c", "level_duration.h")]
SAMPLES = "applications/debug/unit_tests/resources/unit_tests/subghz"


def build(place, momentum, apps):
    def put(path, content):
        path = place / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)

    for path in TAKEN:
        put(path, (momentum / path).read_bytes())
    for path in FORWARDED:
        put(path, f'#include "{HERE.resolve()}/firmware.h"\n'.encode())
    put("lib/subghz/environment.h", b'#include "registry.h"\n')
    for app, header in (("weather_station", "weather_station_app_i.h"), ("tpms_reader", "tpms_app_i.h")):
        for path in (*(apps / app / "protocols").iterdir(), *(apps / app / "helpers").glob("*_types.h")):
            put(f"{app}/{path.parent.name}/{path.name}", path.read_bytes())
        put(f"{app}/{header}", b"#include <lib/subghz/registry.h>\n")
    program = place / "sensors"
    sources = [HERE / "sensors.c", *place.rglob("*.c")]
    folders = [f"-I{folder}" for folder in (place, place / "lib/subghz", HERE)]
    subprocess.run(["gcc", *FLAGS, *folders, *sources, "-lm", "-o", program], check=True)
    return program


# --- Signals: lists of pulses, positive when high


def times(count, *pair):
    return list(pair) * count


def cells(bits, zero, one):
    return [pulse for bit in bits for pulse in (one if bit == "1" else zero)]


def halves(bits, half, first_of_one=1):
    """Each bit is half high and half low."""
    signal = []
    for bit in bits:
        first = half * first_of_one * (1 if bit == "1" else -1)
        signal += [first, -first]
    return signal


def join(signal):
    joined = []
    for pulse in signal:
        if joined and (joined[-1] > 0) == (pulse > 0):
            joined[-1] += pulse
        else:
            joined.append(pulse)
    return joined


def between_pauses(bits, pause, zero, one, high=500, end=None):
    end = end or (high, -pause)
    message = [high, -pause] + cells(bits, (high, -zero), (high, -one)) + list(end)
    return message + message


def turned_digits(bits):
    return "".join(bits[at : at + 4][::-1] for at in range(0, len(bits), 4))


def twice(bits):
    """Each bit is sent turned around first."""
    return "".join("01" if bit == "1" else "10" for bit in bits)


def oregon_v1(bits):
    preamble = times(11, 1465, -1465) + [1465, -4395, 5860]
    if bits[0] == "0":
        message = [-5180] + halves("0" + bits[1:], 1465)
    else:
        rest = "".join("10"[int(bit)] for bit in bits[1:])
        # The low half that would come first is not there, and all others are the other way around.
        message = [-5180] + halves("0" + rest, 1465)[1:]
    return join(preamble + message + [-12000]) * 2


def wendox(bits):
    message = cells(bits, (1955, -5865), (5865, -1955))
    return (times(10, 1955, -5865) + message[:-1] + [-20000]) * 2


SIGNALS = {
    "inFactory-TH": lambda bits: (
        times(4, 1000, -1000) + [500, -8000] + cells(bits, (500, -2000), (500, -4000)) + [500, -16000]
    )
    * 2,
    "ThermoPRO-TX4": lambda bits: between_pauses(bits, 9000, 2000, 4000),
    "Nexus-TH": lambda bits: between_pauses(bits, 4000, 1000, 2000),
    "GT-WT02": lambda bits: between_pauses(bits, 9000, 2000, 4000),
    "GT-WT03": lambda bits: (times(4, 855, -855) + cells(bits, (285, -570), (570, -285))) * 2 + [855, -855],
    "Acurite-606TX": lambda bits: between_pauses(bits, 8500, 2000, 4000),
    "Acurite-609TXC": lambda bits: between_pauses(bits, 8500, 1000, 2000),
    "Acurite-986": lambda bits: (times(4, 1750, -1750) + cells(bits, (520, -550), (520, -1050)) + [520, -5000]) * 2,
    "LaCrosse_TX": lambda bits: (cells(bits, (1300, -1000), (550, -1000))[:-1] + [-30000]) * 2,
    "TX141THBv2": lambda bits: (times(4, 832, -832) + cells(bits, (208, -417), (417, -208))) * 2 + [832, -832],
    "Oregon2": lambda bits: join(halves(twice("1" * 16 + "0101" + turned_digits(bits)), 490) + [-9000]) * 2,
    "Oregon3": lambda bits: join(halves("1" * 28 + "0101" + turned_digits(bits), 490) + [-9000]) * 2,
    "Acurite 592TXR": lambda bits: (times(4, 600, -600) + cells(bits, (200, -400), (400, -200)) + [200, -2200]) * 2,
    "Ambient_Weather": lambda bits: join(halves("00" + "1" * 10 + "01" + bits, 500) + [-9000]) * 2,
    "Solight TE44": lambda bits: between_pauses(bits, 3900, 980, 1960, 490, (490, -490)),
    "Auriol HG06061": lambda bits: between_pauses(bits, 4000, 1000, 2000),
    "Oregon-v1": oregon_v1,
    "TX8300": lambda bits: (
        [3880, -5820 if bits[0] == "1" else -3880]
        + cells(bits[1:], (1940, -1940), (1940, -3880))
        + [1940, -11000]
    )
    * 2,
    "Wendox W6726": wendox,
    "Auriol AHFL": lambda bits: between_pauses(bits, 9000, 2000, 4000),
    "Kedsum-TH": lambda bits: between_pauses(bits, 8000, 2000, 4000),
    "EMOS E601x": lambda bits: (times(3, 1820, -260) + cells(bits, (260, -800), (800, -260))) * 2 + [1820, -260],
    "Acurite 5n1": lambda bits: (times(4, 600, -600) + cells(bits, (200, -400), (400, -200)) + [200, -2200]) * 2,
    "Bresser-3CH": lambda bits: (times(4, 750, -750) + cells(bits, (250, -500), (500, -250))) * 2 + [750, -750],
    "Vauno-EN8822C": lambda bits: between_pauses(bits, 7760, 1940, 3880),
    "BL999": lambda bits: between_pauses(bits, 9000, 1850, 3900, 550),
    "Schrader GG4": lambda bits: join([480] + halves("000" + bits, 120) + [-9000]) * 2,
}


# --- Messages


def put(*fields):
    """A number made of values and the lowest bit of each."""
    return sum(value << place for value, place in fields)


def signed(number, bits=12):
    return number & (1 << bits) - 1


def decimal(number, digits):
    """One decimal digit in each four bits."""
    return int(str(number).zfill(digits), 16)


def turned(number, bits):
    return int(format(number, f"0{bits}b")[::-1], 2)


def even(number, bit, places):
    """Sets a bit when the bits in these places would not be even without it."""
    return number | (bin(number >> places[0] & (1 << places[1]) - 1).count("1") & 1) << bit


class Weather:
    """What a sensor could say, a different thing each time."""

    def __init__(self, name, at, go=0):
        self.any = random.Random(f"{name} {at} {go}")
        self.id = self.any.randrange(1, 256)
        self.celsius = self.any.randrange(-390, 0) if at % 3 == 1 else self.any.randrange(0, 500)
        self.fahrenheit = self.any.randrange(-390, 0) if at % 3 == 1 else self.any.randrange(0, 1300)
        self.humidity = self.any.randrange(20, 80) if at != 5 else 9
        self.is_low = at % 2
        self.is_pressed = at // 2 % 2
        self.channel = at % 3
        self.at = at

    def bits(self, count):
        return self.any.getrandbits(count)


def lacrosse(w):
    is_humidity = w.at % 2
    value = w.humidity * 10 if is_humidity else w.celsius + 500
    digits = decimal(value, 3)
    # The first two digits come again.
    fields = [(0xA, 36), (0xE if is_humidity else 0, 32), (w.id >> 1, 25), (digits, 12), (digits >> 4, 4)]
    return put(*fields)


def acurite_592txr(w):
    value = w.celsius + 1000
    fields = [(3 - w.channel, 54), (w.bits(14), 40), (1 - w.is_low, 38), (0x04, 32), (w.humidity, 24)]
    return even(put(*fields, (value >> 7, 16), (value & 0x7F, 8)), 31, (8, 32))


def acurite_5n1(w):
    value = w.fahrenheit + 400
    wind = w.bits(6) if w.at else 0
    fields = [(3 - w.channel, 62), (w.bits(14), 48), (1 - w.is_low, 46), (0x38, 40), (wind >> 3, 32), (wind & 7, 28)]
    return even(put(*fields, (value >> 7, 24), (value & 0x7F, 16), (w.humidity, 8)), 15, (8, 40))


def tx8300(w):
    fields = [(decimal(w.humidity, 2), 24), (w.is_low, 22), (w.channel, 20), (w.celsius < 0, 19), (w.bits(7), 12)]
    first = put(*fields, (decimal(abs(w.celsius), 3), 0))
    return put((first, 40), (first ^ 0xFFFFFFFF, 8))


def oregon(w, sensor, more):
    """The digits of the values, the lowest one first, and then their sum."""
    channel = 1 << w.channel if more != 28 else w.channel + 1
    common = put((sensor, 16), (channel, 12), (w.id, 4), (w.is_low << 2, 0))
    if not more:
        return format(common, "032b")
    tens, ones, tenths = str(abs(w.celsius)).zfill(3)
    digits = [int(digit, 16) for digit in format(common, "08x")]
    digits += [int(tenths), int(ones), int(tens), 8 if w.celsius < 0 else 0]
    if more > 16:
        digits += [w.humidity % 10, w.humidity // 10]
    if more != 16:
        digits.append(4)
    total = sum(digits)
    digits += [total & 0xF] if more == 24 else [total & 0xF, total >> 4 & 0xF]
    return "".join(format(digit, "04b") for digit in digits)


def oregon2(w):
    kinds = [(0xEC40, 16), (0x1D20, 24), (0x1D20, 24), (0x9CD3, 16), (0xDCD3, 16), (0x1A2D, 0)]
    return oregon(w, *kinds[w.at])


def oregon_v1_message(w):
    value = put((w.id & 0xF, 0), (w.channel, 6), (decimal(abs(w.celsius), 3), 8), (w.celsius < 0, 21), (w.is_low, 23))
    # The first bit on the air is the lowest one of the id.
    return turned(value | w.at % 2, 32)


def kedsum(w):
    value = w.fahrenheit + 900
    fields = [(value >> 8, 16), (value >> 4 & 0xF, 20), (value & 0xF, 24), (w.humidity & 0xF, 12), (w.humidity >> 4, 8)]
    return put((w.id, 32), (0 if w.is_low else 2, 30), (w.channel, 28), *fields)


def emos(w):
    wind = (w.bits(6), 8 * 3), (w.bits(4), 4 * 5)
    fields = [(0xAAA583, 96), (w.id, 88), (w.channel + 1, 52), (signed(w.celsius), 40), (w.humidity, 32)]
    return put(*fields, *(wind if w.at else ()), (1 - w.is_low, 18))


def bl999(w):
    fields = [(w.id >> 4, 0), (w.id & 0xC | [0, 2, 1][w.channel], 4), (w.is_low, 8), (signed(w.celsius), 12)]
    return turned(put(*fields, (signed(w.humidity - 100, 8), 24)), 36)


# The bits of a message, the message, and how many bits prove it, with the lowest of them. No sensor has two such fields.
MESSAGES = {
    "inFactory-TH": (
        40,
        lambda w: put(
            (w.id, 32), (w.is_low, 26), (w.fahrenheit + 900, 12), (decimal(w.humidity, 2), 4), (w.channel + 1, 0)
        ),
        (4, 28),
    ),
    "ThermoPRO-TX4": (
        37,
        lambda w: put(
            (9 if w.at % 2 else 6, 33),
            (w.id, 25),
            (w.is_low, 24),
            (w.is_pressed, 23),
            (w.channel, 21),
            (signed(w.celsius), 9),
            (w.humidity, 1),
        ),
        None,
    ),
    "Nexus-TH": (
        36,
        lambda w: put(
            (w.id, 28), (1 - w.is_low, 27), (w.channel, 24), (signed(w.celsius), 12), (0xF, 8), (w.humidity, 0)
        ),
        None,
    ),
    "GT-WT02": (
        37,
        lambda w: put(
            (w.id, 29),
            (w.is_low, 28),
            (w.is_pressed, 27),
            (w.channel, 25),
            (signed(w.celsius), 13),
            (w.humidity if w.at else 110, 6),
        ),
        (6, 0),
    ),
    "GT-WT03": (
        41,
        lambda w: put(
            (w.id, 33),
            (w.humidity if w.at else 110, 25),
            (w.is_low, 24),
            (w.is_pressed, 23),
            (w.channel, 21),
            (signed(w.celsius), 9),
        ),
        (8, 1),
    ),
    "Acurite-606TX": (32, lambda w: put((w.id, 24), (w.is_low, 23), (signed(w.celsius), 8)), (8, 0)),
    "Acurite-609TXC": (
        40,
        lambda w: put((w.id, 32), (w.is_low, 31), (2, 28), (signed(w.celsius), 16), (w.humidity, 8)),
        (8, 0),
    ),
    "Acurite-986": (
        40,
        lambda w: put(
            (turned(abs(w.fahrenheit) // 11 | (w.fahrenheit < 0) << 7, 8), 32),
            (w.bits(16), 16),
            (w.channel % 2, 15),
            (w.is_low, 14),
        ),
        (8, 0),
    ),
    "LaCrosse_TX": (44, lacrosse, (4, 0)),
    "TX141THBv2": (
        40,
        lambda w: put(
            (w.id, 32),
            (w.is_low, 31),
            (w.is_pressed, 30),
            (w.channel, 28),
            (w.celsius + 500, 16),
            (w.humidity, 8),
        ),
        (8, 0),
    ),
    "Oregon2": (0, oregon2, None),
    "Oregon3": (0, lambda w: oregon(w, 0xF824, 28), None),
    "Acurite 592TXR": (56, acurite_592txr, (8, 0)),
    "Ambient_Weather": (
        48,
        lambda w: put(
            (0x45, 40),
            (w.id, 32),
            (w.is_low, 31),
            (w.bits(3), 28),
            (w.fahrenheit + 400, 16),
            (w.humidity, 8),
        ),
        (8, 0),
    ),
    "Solight TE44": (
        36,
        lambda w: put((w.id, 28), (1 - w.is_low, 27), (w.channel, 24), (signed(w.celsius), 12), (0xF, 8)),
        (8, 0),
    ),
    "Auriol HG06061": (
        37,
        lambda w: put(
            (w.id >> 2, 31),
            (w.is_low, 30),
            (w.channel, 25),
            (signed(w.celsius), 13),
            (0xE, 8),
            (w.humidity, 1),
        ),
        None,
    ),
    "Oregon-v1": (32, oregon_v1_message, (8, 0)),
    "TX8300": (72, tx8300, (8, 0)),
    "Wendox W6726": (
        29,
        lambda w: put(
            (w.id >> 4 | 0x10, 24),
            (w.celsius >= 0, 23),
            (w.celsius if w.celsius >= 0 else w.celsius + 500, 14),
            (w.is_low, 6),
        ),
        (4, 0),
    ),
    "Auriol AHFL": (
        42,
        lambda w: put(
            (w.id, 34),
            (w.is_low, 33),
            (w.is_pressed, 32),
            (w.channel, 30),
            # Below zero the C misses most of them.
            (abs(w.celsius), 18),
            (w.humidity, 11),
            (4, 6),
        ),
        (6, 0),
    ),
    "Kedsum-TH": (42, kedsum, (4, 0)),
    "EMOS E601x": (120, emos, (8, 8)),
    "Acurite 5n1": (64, acurite_5n1, (8, 0)),
    "Bresser-3CH": (
        40,
        lambda w: put(
            (w.id, 32),
            (w.is_low, 31),
            (w.is_pressed, 30),
            (w.channel + 1, 28),
            (w.fahrenheit + 900, 16),
            (w.humidity, 8),
        ),
        (8, 0),
    ),
    "Vauno-EN8822C": (
        42,
        lambda w: put((w.id, 34), (w.is_low, 33), (w.channel, 30), (signed(w.celsius), 18), (w.humidity, 11)),
        (6, 0),
    ),
    "BL999": (36, bl999, (4, 0)),
    "Schrader GG4": (
        64,
        lambda w: put((0x30, 56), (w.bits(32), 24), (w.bits(7), 16), (w.celsius // 10 + 50, 8)),
        (8, 0),
    ),
}


# --- Asking, and writing


def scaled(signal, at):
    """No sensor keeps its lengths exactly."""
    tempo = [1, 0.99, 1.01][at % 3]
    return [round(pulse * tempo) for pulse in signal]


class Sensors:
    def __init__(self, program):
        self.program = program

    def ask(self, signals, is_tire=False, preset=0):
        """The files that are saved for each signal."""
        text = "".join(f"{preset} {' '.join(map(str, signal))}\n" for signal in signals)
        words = [self.program, "tires"] if is_tire else [self.program]
        answer = subprocess.run(words, input=text, capture_output=True, check=True, text=True).stdout
        found, files = [], []
        for line in answer.splitlines():
            if line:
                files.append(line)
            else:
                found.append(files)
                files = []
        return found


def without_repeats(files):
    return [file for at, file in enumerate(files) if at == 0 or files[at - 1] != file]


DIGITS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"


def packed(pulses):
    """The same as pack_pulses of crates/golden, whose test looks at that."""
    plain = " ".join(map(str, pulses))
    different = list(dict.fromkeys(pulses))
    if len(different) > len(DIGITS):
        return plain
    order = "".join(DIGITS[different.index(pulse)] for pulse in pulses)
    short = ""
    while order:
        best = None
        for size in range(1, min(4, len(order)) + 1):
            unit, count = order[:size], 1
            while order[size * count : size * (count + 1)] == unit:
                count += 1
            written = f"({unit}){count} "
            saved = max(size * count - len(written), 0)
            if best is None or saved >= best[0]:
                best = saved, written, size * count
        saved, written, digits = best
        short += written if saved else order[0]
        order = order[digits if saved else 1 :]
    text = " ".join(map(str, different)) + " / " + short.rstrip()
    return text if len(text) < len(plain) else plain


def quoted(text):
    assert text.isascii() and '"' not in text and "\\" not in text
    return '"' + text.replace("\r", "\\r").replace("\n", "\\n") + '"'


def bits_of(message, count):
    return message if isinstance(message, str) else format(message, f"0{count}b")


def record(sensors, momentum):
    out = [COMMENT]

    def add(name, signal, files, **more):
        out.append(f"\n[{name}]\npulses: {packed(signal)}\n")
        out.extend(f"file: {file}\n" for file in files)
        out.extend(f"{key}: {value}\n" for key, value in more.items())

    def heard(name, at, count, message, proof, is_tire, preset=0):
        width, place = proof or (0, 0)
        tries = [message] if isinstance(message, str) else [message | value << place for value in range(1 << width)]
        signals = [scaled(SIGNALS[name](bits_of(one, count)), at) for one in tries]
        answers = sensors.ask(signals, is_tire, preset)
        right = [
            (signal, files)
            for signal, files in zip(signals, answers)
            if any(f"\\nProtocol: {name}\\n" in file for file in files)
        ]
        assert len(right) <= 1, f"{name} {at}: {len(right)} of {len(tries)} are heard, and {answers}"
        return right[0] if right else None

    for name, (count, message, proof) in MESSAGES.items():
        for at in range(6):
            is_tire = name == "Schrader GG4"
            # One file of each kind is of a preset that is not one of the four.
            preset = int(at == 5 and name in ("Nexus-TH", "Schrader GG4"))
            # The C takes some messages for those of another sensor, so then this says something else.
            answers = (heard(name, at, count, message(Weather(name, at, go)), proof, is_tire, preset) for go in range(3))
            answer = next(filter(None, answers), None)
            assert answer, f"the C does not hear {name} {at}"
            signal, files = answer
            add(f"{name} {at}", signal, without_repeats(files))

    # The longer message of this one has a bit at its end that means nothing.
    count, message, proof = MESSAGES["TX141THBv2"]
    signal, files = heard("TX141THBv2", 0, 41, message(Weather("long", 0)) << 1, (8, 1), False)
    add("TX141THBv2 with 41 bits", signal, without_repeats(files))

    # The three that the source of the decoder has as examples.
    for at, example in enumerate((0x3000878456094CD0, 0x3000878456084ECB, 0x3000878456074D01)):
        signal, files = heard("Schrader GG4", at, 64, example, None, True)
        add(f"Schrader GG4 example {at}", signal, without_repeats(files))

    # What the C misses. The sums are those that it asks for, but one is cut to its six bits.
    def missed(name, signal, celsius, humidity):
        assert name.split()[0] not in str(sensors.ask([signal])), name
        add(name, signal, [], celsius=celsius, humidity=humidity)

    # The first 36 of its 37 bits also have the sum of a BL999, for which the C does not wait to see the end.
    bits = format(0x5E0171BBD, "037b")
    missed("GT-WT02 that starts like a BL999", SIGNALS["GT-WT02"](bits), 184, 100)

    first = put((decimal(87, 2), 24), (1, 20), (0x2A, 12), (decimal(214, 3), 0))
    digits = [first >> 4 * at & 0xF for at in range(8)]
    proof = (~sum(digits) & 0xF) << 4 | ~sum(digit & 5 for digit in digits) & 0xF
    bits = format(put((first, 40), (first ^ 0xFFFFFFFF, 8), (proof, 0)), "072b")
    missed("TX8300 with 87 percent", SIGNALS["TX8300"](bits), 214, 87)

    message = put((0xEF, 34), (2, 30), (signed(-17), 18), (63, 11), (4, 6))
    total = sum(message >> 6 + 4 * at & 0xF for at in range(9))
    assert total > 63
    bits = format(message | total & 0x3F, "042b")
    missed("Auriol AHFL with a long sum", SIGNALS["Auriol AHFL"](bits), -17, 63)

    # Real sensors, from the tests of Momentum.
    for name in ("acurite_592txr", "bresser_3ch_raw", "bresser_3ch_v0_raw", "solight_te44_raw", "vauno_en8822c_raw"):
        folder = momentum / SAMPLES
        lines = re.findall(r"^RAW_Data: (.*)$", (folder / f"{name}.sub").read_text(), re.MULTILINE)
        signal = [int(pulse) for line in lines for pulse in line.split()]
        saved = folder / f"{name.removesuffix('_raw')}.sub"
        more = {"saved": quoted(saved.read_text())} if name.endswith("_raw") else {}
        add(f"real {name.removesuffix('_raw')}", signal, without_repeats(sensors.ask([signal])[0]), **more)
    return "".join(out)


if __name__ == "__main__":
    momentum, apps, folder = map(Path, sys.argv[1:])
    with tempfile.TemporaryDirectory() as place:
        text = record(Sensors(build(Path(place), momentum, apps)), momentum)
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "weather.golden").write_text(text)
