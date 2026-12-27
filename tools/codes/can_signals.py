#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what protocols/can is compared with, crates/golden/recorded/apps/can.golden.

    uv run --with cantools==46.0.0 tools/codes/can_signals.py crates/golden/recorded/apps

Momentum's CAN Tools has no license, and reads big-endian values in a way of its own. So the answers come from cantools,
which reads the same `.dbc` files as the programs that people use with cars.
"""

import random
import sys
from pathlib import Path

import cantools

MADE = "# Made by tools/codes/can_signals.py, with cantools 46.0.0.\n"
COUNT = 160


def before(start, order):
    return start if order == "little" else start // 8 * 8 + 7 - start % 8


def main():
    chance = random.Random(705)
    cases = [("little", 0, 64), ("big", 7, 64), ("little", 63, 1), ("big", 56, 1), ("big", 63, 8), ("big", 3, 12)]
    while len(cases) < COUNT:
        order, start, length = chance.choice(["little", "big"]), chance.randrange(64), chance.randint(1, 64)
        if before(start, order) + length <= 64:
            cases.append((order, start, length))
    text = MADE
    for number, (order, start, length) in enumerate(cases):
        sign, unit = chance.choice(["signed", "unsigned"]), chance.choice(["km/h", "%", "rpm"])
        # As in the file: the highest bit says that the ID is one of 29 bits.
        frame = chance.choice([chance.randrange(1 << 11), 1 << 31 | chance.randrange(1 << 29)])
        factor, offset = chance.choice(["1", "0.25", "-1.5", "0.00390625", "100"]), chance.choice(["0", "-40", "2.5"])
        least, most = chance.choice([("0", "0"), ("-40", "215"), ("0.5", "99.75")])
        ways = ("1" if order == "little" else "0") + ("-" if sign == "signed" else "+")
        line = (
            f"BO_ {frame} Test: 8 Vector__XXX\n"
            f' SG_ Test : {start}|{length}@{ways} ({factor},{offset}) [{least}|{most}] "{unit}" Vector__XXX\n'
        )
        base = cantools.database.load_string(line, "dbc")
        data = chance.randbytes(8)
        whole = base.messages[0].decode(data, scaling=False)["Test"]
        written = [line.strip() for line in base.as_dbc_string().splitlines()]
        message = next(line for line in written if line.startswith("BO_ "))
        signal = next(line for line in written if line.startswith("SG_ "))
        text += f"\n[{number + 1}]\nid: {frame}\nbits: {start} {length} {order} {sign}\nscale: {factor} {offset}\n"
        text += f"range: {least} {most}\nunit: {unit}\nbytes: {data.hex(' ').upper()}\nwhole: {whole}\n"
        text += f"message: {message}\nsignal: {signal}\n"
    (Path(sys.argv[1]) / "can.golden").write_text(text)


if __name__ == "__main__":
    main()
