#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/air_test.rs in the emulator with an app on its card, plays the remotes that the app learns, presses
the keys that it waits for, and compares what was in the air with what the app gave.

    cargo apps
    cargo firmware --example air_test
    run.py target/thumbv7em-none-eabihf/release/examples/air_test target/apps EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. Its patches tell what the timer of the light does. It needs
mkfs.vfat and mtools. It ends with 0 when all was right, 1 when it was not, and 4 when the emulator did not run.
"""

import argparse
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import CHECK, MARK, PATIENCE, STATE, NoEmulator, Trial, tell  # noqa: E402

REMOTE = 433_940_000
BEATS = 64
"""Of the clock, in a microsecond."""
WAVE = 1684
"""Of 38 kHz, in beats. An edge of the light is where a wave ends."""
LONGEST = 60_000_000
"""For how long an app may be on the air with one key, in microseconds."""
STEP = 50_000
"""How far that may be from what the emulator recorded."""

Pulses = list[int]
"""Lengths in microseconds, which are negative while nothing is sent."""


def signed(lengths: list[int]) -> Pulses:
    return [-length if at % 2 else length for at, length in enumerate(lengths)]


LEARNED = signed([200 + at * 7919 % 1500 for at in range(199)])
KNOWN = signed([350 + at * 104_729 % 900 for at in range(601)])
MADE = signed([300 + at * 7919 % 701 for at in range(3000)])[:-1]
"""As in firmware/apps/examples/radios.rs. Nobody can tell how long the pause at the end is."""


def joined(pulses: Pulses) -> Pulses:
    row: Pulses = []
    for pulse in pulses:
        if row and (row[-1] > 0) == (pulse > 0):
            row[-1] += pulse
        elif pulse:
            row.append(pulse)
    return row


def make_card(path: Path, apps: Path) -> None:
    lines = [KNOWN[at : at + 512] for at in range(0, len(KNOWN), 512)]
    known = path.with_suffix(".sub")
    known.write_text(
        f"Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: {REMOTE}\nPreset: FuriHalSubGhzPresetOok650Async\n"
        "Protocol: RAW\n" + "".join(f"RAW_Data: {' '.join(map(str, line))}\n" for line in lines)
    )
    for call in (
        ("truncate", "-s", "64M", path),
        ("mkfs.vfat", "-F", "32", "-s", "1", path),
        ("mmd", "-i", path, "::apps", "::subghz"),
        ("mcopy", "-i", path, apps / "radios.oxi", "::apps/radios.oxi"),
        ("mcopy", "-i", path, known, "::subghz/known.sub"),
    ):
        subprocess.run(call, check=True, stdout=subprocess.DEVNULL)


class Air(Trial):
    is_right = True
    trace_starts = 0
    signals = 0
    """How often the radio was on the air when somebody last looked."""

    def check(self, what: str, got: object, wanted: object) -> None:
        self.is_right &= tell(what, got, wanted)

    def times(self) -> int:
        return sum(line.endswith(" TX") for line in self.look_at("subghz", "states").splitlines())

    def last_on_air(self) -> float:
        """For how long, in microseconds. One mark without an end has no edges, so only the state of the chip tells."""
        states = [line.split() for line in self.look_at("subghz", "states").splitlines()]
        at = max(at for at, (_, state) in enumerate(states) if state == "TX")
        return (int(states[at + 1][0]) - int(states[at][0])) / 1000

    def light(self) -> Pulses:
        """What the light did since the last key, from its first mark to its last, in beats."""
        with self.trace.open() as file:
            file.seek(self.trace_starts)
            lines = [line.split() for line in file]
        row, now, was_on = [], None, False
        for _, what, _, *registers in (line for line in lines if line[0] == "1"):
            words = [int(word, 16) for word in registers]
            is_on = bool(words[0] & 1)
            if what == "u":
                now = words
            # The turn that it starts with was put there by hand.
            if is_on and now and (what == "u" or not was_on):
                _, _, modes, _, prescaler, reload, _, repeats, *_ = now
                length = (reload + 1) * (prescaler + 1) * (repeats + 1)
                row.append(length if modes >> 4 & 7 == 0b111 else -length)
            was_on = is_on
        row = joined(row)
        first = 0 if row and row[0] > 0 else 1
        return row[first : len(row) - (bool(row) and row[-1] < 0)]

    def compare(self, what: str, got: Pulses, wanted: Pulses, limit: float) -> None:
        self.check(f"  {what}: pulses", len(got), len(wanted))
        off = [abs(one - other) for one, other in zip(got, wanted)]
        self.check(f"  {what}: off by {max(off, default=0)} at most, of {limit}", max(off, default=0) <= limit, True)

    def radio_sent(self, wanted: Pulses) -> None:
        frequency, *pulses = self.look_at("subghz", "tx").split(",")
        self.check("  where it went out", frequency, f"@{REMOTE}")
        self.compare("the radio, in us", joined([int(pulse) for pulse in pulses]), wanted, 1)

    def light_sent(self, wanted: Pulses) -> None:
        # Each edge waits for the end of a wave, and none of them is late for the ones before.
        self.compare("the light, in beats", self.light(), [pulse * BEATS for pulse in wanted], WAVE)

    def rests(self) -> None:
        self.check("  the chip sleeps", self.look_at("subghz", "states").split()[-1], "SLEEP")
        self.check("  nothing joins the antenna", self.look_at("subghz", "antenna"), "isolated")

    def look(self, what: str) -> None:
        times = self.times()
        new, self.signals = times - self.signals, times
        self.rests()
        match what:
            case "the light is what it learned":
                self.light_sent(LEARNED)
            case "the light is what it made":
                self.light_sent(MADE)
            case "the radio sent what it learned":
                self.radio_sent(LEARNED)
            case "the radio sent what it made":
                self.radio_sent(MADE)
            case "the radio sent what is in the file":
                self.radio_sent(KNOWN)
            case "nothing more went out":
                self.check("  times on the air", new, 0)
                self.check("  the light", self.light(), [])
            case "one signal, as long as it may be":
                self.check("  times on the air", new, 1)
                length = self.last_on_air()
                self.check(f"  {length / 1e6:.2f} s", LONGEST - STEP < length < LONGEST + STEP, True)
            case "one more signal":
                self.check("  times on the air", new, 1)
            case "the light is off":
                self.check("  times on the air", new, 0)
                length = sum(map(abs, self.light())) / BEATS / 1e6
                # Who presses Back here takes longer than a person, and the example says how long it went on after that.
                self.check(f"  it was on for {length:.2f} s", length > 0, True)

    def answer(self, what: str) -> None:
        """Does what the example waits for."""
        if what == "a remote is there":
            self.give("ir", "rx", ",".join(str(abs(pulse)) for pulse in LEARNED))
        elif what == "a remote is on the air":
            self.give("subghz", "rx", f"@{REMOTE},{','.join(map(str, LEARNED))}")
        elif what.startswith(("OK: ", "Back: ")):
            if what.startswith("OK"):
                self.trace_starts = self.trace.stat().st_size if self.trace.exists() else 0
            self.press("ret" if what.startswith("OK") else "backspace")
        elif what.startswith("look: "):
            self.look(what.removeprefix("look: "))
            self.press("right")

    def try_all(self, trace: Path) -> None:
        self.trace = trace
        shown, moved = 0, time.monotonic()
        while time.monotonic() < moved + 4 * PATIENCE:
            time.sleep(0.05)
            memory = self.after(MARK)
            if memory is None:
                continue
            is_over, count, _ = STATE.unpack_from(memory)
            for at in range(shown, count):
                what, got, wanted = CHECK.unpack_from(memory, STATE.size + at * CHECK.size)
                what = what.rstrip(bytes(1)).decode()
                self.check(what, got, wanted)
                self.answer(what)
                shown, moved = count, time.monotonic()
            if is_over:
                self.rests()
                self.check("what the data sheet forbids", self.look_at("subghz", "misuse"), "")
                return
            if fault := self.fault():
                self.check("it gets to its end", fault, "")
                return
        self.check("it gets to its end", "it hangs", "")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("apps", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="air-test-") as folder:
        card, trace = Path(folder) / "card.img", Path(folder) / "trace"
        make_card(card, given.apps)
        os.environ["OXIFLIPPER_TIMER_TRACE"] = str(trace)
        try:
            with Air(given.firmware.resolve(), given.emulator.resolve(), card=card) as trial:
                trial.try_all(trace)
                return 0 if trial.is_right else 1
        except NoEmulator as trouble:
            print(trouble, file=sys.stderr)
            return 4


if __name__ == "__main__":
    sys.exit(main())
