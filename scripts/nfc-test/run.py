#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/nfc_test.rs in the emulator, holds one NFC card after the other to it, and compares each with
the file that the example makes of what it read.

    cargo firmware --example nfc_test
    run.py target/thumbv7em-none-eabihf/release/examples/nfc_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. Its program for cards turns our file into a card again,
and that has to be the one that was held to it. It ends with 0 when all was right, 1 when it was not, and 4 when the
emulator did not run.
"""

import argparse
import struct
import sys
import time
from collections.abc import Callable
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import PATIENCE, NoEmulator, Trial  # noqa: E402

MARK = b"oxi nfc trial 01"
WORDS = ("done", "fault", "left", "ended", "pictures", "length")
FAULTS = ("", "the bus", "another chip", "the oscillator", "the chip is stuck")

CARDS = {
    "NTAG215": ("ntag215", "04112233445566"),
    "Ultralight C": ("ulc", "04A1B2C3D4E5F6"),
    "DESFire": ("desfire", "04A1B2C3D4E5F6"),
    "Type 4 Tag": ("t4t", "04D1E2F3A4B5C6"),
    "ISO 14443-4 of type B": ("iso14443b", "1A2B3C4D"),
    "FeliCa Lite-S": ("felica", "012E4CD21A8B3C5F"),
    "FeliCa Standard": ("felica-standard", "0114B3C6D2F0A957"),
    "ST25TB": ("st25tb", "D0021C0123456789"),
    "SLIX2": ("slix", "E004010812345678"),
}


class Stuck(Exception):
    pass


class Report:
    def __init__(self, memory: bytes):
        numbers = struct.unpack_from(f"<{len(WORDS)}I", memory)
        self.words = dict(zip(WORDS, numbers))
        start = 4 * len(WORDS)
        self.file = memory[start : start + self.words["length"]].decode()


class Cards(Trial):
    is_right = True

    def until(self, is_so: Callable[[Report], bool], what: str) -> Report:
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end:
            memory = self.after(MARK)
            if memory and is_so(report := Report(memory)):
                return report
            if fault := self.fault():
                raise Stuck(f"the program stopped: {fault}")
            time.sleep(0.05)
        raise Stuck(f"{what} did not come")

    def tell(self, what: str, is_right: bool, more: str = "") -> None:
        self.is_right &= is_right
        print(f"  {'ok ' if is_right else 'BAD'} {what}{f': {more}' if more else ''}", flush=True)

    def press(self, key: str) -> tuple[Report, Report]:
        """The reports from before it and from after it was answered."""
        before = self.until(lambda report: report.words["pictures"] > 2, "the first picture")
        self.ask(f"sendkey {key} 30")
        after = self.until(lambda report: report.words["done"] > before.words["done"], "the end of a reading")
        if fault := after.words["fault"]:
            raise Stuck(f"the driver gave up: {FAULTS[fault]}")
        self.tell("the chip rests", self.ask("qom-get /machine/nfc radio").strip().strip('"') == "idle")
        return before, after

    def hold(self, card: str) -> None:
        file = Path(self.scratch.name) / "card"
        file.write_text(card)
        answer = self.ask(f"qom-set /machine/nfc card file:{file}").strip()
        assert not answer, answer

    def compare(self, what: str, file: str, card: str) -> None:
        import fe_nfc

        try:
            # The first line is the name of the kind.
            ours = fe_nfc.describe(fe_nfc.parse_nfc_text(file)).splitlines()[1:] if file else []
        except ValueError as fault:
            return self.tell(what, False, str(fault))
        wanted = card.splitlines()[1:]
        off = [f"{one!r} for {other!r}" for one, other in zip(ours, wanted) if one != other]
        if len(ours) != len(wanted):
            off.append(f"{len(ours)} lines for {len(wanted)}")
        self.tell(what, not off, "; ".join(off[:4]) or f"{len(ours)} lines are the same")

    def try_all(self) -> None:
        import fe_nfc

        print("no card", flush=True)
        _, after = self.press("ret")
        self.tell("nothing is found", not after.file, after.file)
        for name, (kind, uid) in CARDS.items():
            print(name, flush=True)
            card, wanted = made(kind, bytes.fromhex(uid))
            self.hold(card)
            before, after = self.press("ret")
            pictures = after.words["pictures"] - before.words["pictures"]
            self.compare(f"it is read, with {pictures} pictures meanwhile", after.file, wanted)
            before, after = self.press("right")
            left, ended = (after.words[word] - before.words[word] for word in ("left", "ended"))
            self.compare(f"it is read after {left} readings that were left halfway and {ended} whole", after.file, wanted)
            forbidden = self.look_at("nfc", "misuse")
            self.tell("the data sheet forbids none of it", not forbidden, forbidden)
            self.give("nfc", "misuse", "none")


def made(kind: str, uid: bytes) -> tuple[str, str]:
    """A card, and what a reader without its key gets of it."""
    import fe_nfc

    def card(file: str) -> str:
        return fe_nfc.describe(fe_nfc.parse_nfc_text(file))

    if kind in fe_nfc.BLANK:
        blank = card(fe_nfc.nfc_file(fe_nfc.blank(kind, uid, "https://example.com"))).splitlines()
        # The password of a new one, which a reader tries. It is on the page before the last.
        blank[-2] = "mem ff ff ff ff"
        return "\n".join(blank), "\n".join(blank)
    make = fe_nfc.SAMPLES[kind][0]
    whole = card(make(uid))
    if kind == "felica":
        return whole, card(make(uid, keyed=False))
    if kind == "ulc":
        # From page 16 on it wants the key.
        pages = whole.splitlines()
        return whole, "\n".join(pages[:-32] + ["mem 00 00 00 00"] * 32)
    return whole, whole


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    try:
        with Cards(given.firmware.resolve(), given.emulator.resolve()) as trial:
            trial.try_all()
            return 0 if trial.is_right else 1
    except Stuck as stuck:
        print(stuck, file=sys.stderr)
        return 1
    except NoEmulator as trouble:
        print(trouble, file=sys.stderr)
        return 4


if __name__ == "__main__":
    sys.exit(main())
