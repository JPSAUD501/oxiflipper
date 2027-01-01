#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/settings_test.rs in the emulator with a card that comes from Momentum, and says whether the
device has its settings.

    cargo firmware --example settings_test
    run.py target/thumbv7em-none-eabihf/release/examples/settings_test

The card gets the files that Momentum's own code read and wrote, from crates/golden. Then

    first     what was chosen there counts here, and the damaged file is put aside
    both      the name of the remote goes from one firmware to the other: a file that Momentum changed is read when the
              card comes back
    country   the file of the phone on that card, and the two switches, are what the radio asks: another file counts at
              once, a damaged one leaves it as it is, and none gives it back to the factory
    again     after a restart the settings are there, and the old files, which say something else by now, are not read
    asked     a program gets a setting again and again, each time by code that came from the card, and without the card it
              hears that there is none
    pulled    a new device, whose card goes at any moment while it is read, has them all in the end, N times (6)

It needs mtools and dosfstools, and OXIFLIPPER_EMULATOR says which emulator. It ends with 0 when all of that held, 1 when
it did not, and with the other codes of scripts/emulator/boot.py, which it uses.
"""

import argparse
import json
import random
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
import boot  # noqa: E402

RECORDED = ROOT / "crates/golden/recorded/old-settings"
MARK = b"oxi settings 3\0\0"
PATIENCE = 60  # seconds
REMOTE = "apps_data/hid_ble/.bt_hid.cfg"
DAMAGED = ".int/.desktop.settings"
# What the device of the emulator has from the factory.
FACTORY = b"US"
PARTS = "oxiflipper/parts"
REGION = ".int/.region_data"
FILES = {
    ".int/.momentum_settings.txt": "momentum",
    ".int/.notification.settings": "notification",
}
CHOSEN = {
    "display.dark: on",
    "display.light: 35",
    "speaker.volume: 70",
    "files.order: by_name",
    "files.path: whole",
    "subghz.beyond: on",
    "subghz.wider: on",
}
# Only the person may say yes to the rest, and nobody asked them for any yet.
ASKS = "asks: 0"


# The names of what a card can bring, and of the choices in it. The store has only their numbers.
NAMES = [line.split(": ")[0] for line in CHOSEN] + ["asks", "old_settings", "remote_file", "computer.name", "display.light"]
CHOICES = ["by_name", "folders_first", "none", "folder", "short", "whole"]


class Bad(Exception):
    pass


def number(name: str) -> bytes:
    """What crates/choices/src/form.rs makes of a name: three bytes of its FNV-1a."""
    total = 0x811C9DC5
    for byte in name.encode():
        total = (total ^ byte) * 0x01000193 & 0xFFFFFFFF
    return total.to_bytes(4, "little")[:3]


def lines(kept: bytes) -> frozenset[str]:
    """The records of the settings, each as a line."""
    if not kept:
        return frozenset()
    if kept[0] != 2:
        raise Bad(f"The settings have another form: {kept.hex()}")
    names = {number(name): name for name in NAMES}
    choices = {number(name): name for name in CHOICES}
    found, at = [], 1
    while at < len(kept):
        name, tag = kept[at : at + 3], kept[at + 3]
        length = tag if tag < 0x80 else tag & 0x0F
        value = kept[at + 4 : at + 4 + length]
        said = {
            0x80: lambda _: "off",
            0x90: lambda _: "on",
            0xA0: lambda value: str(int.from_bytes(value, "little", signed=True)),
            0xB0: lambda value: choices.get(value, value.hex()),
            0xC0: lambda value: f"#{value.hex().upper()}",
        }.get(tag & 0xF0, bytes.decode)
        found.append(f"{names.get(name, name.hex())}: {said(value)}")
        at += 4 + length
    return frozenset(found)


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    millis: int
    country: int
    switches: int
    unkept: int
    answers: int
    refusals: int
    lines: frozenset[str]


def recorded(name: str, case: str, key: str) -> bytes:
    """What Momentum's own code read or wrote there."""
    lines = (RECORDED / f"{name}.golden").read_text().split(f"[{case}]\n")[1].split("\n\n")[0].splitlines()
    value = next(line.removeprefix(f"{key}: ") for line in lines if line.startswith(f"{key}: "))
    return json.loads(value).encode() if value.startswith('"') else bytes.fromhex(value)


def tool(*call: object) -> bytes:
    done = subprocess.run([str(part) for part in call], capture_output=True)
    if done.returncode:
        raise Bad(f"{call[0]}: {done.stderr.decode(errors='replace')}")
    return done.stdout


class Card:
    def __init__(self, path: Path, files: dict[str, bytes]):
        self.path = path
        self.path.unlink(missing_ok=True)
        tool("truncate", "-s", "64M", path)
        tool("mkfs.vfat", "-F", "32", "-s", "1", path)
        folders = {str(parent) for file in files for parent in Path(file).parents} - {"."}
        for folder in sorted(folders):
            tool("mmd", "-i", path, f"::{folder}")
        for file, data in files.items():
            self.put(file, data)

    def put(self, file: str, data: bytes) -> None:
        subprocess.run(["mcopy", "-o", "-i", self.path, "-", f"::{file}"], input=data, check=True)

    def delete(self, file: str) -> None:
        tool("mdel", "-i", self.path, f"::{file}")

    def get(self, file: str) -> bytes:
        return tool("mcopy", "-i", self.path, f"::{file}", "-")


def is_in(country: bytes) -> Callable[[Report], bool]:
    return lambda report: report.country == int.from_bytes(country)


class Device(boot.Flipper):
    def report(self) -> Report | None:
        """None while it only starts."""
        ram = self.ram()
        at = ram.find(MARK)
        if at < 0:
            return None
        *numbers, length = struct.unpack_from("<7I", ram, at + len(MARK))
        return Report(*numbers, lines(ram[at + len(MARK) + 28 :][:length]))

    def until(self, what: str, is_right: Callable[[Report], bool]) -> Report:
        end = time.monotonic() + PATIENCE
        while not ((report := self.report()) and is_right(report)):
            if time.monotonic() > end:
                raise Bad(f"It never {what}: {report}")
            self.check()
            time.sleep(0.05)
        if report.unkept:
            raise Bad(f"The store did not take everything: {report}")
        return report

    def card(self, is_in: bool) -> None:
        self.set("", "sd-card", "on" if is_in else "off")


def has(*lines: str) -> Callable[[Report], bool]:
    return lambda report: report.lines >= set(lines)


def is_done(report: Report) -> bool:
    """All was read, because the mark that it was is there."""
    return any(line.startswith("old_settings: ") for line in report.lines)


def from_momentum() -> dict[str, bytes]:
    files = {path: recorded(name, "all is changed", "file") for path, name in FILES.items()}
    files[DAMAGED] = recorded("desktop", "all is changed", "file")[:-3]
    files[REMOTE] = recorded("remote", "a name", "file")
    files["subghz/assets/extend_range.txt"] = recorded("radio-limits", "all is changed", "file")
    files[REGION] = b"\x0a\x02BR"
    return files


def pieces(firmware: Path) -> dict[str, bytes]:
    """The code that `cargo firmware` put beside the program."""
    return {f"{PARTS}/{path.name}": path.read_bytes() for path in Path(f"{firmware}.pieces").glob("*.piece")}


def walk(firmware: Path, folder: Path) -> None:
    card = Card(folder / "card", from_momentum() | pieces(firmware))
    device = Device(firmware, card.path, [], PATIENCE)
    try:
        device.connect()
        remote = "computer.name: Sofa remote"
        report = device.until("took the settings over", lambda report: is_done(report) and has(*CHOSEN, ASKS, remote)(report))
        if not is_in(b"BR")(report) or report.switches != 3:
            raise Bad(f"The radio follows something else: {report}")
        time.sleep(1)
        device.card(False)
        if card.get(f"{DAMAGED}.old1") != from_momentum()[DAMAGED]:
            raise Bad("The damaged file is not beside its place.")
        print(f"  first: {len(report.lines)} lines after {report.millis} ms", flush=True)

        # The card was in a Flipper with Momentum meanwhile. Its old settings are others, which have nothing to ask.
        card.put(REMOTE, recorded("remote", "the longest", "saved"))
        card.put(".int/.momentum_settings.txt", b"dark_mode: false\n")
        card.put(REGION, b"\x0a\x02DE")
        device.card(True)
        report = device.until("read the other name", has(*CHOSEN, "computer.name: A remote of 19 byte"))
        print(f"  both: {len(report.lines)} lines", flush=True)

        device.until("went to the other country", is_in(b"DE"))
        device.card(False)
        time.sleep(1)
        # The name says that the card was read, because the country is read before it.
        card.put(REGION, b"\x0a\x02")
        card.put(REMOTE, recorded("remote", "a name", "file"))
        device.card(True)
        report = device.until("read the card with the damaged country", has(*CHOSEN, remote))
        if not is_in(b"DE")(report):
            raise Bad(f"A damaged file changed the country: {report}")
        device.card(False)
        time.sleep(1)
        card.delete(REGION)
        device.card(True)
        device.until("came back to the factory's", is_in(FACTORY))
        device.card(False)
        time.sleep(1)
        card.put(REGION, b"\x0a\x02BR")
        device.card(True)
        device.until("went to the last country", is_in(b"BR"))
        print("  country: BR, DE, still DE, the factory's, and BR", flush=True)

        # The store waits for nobody at the keys, and nobody is.
        time.sleep(3)
        before = report.lines
        device.command("system_reset")
        report = device.until("started again", lambda report: 0 < report.millis and is_in(b"BR")(report))
        time.sleep(2)
        report = device.until("came back", lambda report: report.lines == before)
        print(f"  again: {len(report.lines)} lines, and none is another one", flush=True)

        answers = report.answers
        device.until("answered three times", lambda report: report.answers >= answers + 3)
        device.card(False)
        refusals = device.until("went on", lambda report: True).refusals
        report = device.until("said that there is no card", lambda report: report.refusals > refusals)
        device.card(True)
        device.until("answered again", lambda after: after.answers > report.answers)
        print(f"  asked: {report.answers} answers, and a refusal without the card", flush=True)
    finally:
        device.close()


def pulled(firmware: Path, folder: Path, count: int) -> None:
    halfway = 0
    for _ in range(count):
        card = Card(folder / "card", from_momentum() | pieces(firmware))
        device = Device(firmware, card.path, [], PATIENCE)
        try:
            device.connect()
            device.until("read the card", is_in(b"BR"))
            time.sleep(random.uniform(0, 0.15))
            device.card(False)
            time.sleep(0.5)
            report = device.report()
            halfway += report is not None and not is_done(report)
            device.card(True)
            device.until("took them over", lambda report: is_done(report) and has(*CHOSEN, ASKS)(report))
        finally:
            device.close()
    print(f"  pulled: {count} times, {halfway} of them halfway", flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("--pulls", type=int, default=6)
    parser.add_argument("--seed", type=int, default=1, help="for the moments of the pulls (1)")
    given = parser.parse_args()
    random.seed(given.seed)
    try:
        with tempfile.TemporaryDirectory(prefix="settings-") as folder:
            walk(given.firmware, Path(folder))
            pulled(given.firmware, Path(folder), given.pulls)
    except Bad as bad:
        print(f"BAD {bad}", file=sys.stderr)
        return 1
    except boot.Failure as failure:
        print(failure, file=sys.stderr)
        return failure.code
    print("  ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
