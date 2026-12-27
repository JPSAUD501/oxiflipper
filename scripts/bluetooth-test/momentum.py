#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs Momentum in the emulator, gives it the pairings of our firmware, and gets one of its own for ours.

    run.py --keep OURS FIRMWARE EMULATOR phone
    momentum.py UPDATE EMULATOR OURS THEIRS
    run.py --known THEIRS FIRMWARE EMULATOR known

UPDATE is the update package of a release, as it is downloaded (flipper-z-f7-update-mntm-012.tgz). OURS is a .bt.keys that
run.py wrote, and THEIRS is where this writes the one that Momentum makes. The phone is the same in all three. Momentum
keeps the file on its card, and the emulator needs dosfstools and mtools to make one.

It ends with 0 when all held, 1 when something did not, and 4 when Momentum did not start.
"""

import argparse
import os
import sys
import time
from pathlib import Path

PATIENCE = 180
KEYS = "/int/.bt.keys"
ROOT_KEYS = slice(8, 40)
"""Where the file has the two keys that all its pairings come from."""


class Momentum:
    """A device that is made for this."""

    def __init__(self, update: Path):
        self.bench = Bench(f"momentum-{os.getpid()}", str(update), PATIENCE)

    def launcher(self, *words: object) -> None:
        code, said, trouble, _ = ble_check.fe(self.bench, *words)
        if code:
            raise RuntimeError(f"{words}: {(said + trouble)[-400:]}")

    def start(self, update: Path) -> bool:
        is_up, said = ble_check.up(self.bench, PATIENCE, "run", "-f", str(update))
        if not is_up:
            print(said[-800:], file=sys.stderr)
        elif not ble_check.bt(self.bench).get("advertising"):
            ble_check.bluetooth(self.bench, True)
        return is_up and self.can_be_found()

    def can_be_found(self) -> bool:
        return bool(ble_check.until(lambda: ble_check.bt(self.bench).get("advertising"), 25))

    def restart(self) -> bool:
        self.launcher("wait", "--timeout", PATIENCE, "--", "reset")
        return self.can_be_found()

    def devices(self) -> int | None:
        """How many it knows, as its second core says."""
        return ble_check.bt(self.bench).get("bonds")

    def phone(self) -> "fe_ble.Central":
        return fe_ble.Central(self.bench.dir / "ble.sock", timeout=15)

    def lets_in(self) -> dict:
        """What the phone hears when it comes without a code."""
        with self.phone() as phone:
            phone.connect()
            words = ble_check.encrypts(phone)
            if "error" not in words:
                phone.disconnect()
        return words

    def pair(self) -> dict | None:
        with self.phone() as phone:
            phone.connect()
            start = fe_ble.log_size(self.bench.uart)
            words, _ = ble_check.pairs(phone, lambda: fe_ble.pin_from_log(self.bench.uart, start))
            # It writes the file a moment after.
            time.sleep(2)
            phone.disconnect()
        time.sleep(2)
        return words


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in "update", "emulator", "ours", "theirs":
        parser.add_argument(name, type=lambda text: Path(text).absolute(), metavar=name.upper())
    given = parser.parse_args()

    global Bench, ble_check, fe_ble
    sys.path.insert(0, str(given.emulator / "scripts"))
    import ble_check
    import fe_ble
    from files_check import Bench

    held = True

    def check(what: str, is_so: bool, seen: object = "") -> None:
        nonlocal held
        held &= bool(is_so)
        print(f"  {'ok ' if is_so else 'BAD'} {what}" + ("" if is_so else f": {seen}"), flush=True)

    ours = given.ours.read_bytes()
    momentum = Momentum(given.update)
    try:
        if not momentum.start(given.update):
            return 4
        words = momentum.lets_in()
        check("without our file, it does not know the phone", "error" in words and momentum.devices() == 0, words)

        momentum.launcher("push", given.ours, KEYS)
        check("it starts with our file", momentum.restart())
        check("and knows one device", momentum.devices() == 1, momentum.devices())
        words = momentum.lets_in()
        check("the phone of ours needs no code", words.get("bonded") == "1", words)
        momentum.launcher("pull", KEYS, given.theirs)
        after = given.theirs.read_bytes()
        check("the keys that all pairings come from stay ours", after[ROOT_KEYS] == ours[ROOT_KEYS], after[:40].hex())

        momentum.launcher("rm", KEYS)
        check("it starts without the file", momentum.restart())
        words = momentum.lets_in()
        check("and the phone is a stranger again", "error" in words and momentum.devices() == 0, words)
        words = momentum.pair()
        check("it pairs with a code", words is not None and words.get("bonded") == "1", words)
        momentum.launcher("pull", KEYS, given.theirs)
        after = given.theirs.read_bytes()
        check("and makes a file with other keys", after[:1] == ours[:1] and after[ROOT_KEYS] != ours[ROOT_KEYS], after[:40].hex())
    finally:
        ble_check.fe(momentum.bench, "stop")
    return 0 if held else 1


if __name__ == "__main__":
    sys.exit(main())
