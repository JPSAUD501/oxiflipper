#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what protocols/pocsag is compared with, in crates/golden/recorded/apps.

    python3 tools/codes/pocsag/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, and gcc is
needed. The signals are made here from ITU-R M.584, and the decoder of Momentum's app says what it hears in them. So what
was sent and what is heard come from two sources, and where they differ the case says so.
"""

import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# What the pager app hears in signals of POCSAG. Made by tools/codes/pocsag/record.py, from Momentum-Apps 85b0cdb.
# sent: the speed, the address, the function and the text, which the script made the pulses from.
# heard: the same as the decoder of the app has it, with a space after each text. file: how the app keeps it.
# The files are as after a person chose the preset. Before that, the app leaves its registers empty.
# differs: why the app hears something else than what was sent.
"""
SYNC, IDLE = 0x7CD215D8, 0x7A89C197
DIGITS = "0123456789*U -)("
FREQUENCY = 439987500


def word(bits):
    """21 bits, with the BCH code and the parity after them."""
    rest = bits << 10
    for bit in range(30, 9, -1):
        if rest >> bit & 1:
            rest ^= 0x769 << (bit - 10)
    whole = (bits << 10 | rest) << 1
    return whole | whole.bit_count() & 1


# The two words that the standard gives whole say that this is its code.
assert word(SYNC >> 11) == SYNC and word(IDLE >> 11) == IDLE


def contents(function, text):
    if function == 0:
        text = text.ljust(-(-len(text) // 5) * 5)
        bits = [DIGITS.index(letter) >> bit & 1 for letter in text for bit in range(4)]
    else:
        bits = [ord(letter) >> bit & 1 for letter in text for bit in range(7)]
    bits += [0] * (-len(bits) % 20)
    return [word(1 << 20 | int("".join(map(str, bits[at : at + 20])), 2)) for at in range(0, len(bits), 20)]


def batches(pages, ends=True):
    """The words of a transmission, with the sync before each 16 of them."""
    words = []
    for address, function, text in pages:
        while len(words) % 16 // 2 != address & 7:
            words.append(IDLE)
        words.append(word(address >> 3 << 2 | function))
        words += contents(function, text)
    if ends:
        words.append(IDLE)
        words += [IDLE] * (-len(words) % 16)
    return [each for at in range(0, len(words), 16) for each in [SYNC, *words[at : at + 16]]]


def signal(speed, words, start=32, jitter=0, chance=None):
    """High is a zero. After the last bit there is something that is no bit."""
    bits = "10" * (start // 2) + "".join(f"{each:032b}" for each in words)
    pulses = []
    for run in re.findall("0+|1+", bits):
        length = round(len(run) * 1_000_000 / speed) + (chance.randint(-jitter, jitter) if jitter else 0)
        pulses.append(length if run[0] == "0" else -length)
    end = round(2.5 * 1_000_000 / speed)
    return [*pulses, -end if pulses[-1] > 0 else end]


def quote(text):
    """As crates/golden reads it."""
    named = {"\n": "\\n", "\r": "\\r", "\t": "\\t", '"': '\\"', "\\": "\\\\"}
    return '"' + "".join(named.get(c) or (c if " " <= c <= "~" else f"\\x{ord(c):02X}") for c in text) + '"'


def cases():
    chance = random.Random(2026)
    printable = "".join(map(chr, range(0x20, 0x7F)))
    hidden = "".join(map(chr, [*range(1, 0x20), 0x7F]))

    def case(name, speed, pages, words=None, differs=None, **how):
        return name, speed, pages, signal(speed, words or batches(pages), chance=chance, **how), differs

    def wrong(words, at, *bits):
        words = list(words)
        for bit in bits:
            words[at] ^= 1 << bit
        return words

    for speed, jitter in [(512, 80), (1200, 60)]:
        yield case(f"{speed} digits", speed, [(1234567, 0, "0800 555-1234")], jitter=jitter)
        yield case(f"{speed} no text", speed, [(133701, 1, "")], jitter=jitter)
        yield case(f"{speed} alert", speed, [(8, 2, "Pump 3 stopped")], jitter=jitter)
        yield case(f"{speed} text", speed, [(2097151, 3, "Meet me at the gate, 18:30.")], jitter=jitter)
    # The app loses a page at this speed when nine bits in a row are equal, so these have less.
    yield case("2400 digits", 2400, [(1234567, 0, "555-1234 *U(")], jitter=10)
    yield case("2400 no text", 2400, [(133701, 1, "")], jitter=10)
    yield case("2400 alert", 2400, [(1399000, 2, "Pump 3 stopped")], jitter=5)
    yield case("2400 text", 2400, [(1234567, 3, "Ring me at 18:30.")], jitter=5)
    for frame in range(8):
        yield case(f"frame {frame}", 1200, [(1000 + frame, 3, f"In frame {frame}")])
    yield case("a start as long as the standard has it", 1200, [(2504, 3, "DAPNET")], start=576)
    yield case("all digits", 1200, [(100001, 0, DIGITS)])
    yield case("all letters", 1200, [(100002, 3, printable)])
    yield case("what nobody sees", 1200, [(100003, 3, f"a{hidden}b")])
    yield case("more than one batch", 512, [(77, 3, "The quick brown fox jumps over the lazy dog. " * 6)])
    yield case("the ends of lines", 1200, [(100004, 3, "one\r\ntwo\x04")])

    two = [(3000, 3, "First"), (3003, 0, "22222")]
    yield case("two pages", 1200, two, differs="it has only the address of the last page")
    yield case("two pages for one pager", 1200, [(3000, 3, "First"), (3000, 3, "Second")],
               differs="it has one page with both texts")
    full = [(4000 + at, 3, f"p{at}") for at in range(5)]
    yield case("no idle words between pages", 1200, full, differs="it has only the address of the last page")

    page = (5002, 3, "Is every bit right?")
    words = batches([page])
    first = 1 + 4  # The sync, and the two frames before its own.
    for name, at, bits in [
        ("one wrong bit in the text", first + 2, [20]),
        ("two wrong bits in the text", first + 3, [30, 11]),
        ("a wrong first bit of a word of the text", first + 2, [31]),
        ("two wrong bits in the address", first, [15, 25]),
        ("a wrong bit in the start of the batch", 0, [7]),
    ]:
        yield case(name, 1200, [page], wrong(words, at, *bits), "it corrects nothing")
    yield case("wrong bits that the text does not need", 1200, [page], wrong(words, first + 1, 0, 5))
    long = (5000, 3, "This one goes on in the next batch, whose start has a mistake.")
    yield case("a wrong bit in the start of the next batch", 1200, [long], wrong(batches([long]), 17, 12),
               "it takes the start of the batch for a page")
    # With 17 letters there is no room for the zeros that end a text.
    open_page = [(5002, 3, "Is the end there?")]
    yield case("no idle word at the end", 1200, open_page, batches(open_page, ends=False), "it waits for the end")
    slow = "it counts bits of 410 microseconds, and nearly 7 more are in each"
    yield case("many equal bits in digits", 2400, [(1234567, 0, "0800 555-1234")], differs=slow)
    yield case("many equal bits in a text", 2400, [(8, 3, "Meet me at the gate, 18:30.")], differs=slow)


def main(apps, folder):
    source = apps / "pocsag_pager"
    files = ["helpers/pocsag_pager_types.h", "protocols/pcsg_generic.h", "protocols/pcsg_generic.c"]
    files += ["protocols/pocsag.h", "protocols/pocsag.c"]
    lines = [line for name in files for line in (source / name).read_text().splitlines()]
    app = (source / "pocsag_pager_app.c").read_text()
    registers = "".join(re.search(r'"Custom_preset_data",\s*\(const char\*\)"([0-9A-F ]+)"', app)[1].split())
    name, frequency = re.search(r'pcsg_preset_init\(app, "(\w+)", (\d+), NULL, 0\)', app).groups()
    # A header of the app ends with a line that has no end of its own, and the next one starts in it.
    lines = [line.split("#pragma once")[0] for line in lines if not line.startswith("#include")]

    all_cases = list(cases())
    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        (place / "app.c").write_text("\n".join(lines))
        program = place / "program"
        subprocess.run(["gcc", "-std=gnu2x", "-O1", "-w", HERE / "pocsag.c", f"-I{place}", "-o", program], check=True)
        signals = "".join(" ".join(map(str, pulses)) + "\n" for _, _, _, pulses, _ in all_cases)
        command = [program, str(FREQUENCY), name, registers]
        answers = subprocess.run(command, input=signals, capture_output=True, check=True, text=True).stdout.splitlines()

    out = [COMMENT, f"\n[a new app]\nfrequency: {frequency}\npreset: {name}\nregisters: {registers}\n"]
    for (name, speed, pages, pulses, differs), answer in zip(all_cases, answers, strict=True):
        out.append(f"\n[{name}]\npulses: {' '.join(map(str, pulses))}\n")
        sent = []
        for address, function, text in pages:
            # What is left of the last word is a space for digits, as the standard asks.
            text = text.ljust(-(-len(text) // 5) * 5) if function == 0 else text
            sent.append((speed, address, function, text))
            out.append(f"sent: {speed} {address} {function} {quote(text)}\n")
        words = answer.split(" ")[:-1]
        heard = []
        for at in range(0, len(words), 5):
            address, function, heard_speed, text, file = words[at : at + 5]
            text, file = (bytes.fromhex(each).decode("latin-1") for each in (text, file))
            heard.append((int(heard_speed), int(address), int(function), text.removesuffix(" ")))
            out.append(f"heard: {heard_speed} {address} {function} {quote(text)}\nfile: {quote(file)}\n")
        assert (heard == sent) == (differs is None), f"{name}: {heard} and not {sent}"
        if differs:
            out.append(f"differs: {differs}\n")
    (folder / "pocsag.golden").write_text("".join(out))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
