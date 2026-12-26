#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/nfc_test.rs in the emulator, holds one NFC card after the other to it, and compares each with
the file that the example makes of what it read. Then the example is that card, and a reader of the emulator's reads it.

It also says how long the firmware took for its answers, and how long the card kept everything else waiting. An instruction
is 16 ns long there, and a byte of the SPI a microsecond.

    cargo firmware --example nfc_test
    run.py target/thumbv7em-none-eabihf/release/examples/nfc_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. Its program for cards turns our file into a card again,
and that has to be the one that was held to it. It ends with 0 when all was right, 1 when it was not, and 4 when the
emulator did not run.
"""

import argparse
import itertools
import struct
import sys
import time
from collections.abc import Callable
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import PATIENCE, NoEmulator, Trial  # noqa: E402

MARK = b"oxi nfc trial 01"
WORDS = ("done", "fault", "left", "ended", "pictures", "acts", "waited", "length")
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
# What the example gives an Ultralight C for a key, because no reader is ever told one.
KEY = bytes(range(16))
# The ones that the example can be, and which reader reads them.
ACTS = {"NTAG215": "ntag", "Ultralight C": "ulc", "Type 4 Tag": "t4t", "FeliCa Lite-S": "felica", "SLIX2": "vicinity"}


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
            if reader := ACTS.get(name):
                self.act(reader, card, given(reader, wanted))

    def act(self, reader: str, card: str, wanted: str) -> None:
        """The Flipper is that card: while it draws, while the time is taken, and after it was left halfway many times."""
        record = Path(self.scratch.name) / "record"
        for key, what in (("up", "while it draws"), ("left", "while the time is taken"), ("down", "after many halfway")):
            self.hold(card)
            before = self.until(lambda report: report.words["pictures"] > 2, "the first picture")
            self.ask(f"sendkey {key} 30")
            self.until(lambda report: report.words["acts"], "the card")
            self.ask("qom-set /machine/nfc card none")
            self.ask(f"qom-set /machine/nfc record {record}")
            if key == "down":
                self.disturb(before.words["left"] + 400)
            self.compare(f"a reader reads the same, {what}", self.read(reader), wanted)
            self.ask("qom-set /machine/nfc record off")
            after = Report(self.after(MARK))
            self.ask("sendkey esc 30")
            self.until(lambda report: report.words["done"] > before.words["done"], "the end of the card")
            self.tell("the chip rests", self.ask("qom-get /machine/nfc radio").strip().strip('"') == "idle")
            if key != "down":
                self.time(reader, record.read_text())
            if key == "left":
                print(f"      everything else waits for {after.words['waited'] / 64:.1f} us at most", flush=True)

    def time(self, reader: str, record: str) -> None:
        exchanges = [line.split()[1:] for line in record.splitlines()]
        took = {}
        for (who, *said), (_, *then) in itertools.pairwise(exchanges):
            if who == "reader" and then[:1] == ["took"]:
                bits = int(said[said.index(">") + 1])
                took[int(then[1]) / 1000, bits // 8] = said[2][:8]
        slowest = sorted(took.items(), reverse=True)[:4]
        for (micros, length), question in slowest:
            print(f"      {micros:.1f} us for {length} bytes, to {question}", flush=True)
        if reader in ("ntag", "t4t"):
            # The first moment that ISO 14443-3 has for an answer. An Ultralight C has to work out more than that allows.
            self.tell("the chip has each answer in time", max(micros for (micros, _), _ in slowest) < 86)

    def disturb(self, left: int) -> None:
        """A reader that comes and goes, until the card was left so many times."""
        import fe_nfc_reader

        link = fe_nfc_reader.ReaderLink(self.device / "nfc.sock")
        while self.words()["left"] < left:
            link.on()
            for question in ("activate", "send 32 3000028A", "send 32 E0803173", "send 40 260100F60A"):
                try:
                    link.ask(question)
                except RuntimeError:
                    break
            link.off()
        link.close()
        # The next reader only comes to a field that was off. ISO14443-3 has at least 5 ms for that.
        time.sleep(0.02)

    def words(self) -> dict[str, int]:
        return self.until(lambda _: True, "the report").words

    def read(self, reader: str, key: bytes = KEY) -> str:
        import fe_nfc_reader

        if reader == "ntag":
            before = self.ask("qom-get /machine/nfc tx")
            self.ask("qom-set /machine/nfc reader ntag")
            end = time.monotonic() + PATIENCE
            while (after := self.ask("qom-get /machine/nfc tx")) == before:
                if time.monotonic() > end:
                    raise Stuck("the reader did not come to its end")
                time.sleep(0.05)
            return Path(after.strip().strip('"')).read_text()
        link = fe_nfc_reader.ReaderLink(self.device / "nfc.sock")
        try:
            link.on()
            # A reader gives a card at least 5 ms of field before the first question, by ISO14443-3 too.
            time.sleep(0.02)
            if reader == "ulc":
                key = "\n".join(f"Page {44 + at}: {key[at * 4 :][:4].hex(' ')}" for at in range(4))
                return fe_nfc_reader.read_ulc(link, key)[0]
            return getattr(fe_nfc_reader, f"read_{reader}")(link)[0]
        except (RuntimeError, fe_nfc_reader.Silence) as trouble:
            print(f"      {trouble!r}")
            return ""
        finally:
            link.close()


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


def given(reader: str, card: str, key: bytes = KEY) -> str:
    """What a reader gets of the example, where that is not what it gets of the emulator's own card."""
    # What no reader is told, and what this kind of card does not have.
    hidden = {"ulc": ("signature", "counter", "tearing"), "vicinity": ("pwd-",)}.get(reader, ())
    lines = [line for line in card.splitlines() if not line.startswith(hidden)]
    if reader == "ntag":
        lines[-2] = "mem 00 00 00 00"  # Nobody reads a password.
    elif reader == "ulc":
        lines[-4:] = [f"mem {key[at * 4 :][:4].hex(' ')}" for at in range(4)]  # The reader keeps the key that was right.
    elif reader == "felica":
        blocks = [at for at, line in enumerate(lines) if line.startswith("mem")]
        lines[blocks[22]] = f"mem {bytes(18).hex(' ')}"  # The key, in place of which there are zeros.
        lines[blocks[25]] = f"mem 01 b2 {bytes(16).hex(' ')}"  # A proof, to a reader that sent no number for one.
    return "\n".join(lines)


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
