# SPDX-License-Identifier: GPL-3.0-only
"""The program of run.py in the emulator: its keys, its card, and what it says about itself."""

import struct
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import RAM, RAM_SIZE, NoEmulator, Trial

MARK = b"oxi look test 1\0"
ANSWERS, SHOWS, SCREENS, JOBS, LIGHTS, FUTURES = 16, 32, 16, 8, 3, 3
NUMBERS = struct.Struct(f"<5I{2 * ANSWERS}I6I{3 * JOBS}I{1 + SCREENS}I{1 + SHOWS}I{LIGHTS}I{1 + FUTURES}I")
TEXTS = struct.Struct("<" + "32s" * (2 + SCREENS + JOBS) + "1024s")
GOES_ON, DONE, STOPPED = 1000, 1001, 1002
FAILED, IN_USE = 17, 29
"""Codes of a problem."""
OUT, READY = 0, 2
KEYS = {"OK": "ret", "Back": "backspace", "Up": "up", "Down": "down", "Left": "left", "Right": "right"}
PATIENCE = 300
"""In seconds, for what the device does by itself. A busy computer needs that many."""
NO_ANSWER = 0xFFFF_FFFF
CALM = 700
"""In milliseconds. After as long on the same screen the shell hears each key again: see crates/ui/src/guards.rs."""
STACK_END, PAINT = 0x2001_4000, b"\xcc"
"""memory.x and cortex-m-rt say so."""


class Wrong(Exception):
    pass


class Job(NamedTuple):
    work: str
    began_at: int
    ended_at: int
    ending: int


class Report(NamedTuple):
    """The one of the firmware, with its order in `read`. Times are in milliseconds since its start."""

    now: int
    keys: int
    key_at: int
    pictures: int
    picture_at: int
    answers: list[tuple[int, int]]
    """What was free of the arena when each of the last keys went down, and how many microseconds its picture took."""
    dressed: int
    dressed_at: int
    is_themed: int
    lost: int
    """How often a theme was taken from the screens."""
    card: int
    job: int
    jobs: dict[int, Job]
    screens: list[tuple[str, int]]
    shows: int
    shown_at: list[int]
    lights: tuple[int, ...]
    stood_still: int
    futures: tuple[int, ...]
    theme: str
    plays: str
    picture: bytes

    @classmethod
    def read(cls, memory: bytes) -> "Report":
        numbers = iter(NUMBERS.unpack_from(memory))
        take = lambda count: tuple(next(numbers) for _ in range(count))
        *texts, picture = TEXTS.unpack_from(memory, NUMBERS.size)
        theme, plays, *names = (text.rstrip(b"\0").decode(errors="replace") for text in texts)

        first = take(5)
        answers = [take(2) for _ in range(ANSWERS)]
        answers = [answers[number % ANSWERS] for number in last(first[1], ANSWERS)]
        first += (answers, *take(6))
        job, pasts = first[-1], [take(3) for _ in range(JOBS)]
        works = {number: Job(names[SCREENS + number % JOBS], *pasts[number % JOBS]) for number in last(job + 1, JOBS)}
        works.pop(0, None)
        (screens,), since = take(1), take(SCREENS)
        seen = [(names[number % SCREENS], since[number % SCREENS]) for number in last(screens, SCREENS)]
        (shows,), shown = take(1), take(SHOWS)
        shown_at = [shown[number % SHOWS] for number in last(shows, SHOWS)]
        return cls(*first, works, seen, shows, shown_at, take(LIGHTS), *take(1), take(FUTURES), theme, plays, picture)

    @property
    def screen(self) -> str:
        return self.screens[-1][0] if self.screens else ""

    @property
    def is_out(self) -> bool:
        return self.card == OUT

    @property
    def is_playing(self) -> bool:
        job = self.last_job("home.dolphin")
        return job is not None and job.ending == GOES_ON

    @property
    def is_quiet(self) -> bool:
        """Nobody works on the themes, and the screen says what came of it."""
        works = any(job.ending == GOES_ON for job in self.jobs.values() if job.work in ("look.use", "look.themes"))
        return not works and self.is_calm

    @property
    def is_calm(self) -> bool:
        changes = (since for _, since in self.screens[-1:])
        ends = (job.ended_at for job in self.jobs.values())
        return self.now > max(self.key_at, self.dressed_at, *changes, *ends) + CALM

    def dark(self, x: int, y: int, width: int, height: int) -> int:
        """How many dots are, in this part of the display."""
        dots = ((at, row) for row in range(y, y + height) for at in range(x, x + width))
        return sum(self.picture[row // 8 * 128 + at] >> row % 8 & 1 for at, row in dots)

    @property
    def bar(self) -> int | None:
        """The number of the picture of an animation that shows, as card.py draws them."""
        dark = [column for column in range(16) if self.dark(8 * column, 20, 8, 44) == 8 * 44]
        return dark[0] if len(dark) == 1 else None

    def last_job(self, work: str) -> Job | None:
        return next((job for _, job in sorted(self.jobs.items(), reverse=True) if job.work == work), None)

    def __str__(self) -> str:
        jobs = ", ".join(f"{job.work} {job.ending} ({job.began_at} to {job.ended_at})" for job in self.jobs.values())
        return f"{self.now} ms, {self.screen}, theme {self.theme!r} {self.is_themed}, plays {self.plays!r} {self.shows}, {jobs}"


def last(count: int, most: int) -> range:
    return range(max(count - most, 0), count)


class Device(Trial):
    def __init__(self, firmware: Path, emulator: Path, card: Path | None, flash: bytes | None = None):
        super().__init__(firmware.absolute(), emulator.absolute(), card=card, flash=flash)

    def report(self) -> Report:
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end:
            if memory := self.after(MARK):
                return Report.read(memory)
            time.sleep(0.05)
        raise NoEmulator(f"it says nothing {self.fault()}")

    def until(self, what: str, holds: Callable[[Report], object]) -> Report:
        """What it says when this is so for the first time."""
        end = time.monotonic() + PATIENCE
        while not holds(report := self.report()):
            if time.monotonic() > end:
                raise Wrong(f"{what} does not come: {report} {self.fault()}")
        return report

    def type(self, *keys: str) -> Report:
        """Presses them, one after the other, each once the one before was heard."""
        for key in keys:
            count = self.report().keys
            self.press(KEYS[key])
            self.until(f"key {key}", lambda now: now.keys > count and now.is_calm)
        return self.report()

    def type_at_once(self, *keys: tuple[str, int]) -> None:
        """The emulator holds each for so many milliseconds of its own and waits as long after it, however busy this
        computer is."""
        for key, millis in keys:
            self.ask(f"sendkey {key} {millis}")

    def stack_used(self) -> int:
        """At most since the first screen was there, in bytes."""
        memory = Path(self.scratch.name) / "stack"
        self.ask(f'pmemsave {RAM} {RAM_SIZE} "{memory}"')
        ram = memory.read_bytes()[: STACK_END - RAM]
        return len(ram) - ram.rindex(PAINT * 256) - 256

