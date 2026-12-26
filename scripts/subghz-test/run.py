#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/subghz_test.rs in the emulator, puts a remote on the air, presses the keys that it waits for,
and looks at the chip whenever it waits.

    cargo firmware --example subghz_test
    run.py target/thumbv7em-none-eabihf/release/examples/subghz_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. It ends with 0 when all was right, 1 when it was not, and 4
when the emulator did not run.
"""

import argparse
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import CHECK, MARK, PATIENCE, STATE, NoEmulator, Trial  # noqa: E402

REMOTE = 433_940_000
# On for as long as the emulator can have it, because its time runs faster than ours.
CARRIER = f"@{REMOTE}," + ",".join(["10000000,-1"] * 30_000)
# What the example sends, in microseconds. The emulator rounds each edge.
SENT = [100, -200, 300, -400, 500, -600, 700, -800, 900]


class Chip(Trial):
    is_right = True

    def tell(self, what: str, is_right: bool, more: str) -> None:
        self.is_right &= is_right
        print(f"  {'ok ' if is_right else 'BAD'} {what}: {more}", flush=True)

    def look_at(self, name: str) -> str:
        return self.ask(f"qom-get /machine/subghz {name}").strip().strip('"')

    def look(self, sent: list[int]) -> None:
        state = self.look_at("radio")
        self.tell("the chip sleeps", "state=sleep" in state, state)
        air = self.look_at("tx")
        frequency, *pulses = air.split(",")
        is_right = len(pulses) == len(sent) and all(abs(int(one) - other) <= 1 for one, other in zip(pulses, sent))
        self.tell("what went on the air", is_right and frequency == (f"@{REMOTE}" if sent else ""), air or "nothing")

    def answer(self, what: str) -> None:
        """Does what the example waits for."""
        if what == "it waits for Right":
            self.look([])
            file = Path(self.scratch.name) / "air"
            file.write_text(CARRIER)
            refused = self.ask(f"qom-set /machine/subghz rx file:{file}").strip()
            assert not refused, refused
            self.ask("sendkey right 30")
        elif what == "it waits for OK":
            self.look([])
            self.ask("sendkey ret 30")

    def try_all(self) -> None:
        shown, moved = 0, time.monotonic()
        while time.monotonic() < moved + PATIENCE:
            time.sleep(0.2)
            memory = self.after(MARK)
            if memory is None:
                continue
            is_over, count, _ = STATE.unpack_from(memory)
            for at in range(shown, count):
                what, got, wanted = CHECK.unpack_from(memory, STATE.size + at * CHECK.size)
                what = what.rstrip(bytes(1)).decode()
                self.tell(what, got == wanted, f"{got} for {wanted}")
                self.answer(what)
                shown, moved = count, time.monotonic()
            if is_over:
                self.look(SENT)
                forbidden = super().look_at("subghz", "misuse")
                self.tell("what the data sheet forbids", not forbidden, forbidden or "nothing")
                return
        self.tell("it gets to its end", False, self.fault() or "it hangs")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    try:
        with Chip(given.firmware.resolve(), given.emulator.resolve()) as trial:
            trial.try_all()
            return 0 if trial.is_right else 1
    except NoEmulator as trouble:
        print(trouble, file=sys.stderr)
        return 4


if __name__ == "__main__":
    sys.exit(main())
