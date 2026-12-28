#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/subghz_test.rs in the emulator, puts a remote and a packet on the air, presses the keys that it
waits for, talks to its chat, and looks at the chip meanwhile.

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
from trial import CHECK, MARK, PATIENCE, STATE, NoEmulator, Trial, tell  # noqa: E402

REMOTE = 433_940_000
# In microseconds, for as long as the emulator can have it, because its time runs faster than ours.
CARRIER = ",".join(["10000000,-1"] * 30_000)
PULSES = ",".join(["500,-1000"] * 30_000)
HEARD = b"from the other side"
SENT = b"and back to it"
SAID = (
    b"\x1b[0;33mOxi\x1b[0m: a text that is longer than two of the packets that go out for it, so that the "
    b"other side has to put it together again\r\n"
)
ANSWER = b"\x1b[0;33mMomentum\x1b[0m: and one that came in two of them, with nothing before or after\r\n"
# How the example says that it waits for a look at the chip.
LOOK = "OK once it looked: "
# A code of the example.
CODE = [100, -200, 300, -400, 500, -600, 700, -800, 900, -1000]


def packet(content: bytes) -> str:
    return (bytes([len(content)]) + content).hex().upper()


def pieces(text: bytes) -> list[bytes]:
    return [text[at : at + 60] for at in range(0, len(text), 60)]


class Chip(Trial):
    is_right = True
    # How many packets were out before the chat.
    before = 0

    def check(self, what: str, got: object, wanted: object) -> None:
        self.is_right &= tell(what, got, wanted)

    def of(self, name: str) -> str:
        return self.look_at("subghz", name)

    def sent(self) -> list[str]:
        return [line.partition(",")[2] for line in self.of("sent").splitlines()]

    def say(self, content: bytes, how: str = "") -> None:
        """Somebody else sends a packet, and this waits until it is over."""
        self.give("subghz", "packet", f"@{REMOTE},{how}{packet(content)}")
        while self.of("packet"):
            time.sleep(0.05)

    def signals(self) -> int:
        """How often it was on the air."""
        return sum(line.endswith(" TX") for line in self.of("states").splitlines())

    def rests(self) -> None:
        self.check("the chip sleeps", self.of("states").split()[-1], "SLEEP")
        self.check("nothing joins the antenna", self.of("antenna"), "isolated")

    def codes(self, count: int | None) -> None:
        """What went out last is so many codes, or `None` for some and a part of one."""
        frequency, *pulses = self.of("tx").split(",")
        self.check("it is where the remote is", frequency, f"@{REMOTE}")
        # The emulator says each edge in whole microseconds, and has no silence after the last pulse.
        wanted = CODE * (count or len(pulses) // len(CODE) + 1)
        close = [abs(int(one) - other) <= 1 for one, other in zip(pulses, wanted)]
        if count is None:
            self.check("it is codes", all(close[:-1]) and len(close) > len(CODE), True)
        else:
            self.check("so many pulses are right", sum(close), len(wanted) - 1)
            self.check("and no others are there", len(pulses), len(wanted) - 1)

    def answer(self, what: str, got: int) -> None:
        """Does what the example waits for, and looks at what it did."""
        match what:
            case "it waits for Right":
                self.give("subghz", "rx", f"@{REMOTE},{CARRIER}")
                self.press("right")
            case "it waits for Up":
                self.rests()
                self.give("subghz", "rx", f"@{REMOTE},{PULSES}")
                self.press("up")
            case "it waits for Down":
                self.rests()
                self.give("subghz", "rx", "@300000000,1")
                self.give("subghz", "signal", "-40 33")
                self.press("down")
                # The one with the wrong checksum is for nobody.
                for one in ("bad,", ""):
                    self.say(HEARD, one)
            case "it waits for an answer":
                # It sends each as Momentum's chat does.
                while len(self.sent()) < self.before + len(pieces(SAID)):
                    time.sleep(0.05)
                for piece in pieces(ANSWER):
                    self.say(piece)
            case "it waits for OK":
                self.rests()
                self.check("times on the air before OK", self.signals(), 0)
                self.press()
            case "it waits for Back":
                time.sleep(0.5)
                self.check("it sends without an end", self.of("states").split()[-1], "TX")
                self.press("backspace")
            case _ if what.startswith(LOOK):
                self.look(what.removeprefix(LOOK), got)
                self.press()

    def look(self, what: str, got: int) -> None:
        match what:
            case "nothing went out":
                self.check("times on the air", self.signals(), 0)
            case "three codes are out":
                self.codes(3)
            case "so many codes are out":
                self.codes(got)
            case "it is stopped":
                self.rests()
                self.codes(None)
            case "the packets are out":
                self.rests()
                self.check("the packet", self.sent()[0], packet(SENT))
                self.before = len(self.sent())
            case "all that was said is out":
                self.rests()
                self.check("the packets", self.sent()[self.before :], [packet(piece) for piece in 2 * pieces(SAID)])

    def try_all(self) -> None:
        shown, moved = 0, time.monotonic()
        while time.monotonic() < moved + PATIENCE:
            time.sleep(0.05)
            memory = self.after(MARK)
            if memory is None:
                continue
            is_over, count, _ = STATE.unpack_from(memory)
            for at in range(shown, count):
                what, got, wanted = CHECK.unpack_from(memory, STATE.size + at * CHECK.size)
                what = what.rstrip(bytes(1)).decode()
                self.check(what, got, wanted)
                self.answer(what, got)
                shown, moved = count, time.monotonic()
            if is_over:
                self.rests()
                self.check("what the data sheet forbids", self.of("misuse"), "")
                return
        self.check("it gets to its end", self.fault() or "it hangs", True)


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
