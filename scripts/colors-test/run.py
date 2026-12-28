#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/colors_test.rs in the emulator, and measures what the three LEDs of any color get on their wire.

    cargo firmware --example colors_test
    run.py target/thumbv7em-none-eabihf/release/examples/colors_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one, with our patches: they let a pin say when it moves. It ends
with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import os
import sys
import tempfile
from collections.abc import Callable, Iterable
from itertools import pairwise
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge  # noqa: E402

# In nanoseconds, from the data sheets of Opsco for four kinds of SK6805: 2427 (its first one), EC10 Rev. 01, EC14 Rev. 01
# and EC15 Rev. 05. A time is right when all four allow it.
HIGH = {0: (200, 400), 1: (650, 750)}
LOW_AT_LEAST = {0: 800, 1: 450}
PERIOD_AT_LEAST = 1200
LOW_AT_MOST = 20_000
QUIET = 200_000
"""After it they show what they got. One kind does so after 80 us already."""
CUT_OFF = 80_000

MOTOR = 1_000_000
"""What is high for longer is felt."""
REST = 500_000_000
"""Between two parts of the example."""

Light = tuple[int, int, int]
Lights = tuple[Light, ...]


class Pulse(NamedTuple):
    at: int
    high: int
    low: int
    """Until the next one."""

    @property
    def bit(self) -> int:
        return int(self.high > 500)


class Burst(NamedTuple):
    pulses: list[Pulse]

    @property
    def at(self) -> int:
        return self.pulses[0].at

    @property
    def length(self) -> int:
        last = self.pulses[-1]
        return last.at + last.high - self.at

    @property
    def is_felt(self) -> bool:
        return self.pulses[0].high > MOTOR

    @property
    def lights(self) -> Lights | None:
        """What it says, or nothing when it was cut off."""
        if len(self.pulses) != 72:
            return None
        bits = "".join(str(pulse.bit) for pulse in self.pulses)
        green, red, blue = ([int(bits[at : at + 8], 2) for at in range(color, 72, 24)] for color in (0, 8, 16))
        return tuple(zip(red, green, blue, strict=True))


def parts(trace: Path) -> list[list[Burst]]:
    """All that happened, cut where the example rested."""
    edges = [tuple(map(int, line.split())) for line in trace.read_text().splitlines()]
    rises = [(at, fall) for (at, level), (fall, _) in pairwise(edges) if level]
    ends = [at for at, _ in rises[1:]] + [rises[-1][1] + 10 * REST]
    pulses = [Pulse(at, fall - at, end - fall) for (at, fall), end in zip(rises, ends, strict=True)]
    found: list[list[Burst]] = [[]]
    burst: list[Pulse] = []
    for pulse in pulses:
        burst.append(pulse)
        if pulse.low > CUT_OFF:
            found[-1].append(Burst(burst))
            burst = []
        if pulse.low > REST:
            found.append([])
    return found[:-1]


def dimmed(lights: Lights, level: int) -> Lights:
    return tuple(tuple(part * level // 255 for part in light) for light in lights)


def fade(start: int, end: int, is_slow: bool = False) -> list[int]:
    """The levels of the display after the first one, as `Way` in crates/parts has them."""
    step = 26 if end > start else -4 if is_slow else -26
    return [*range(start + step, end, step), end]


def upstreams(hue: int, strength: int, level: int) -> Light:
    """`hsv2rgb` of its lib/toolbox/colors.c."""
    if not strength:
        return level, level, level
    region, remainder = hue // 43, hue % 43 * 6
    p = level * (255 - strength) >> 8
    q = level * (255 - (strength * remainder >> 8)) >> 8
    t = level * (255 - (strength * (255 - remainder) >> 8)) >> 8
    return [(level, t, p), (q, level, p), (p, level, t), (p, q, level), (t, p, level), (level, p, q)][min(region, 5)]


def rainbow(hue: int, strength: int, level: int, is_wave: bool) -> Lights:
    """`rainbow_timer` of its lib/drivers/rgb_backlight.c."""
    return tuple(upstreams((hue + ahead) % 256, strength, level) for ahead in ((0, 50, 150) if is_wave else (0, 0, 0)))


STILL: Lights = ((255, 69, 0), (0, 0, 255), (255, 255, 255))
DARK: Lights = ((0, 0, 0),) * 3
Check = Callable[[list[Burst]], str | None]
"""What is wrong with a part, or nothing."""


def shows(wanted: Iterable[Lights], is_disturbed: bool = False) -> Check:
    wanted = list(wanted)

    def check(bursts: list[Burst]) -> str | None:
        got = [burst.lights for burst in bursts if not (is_disturbed and burst.lights is None)]
        if is_disturbed and len(got) == len(bursts):
            return "nothing cut a burst off, so this shows nothing"
        return None if got == wanted else f"it shows {got}, and not {wanted}"

    return check


def feels(bursts: list[Burst]) -> str | None:
    is_right = len(bursts) == 1 and bursts[0].is_felt and abs(bursts[0].length - 20_000_000) < 100_000
    return None if is_right else f"{len(bursts)} bursts, and not one push of 20 ms"


def moves(hue: int, step: int, every: int, count: int, strength: int, is_wave: bool) -> Check:
    def check(bursts: list[Burst]) -> str | None:
        hues = [(hue + step * index) % 256 for index in range(1, count + 1)]
        if why := shows([*(rainbow(at, strength, 255, is_wave) for at in hues), DARK])(bursts):
            return why
        times = [(after.at - before.at) / 1_000_000 for before, after in pairwise(bursts[:-1])]
        return None if all(abs(time - every) < 1 for time in times) else f"it moves after {times} ms"

    return check


def goes_out(bursts: list[Burst]) -> str | None:
    """A rainbow and then the dark, where nothing moves any more."""
    allowed = {rainbow(hue, 255, level, True) for hue in range(256) for level in (255, *fade(255, 0, True))}
    if any(burst.lights not in allowed for burst in bursts):
        return "a color that is not in a rainbow"
    return None if bursts[-1].lights == DARK and len(bursts) > 5 else "it does not end in the dark"


def comes_back(bursts: list[Burst]) -> str | None:
    is_right = len(bursts) > 5 and bursts[-1].lights == STILL
    return None if is_right else "the rainbow does not go on, or does not end"


def still(start: int, end: int, is_slow: bool = False) -> list[Lights]:
    return [dimmed(STILL, level) for level in fade(start, end, is_slow)]


RED: Lights = ((127, 0, 0),) * 3
PARTS: list[tuple[str, Check]] = [
    ("nothing but a push of the motor before the person has them", feels),
    ("three colors", shows([STILL])),
    ("they go dark with the display", shows(still(255, 0, True))),
    ("and come back with it", shows(still(0, 255))),
    ("half as bright", shows(still(255, 127))),
    ("colors that a job tries, and the ones before", shows([RED, dimmed(STILL, 127)])),
    ("as bright as before", shows(still(127, 255))),
    ("a wave", moves(0, 5, 100, 11, 255, True)),
    ("a wave the other way", moves(55, -5, 100, 11, 255, True)),
    ("all three in one color", moves(0, 25, 250, 5, 128, False)),
    ("a rainbow stands still in the dark", goes_out),
    ("and goes on in the light", comes_back),
    ("they go out when the person has them no longer", shows([DARK])),
    ("and then the motor is one again", feels),
    ("with an interrupt every 37 us", shows([STILL])),
    ("cut off, and sent again", shows(still(255, 0, True), is_disturbed=True)),
    ("the same in the light", shows(still(0, 255), is_disturbed=True)),
    ("the device turns off", shows(still(255, 0))),
]


def look_at_times(bursts: list[Burst]) -> list[tuple[str, bool, str]]:
    """Of all pulses that are for the LEDs."""
    found = []
    pulses = [pulse for burst in bursts for pulse in burst.pulses]
    inside = [pulse for burst in bursts for pulse in burst.pulses[:-1]]
    for bit, name in ((0, "a 0"), (1, "a 1")):
        highs = [pulse.high for pulse in pulses if pulse.bit == bit]
        least, most = HIGH[bit]
        is_right = least <= min(highs) and max(highs) <= most
        found.append((f"high for {name}", is_right, f"{min(highs)} to {max(highs)} ns, of {least} to {most}"))
        lows = [pulse.low for pulse in inside if pulse.bit == bit]
        least = LOW_AT_LEAST[bit]
        is_right = least <= min(lows)
        found.append((f"low after {name}", is_right, f"{min(lows)} ns or more, of {least}"))
    whole = [pulse.high + pulse.low for burst in bursts if burst.lights for pulse in burst.pulses[:-1]]
    typical = sorted(whole)[len(whole) // 2]
    is_right = min(whole) >= PERIOD_AT_LEAST
    found.append(("from one to the next", is_right, f"{min(whole)} ns or more, {typical} mostly, of {PERIOD_AT_LEAST}"))
    longest = max(pulse.low for burst in bursts if burst.lights for pulse in burst.pulses[:-1])
    found.append(("low when all of it came", longest <= LOW_AT_MOST, f"{longest} ns or less, of {LOW_AT_MOST}"))
    quiet = min(burst.pulses[-1].low for burst in bursts)
    found.append(("quiet after each", quiet > QUIET, f"{quiet // 1000} us or more, of {QUIET // 1000}"))
    lengths = sorted(burst.length for burst in bursts if burst.lights)
    found.append(("all three of them", True, f"{lengths[0] / 1000:.1f} us, and {lengths[-1] / 1000:.1f} when disturbed"))
    return found


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="colors-test-") as folder:
        trace = Path(folder) / "trace"
        os.environ["OXIFLIPPER_PIN_TRACE"] = f"A8={trace}"
        answer = judge(__doc__)
        if answer == 4:
            return answer
        found = parts(trace)
    heard = [("the parts", len(found) == len(PARTS), f"{len(found)} of {len(PARTS)}")]
    for (what, check), bursts in zip(PARTS, found, strict=False):
        why = check(bursts)
        cut = sum(burst.lights is None and not burst.is_felt for burst in bursts)
        heard.append((what, why is None, why or f"{len(bursts)} times" + f", {cut} of them cut off" * bool(cut)))
    heard += look_at_times([burst for bursts in found for burst in bursts if not burst.is_felt])
    for what, is_right, more in heard:
        print(f"  {'ok ' if is_right else 'BAD'} {what}: {more}")
    return max(answer, *(int(not is_right) for _, is_right, _ in heard))


if __name__ == "__main__":
    sys.exit(main())
