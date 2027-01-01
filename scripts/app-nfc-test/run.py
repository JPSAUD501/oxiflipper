#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/app_nfc_test.rs in the emulator: apps from their packages that work with cards of 13.56 MHz.

One reads each card that is held to the device, and what it keeps is compared with the card. Then it is that card, for a
reader of the emulator's. One is its own reader for ST25TB. And one asks for what no app may have.

    cargo apps --example app_nfc_test
    run.py target/thumbv7em-none-eabihf/release/examples/app_nfc_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It ends with 0 when all was right, 1 when it was not, and 4
when the emulator did not run.
"""

import argparse
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PACKAGES = ROOT / "target/apps/trial/app_nfc_test"
sys.path[:0] = [str(ROOT / "scripts/nfc-test"), str(ROOT / "scripts/emulator")]
from run import ACTS, CARDS, Cards, Stuck, given, made  # noqa: E402
from trial import CHECK, PATIENCE, NoEmulator  # noqa: E402

MARK, FILE = b"oxi app nfc 0001", b"oxi app nfc file"
WORDS, FOUND, WORDS_SHOWN = struct.Struct("<4I"), struct.Struct("<2I"), 96
# What a reader that has no key hears of these is not all there is, and the app hears that.
IN_PART = {"Ultralight C"}
# What each of the apps that read is for, in the order in which the program opens them.
APPS = [
    ["NTAG215", "Ultralight C"],
    ["Type 4 Tag"],
    ["FeliCa Lite-S", "FeliCa Standard"],
    ["SLIX2"],
    ["DESFire", "ISO 14443-4 of type B", "ST25TB"],
]


class Apps(Cards):
    def report(self) -> tuple[int, int, int, str, str]:
        """How many apps are over, how long others waited, a size, and the heading and the words on the screen."""
        memory = self.after(MARK)
        if not memory:
            return 0, 0, 0, "", ""
        *numbers, length = WORDS.unpack_from(memory)
        heading, _, body = memory[WORDS.size :][:length].decode(errors="replace").partition("\n")
        return *numbers, heading, body

    def shows(self, *headings: str) -> tuple[str, str]:
        """Waits until one of these is on the screen."""
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end:
            *_, heading, body = self.report()
            if heading in headings:
                return heading, body
            if fault := self.fault():
                raise Stuck(f"the program stopped: {fault}")
            time.sleep(0.05)
        raise Stuck(f"{' or '.join(headings)} did not come, and it shows {heading!r} and {body!r}")

    def shows_none(self) -> None:
        """Waits until the app heard that the card left. The next one may have the same number."""
        end = time.monotonic() + PATIENCE
        while self.report()[-1]:
            if time.monotonic() > end:
                raise Stuck("the app does not hear that the card left")
            time.sleep(0.05)

    def key(self, key: str) -> None:
        self.ask(f"sendkey {key} 30")

    def close(self) -> None:
        """Back, and with that the app is over and the radio rests."""
        closed = self.report()[0]
        self.key("esc")
        end = time.monotonic() + PATIENCE
        while self.report()[0] == closed:
            if time.monotonic() > end:
                raise Stuck("the app does not close")
            time.sleep(0.05)
        self.rests()

    def rests(self) -> None:
        self.tell("the chip rests", self.ask("qom-get /machine/nfc radio").strip().strip('"') == "idle")

    def file(self) -> str:
        memory = self.after(FILE) or bytes(4)
        return memory[4:][: int.from_bytes(memory[:4], "little")].decode()

    def try_all(self) -> None:
        self.read_all()
        self.own_reader()
        self.attack()
        _, waited, serves, *_ = self.report()
        print(f"others waited {waited} us at most; what serves an app has {serves} bytes")

    def read_all(self) -> None:
        self.until_ready()
        for names in APPS:
            self.key("up")
            self.shows("Looks")
            for name in names:
                self.read_one(name)
            self.close()

    def read_one(self, name: str) -> None:
        kind, uid = CARDS[name]
        print(name, flush=True)
        card, wanted = made(kind, bytes.fromhex(uid))
        self.hold(card)
        heading, body = self.shows("In part" if name in IN_PART else "Whole")
        self.tell("the app hears of it", uid in body, f"{heading}, {body}")
        self.key("ret")
        self.shows("Kept")
        self.compare("it keeps what the card has", self.file(), wanted)
        self.ask("qom-set /machine/nfc card none")
        self.shows_none()
        # Nobody told the app the key, so what it kept lets no reader in either.
        if name not in IN_PART and (reader := ACTS.get(name)):
            self.be(reader, given(reader, wanted))

    def be(self, reader: str, wanted: str) -> None:
        self.key("ret")
        self.shows("Is the card")
        record = Path(self.scratch.name) / "record"
        self.ask(f"qom-set /machine/nfc record {record}")
        self.compare("the app is that card, and a reader reads the same", self.read(reader), wanted)
        self.ask("qom-set /machine/nfc record off")
        self.time(reader, record.read_text())
        self.key("esc")
        self.shows("Looks")

    def time(self, reader: str, record: str) -> None:
        # An app that works out each answer of a card has its reader asked for more time, again and again.
        if reader != "t4t":
            super().time(reader, record)

    def until_ready(self) -> None:
        end = time.monotonic() + PATIENCE
        while not self.after(MARK) or not self.after(FILE):
            if time.monotonic() > end:
                raise Stuck(f"the program does not start: {self.fault()}")
            time.sleep(0.1)

    def own_reader(self) -> None:
        print("an app with its own reader", flush=True)
        self.key("right")
        self.shows("Waits")
        self.key("ret")
        self.shows("Reads")
        self.key("esc")
        self.shows("Waits")
        self.rests()
        self.key("ret")
        self.shows("Reads")
        kind, uid = CARDS["ST25TB"]
        card, wanted = made(kind, bytes.fromhex(uid))
        self.hold(card)
        self.shows("Kept")
        self.compare("it waits for the card, and keeps what that has", self.file(), wanted)
        self.close()

    def attack(self) -> None:
        print("an app that asks for what it may not have", flush=True)
        self.key("down")
        shown, moved = 0, time.monotonic()
        while time.monotonic() < moved + PATIENCE:
            time.sleep(0.2)
            memory = self.after(MARK)[WORDS.size + WORDS_SHOWN :]
            is_over, count = FOUND.unpack_from(memory)
            for at in range(shown, count):
                what, got, right = CHECK.unpack_from(memory, FOUND.size + at * CHECK.size)
                self.tell(what.rstrip(bytes(1)).decode(), got == right, "" if got == right else f"{got}, and not {right}")
            if count > shown:
                shown, moved = count, time.monotonic()
            if is_over:
                return self.rests()
            if fault := self.fault():
                raise Stuck(f"the program stopped: {fault}")
        raise Stuck("it did not get to its end")


def card_in(folder: Path, emulator: Path) -> Path:
    """The image of a card with the apps, and with room for what they keep."""
    (folder / "card/apps_data").mkdir(parents=True)
    shutil.copytree(PACKAGES, folder / "card/apps", ignore=lambda _, names: [it for it in names if not it.endswith(".oxi")])
    script, image = emulator / "scripts/make_sdcard.py", folder / "sd.img"
    call = [sys.executable, script, image, "--resources", folder / "card", "--size", "64M"]
    subprocess.run(call, check=True, stdout=subprocess.DEVNULL)
    return image


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    emulator = given.emulator.resolve()
    with tempfile.TemporaryDirectory(prefix="app-nfc-test-") as folder:
        try:
            with Apps(given.firmware.resolve(), emulator, card=card_in(Path(folder), emulator)) as trial:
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
