#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Asks the smart card of the test of USB what it knows, and says which of its answers are right.

    scripts/smart-card.py          the one reader of this computer, or their names when there are more
    scripts/smart-card.py NAME     the reader that has this in its name

Put the card in on the Flipper first: Settings, Developer, USB, Smart card. It needs pyscard, and the service for smart
cards of the computer, which on Linux is pcscd. The card of Momentum's test app answers the same.
"""

import sys

DONE, SHORT = (0x90, 0x00), bytes(range(15))
LONG = bytes(range(0xF0))
# What is asked, the command, what it should give, and how it should have gone.
QUESTIONS = [
    ("nothing either way", b"\x01\x01\x00\x00", b"", DONE),
    ("two bytes back", b"\x01\x02\x00\x00\x02", b"\x62\x63", DONE),
    ("two bytes there", b"\x01\x03\x00\x00\x02\xca\xfe", b"", DONE),
    ("two bytes there and back", b"\x01\x04\x00\x00\x02\xca\xfe\x02", b"\xca\xfe", DONE),
    ("15 bytes there and back", b"\x01\x04\x00\x00\x0f" + SHORT + b"\x0f", SHORT, DONE),
    ("240 bytes there and back", b"\x01\x04\x00\x00\xf0" + LONG + b"\xf0", LONG, DONE),
    ("one byte too few", b"\x01\x03\x00\x00\x01\xca", b"", (0x67, 0x00)),
    ("parameters that it does not know", b"\x01\x02\x00\x01\x02", b"", (0x6A, 0x00)),
    ("less room than the answer needs", b"\x01\x02\x00\x00\x01", b"", (0x6C, 0x00)),
    ("an instruction that it does not know", b"\x01\x07\x00\x00", b"", (0x6D, 0x00)),
    ("a class that it does not know", b"\x02\x01\x00\x00", b"", (0x6E, 0x00)),
]


def choose(readers, name):
    fitting = [reader for reader in readers if name.lower() in str(reader).lower()]
    if len(fitting) == 1:
        return fitting[0]
    if not readers:
        sys.exit("This computer sees no reader of smart cards. Is the card in on the Flipper, and the service running?")
    sys.exit("\n".join(["Say which reader it is, by a part of its name:", *(f"  {reader}" for reader in readers)]))


def main():
    try:
        from smartcard.Exceptions import SmartcardException
        from smartcard.System import readers
    except ImportError:
        sys.exit("It needs pyscard: python3 -m pip install pyscard")
    try:
        connection = choose(readers(), " ".join(sys.argv[1:])).createConnection()
        connection.connect()
        wrong = 0
        for asked, command, expected, how in QUESTIONS:
            data, *went = connection.transmit(list(command))
            is_right = (bytes(data), tuple(went)) == (expected, how)
            wrong += not is_right
            print("right" if is_right else "WRONG", asked, sep="  ")
            if not is_right:
                print(f"       wanted {expected.hex(' ')} {bytes(how).hex(' ')}")
                print(f"       got    {bytes(data).hex(' ')} {bytes(went).hex(' ')}")
    except SmartcardException as problem:
        sys.exit(f"The card did not answer: {problem}")
    print(f"{len(QUESTIONS) - wrong} of {len(QUESTIONS)} are right")
    sys.exit(wrong > 0)


if __name__ == "__main__":
    main()
