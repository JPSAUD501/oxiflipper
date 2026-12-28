#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/comfort_test.rs in the emulator, and says whether light, contrast, touch and sound were right.

    cargo firmware --example comfort_test
    run.py target/thumbv7em-none-eabihf/release/examples/comfort_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one, with our patches: they let the timer of the speaker count
and say what it does. It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.
"""

import os
import sys
import tempfile
from itertools import groupby, pairwise, takewhile
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import judge  # noqa: E402

BEATS = 64
"""Of the clock, in a microsecond."""


class Turn(NamedTuple):
    """What the timer of the speaker had when it went around, or after something was written to it."""

    is_round: bool
    at: int
    """In nanoseconds."""
    is_on: bool
    prescaler: int
    last: int
    repeats: int
    width: int


def turns(trace: Path) -> list[Turn]:
    found = []
    for line in trace.read_text().splitlines():
        timer, what, at, *registers = line.split()
        if timer == "16":
            control, _, _, _, prescaler, last, repeats, _, width, *_ = (int(word, 16) for word in registers)
            found.append(Turn(what == "u", int(at), bool(control & 1), prescaler, last, repeats, width))
    return found


def look_at_tones(all_turns: list[Turn]) -> list[tuple[str, bool, str]]:
    """Each tone with its length in milliseconds, in the order in which they were heard. The streams come after them."""
    done = [(988, 70), (1319, 160)]
    wanted = [(988, 50), (1319, 70), (988, 80), *done, (1319, 25), (988, 20), *done, (440, 100), (880, 100), (1760, 50)]
    heard: list[tuple[int, float]] = []
    end = 0
    for now, after in pairwise(takewhile(lambda turn: turn.repeats == 0, all_turns)):
        # What is shorter is between two writes.
        if now.is_on and now.width != 0 and after.at - now.at > 100_000:
            tone = round(BEATS * 1_000_000 / ((now.prescaler + 1) * (now.last + 1)))
            start = now.at
            if heard and heard[-1][0] == tone and now.at - end < 100_000:
                start = end - heard.pop()[1] * 1_000_000
            heard.append((tone, (after.at - start) / 1_000_000))
            end = after.at
    is_right = [tone for tone, _ in heard] == [tone for tone, _ in wanted] and all(
        abs(length - time) < 7 for (_, length), (_, time) in zip(heard, wanted, strict=True)
    )
    return [("the tones", is_right, ", ".join(f"{tone} Hz for {length:.0f} ms" for tone, length in heard))]


def look_at_stream(all_turns: list[Turn], rate: int, wave: int, times: int, is_late: bool) -> tuple[str, bool, str]:
    row = [turn for turn in all_turns if turn.is_round and (turn.last, turn.repeats) == (wave - 1, times - 1)]
    silence = wave // 2
    first = next((at for at, turn in enumerate(row) if turn.width != silence), 0)
    end = next((at for at in range(len(row), 0, -1) if row[at - 1].width != silence), 0)
    row = row[first:end]
    samples = [turn.width - silence for turn in row if turn.width != silence]
    steps = {one.at - other.at for other, one in pairwise(row)}
    step = 1_000_000_000 * wave * times / (BEATS * 1_000_000)
    is_right = (
        samples == [1 + index % 900 for index in range(3000)]
        and (len(row) > len(samples)) == is_late
        and all(abs(one - step) < 1000 for one in steps)
    )
    return (
        f"{rate} samples in a second",
        is_right,
        f"{len(samples)} of them and {len(row) - len(samples)} of silence, {min(steps, default=0)} to"
        f" {max(steps, default=0)} ns apart",
    )


def look_at_radio(all_turns: list[Turn]) -> tuple[str, bool, str]:
    """A sample is 31.25 us, so the signal is 16 of them high and 32 low. After the first one the player finds out how far
    behind the radio it has to stay."""
    row = [turn.width for turn in all_turns if turn.is_round and (turn.last, turn.repeats) == (1999, 0)]
    runs = [(width, len(list(same))) for width, same in groupby(row)][1:-1]
    is_right = runs == [(1999, 16), (0, 48), *([(1999, 16), (0, 32)] * 99)[:-1]]
    return "what a radio heard", is_right, f"{len(runs)} pulses, {sorted(set(runs))}"


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="comfort-test-") as folder:
        trace = Path(folder) / "trace"
        os.environ["OXIFLIPPER_TIMER_TRACE"] = str(trace)
        answer = judge(__doc__)
        if answer == 4:
            return answer
        found = turns(trace)
    heard = [
        *look_at_tones(found),
        look_at_stream(found, 16_000, 2000, 2, is_late=False),
        look_at_stream(found, 8_000, 2667, 3, is_late=True),
        look_at_radio(found),
    ]
    for what, is_right, more in heard:
        print(f"  {'ok ' if is_right else 'BAD'} {what}: {more}")
    return max(answer, *(int(not is_right) for _, is_right, _ in heard))


if __name__ == "__main__":
    sys.exit(main())
