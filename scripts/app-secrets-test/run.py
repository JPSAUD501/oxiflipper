#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/app_secrets_test.rs in the emulator, and says whether an app gets a key that no other one gets,
until the person deletes everything.

    cargo apps --example app_secrets_test
    run.py target/thumbv7em-none-eabihf/release/examples/app_secrets_test target/apps/trial/app_secrets_test/locker.oxi EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It makes a card with the package, and with another one that
says the same of itself, down to its folder. The chip has a key in slot 12, as after Momentum's TOTP. The first start locks
a file, and its power goes at once. The second one has the same flash and card, and deletes everything at its end. The
third one finds another secret. The one of before must never be on the card, and must be gone from the flash after that.

It needs mtools and dosfstools. It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not
run.
"""

import argparse
import subprocess
import sys
import tempfile
from hashlib import sha256
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from places import pages
from trial import NoEmulator, Trial, follow, tell

NAME, SECRET = b"app-secret", 32
"""As in firmware/src/ports/store/table.rs. The value comes right after its name."""
STORE = pages("STORE")
HEAD, HASHED = 68, 36
"""Of a package, and how much of its head its hash is of, as in crates/sandbox/src/package.rs."""
OLD_KEY = bytes([12, *range(1, 32)])
"""The one that OLD in firmware/apps/examples/locker.rs was locked with."""


def twin(package: bytes) -> bytes:
    """One that is whole and says the same of itself, as anybody can make it. Only what it is for has another word."""
    body = package[HEAD:].replace(b"Locks a file", b"Reads a file", 1)
    assert body != package[HEAD:]
    return package[:HASHED] + sha256(package[:HASHED] + body).digest() + body


def make_card(folder: Path, packages: dict[str, bytes]) -> Path:
    card = folder / "card.img"
    with card.open("wb") as image:
        image.truncate(64 << 20)
    tool("mkfs.vfat", "-F", "32", "-s", "1", card)
    tool("mmd", "-i", card, "::apps")
    for name, package in packages.items():
        file = folder / name
        file.write_bytes(package)
        tool("mcopy", "-i", card, file, f"::apps/{name}")
    return card


def tool(*call: object) -> None:
    subprocess.run([str(part) for part in call], check=True, stdout=subprocess.DEVNULL)


def secrets(flash: bytes) -> set[bytes]:
    """Each one that is anywhere in the store, also those that do not count anymore."""
    store = flash[STORE]
    found, at = set(), store.find(NAME)
    while at >= 0:
        found.add(store[at + len(NAME) :][:SECRET])
        at = store.find(NAME, at + 1)
    return found


def run(given: argparse.Namespace, folder: Path) -> bool:
    package = given.package.read_bytes()
    card = make_card(folder, {"locker.oxi": package, "other.oxi": twin(package)})
    keys = {11: sha256(b"the device's own").digest(), 12: OLD_KEY}

    flash, is_right, before = None, True, set()
    starts = {"the first start": 1, "a restart, and everything is deleted": 0, "the start after that": 1}
    for start, count in starts.items():
        print(start)
        with Trial(given.firmware.absolute(), given.emulator.absolute(), flash=flash, card=card, keys=keys) as trial:
            code, _ = follow(trial)
            flash = trial.off()
        if code == 4:
            raise NoEmulator("The program did not say anything.")
        now = secrets(flash)
        is_right &= code == 0
        is_right &= tell("secrets in the flash", len(now), count)
        is_right &= tell("the one of before is among them", bool(now & before), False)
        is_right &= tell("one is on the card", any(secret in card.read_bytes() for secret in now | before), False)
        before |= now
    return is_right


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("package", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="app-secrets-") as folder:
            return 0 if run(given, Path(folder)) else 1
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4


if __name__ == "__main__":
    sys.exit(main())
