#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Walks through the whole firmware in the emulator, as a person with six keys would, and measures what the platform
promises to every screen.

    run.py FIRMWARE [--steps N] [--card IMAGE] [--only en,landscape] [--pictures FOLDER]

FIRMWARE is the .elf that `cargo firmware` makes. It is walked four times: in English and in Portuguese, in landscape
and in portrait. A step is one key, tried from one screen, and a walk ends when nothing is left to try or after N of
them. What it did not get to is counted at the end, and never taken for good.

Each screen has a line with

    stack     how many bytes of it were never used, from the start to here by the shortest way
    wait      the longest time for which no other task had a turn: the instructions, at 16 ns each, and the wire to the
              display, 2.1 ms for a picture, which the emulator does not count. A real core takes more for each
              instruction, so this finds what is too slow by far, and not what is only just within it
    answer    from the key to the first picture that is another one, with the wire
    back      the key that leaves it, and the number of the screen where that leads

It fails when less than 2 KB of the stack is left, when something waits for more than 8 ms, when Back and a held Back
lead from a screen to nowhere or around in a circle, when the firmware crashes, hangs, starts again or turns itself off,
and when something was sent. Each fault comes with its keys from a cold start, and those are pressed once more by
themselves to see whether it comes again.

It never confirms what sends, writes or erases. It finds those rows by their words, in reading.py, and lists them. Such
a word on a screen that it cannot read is not found, so it also looks at what the emulator says went out. It knows a
screen again by its words and where they are, and one without words by its dots.

It ends with 0 when all held, 1 with a fault, 2 when the call was wrong, 3 when it did not find the way to a language or
a way to hold it, 4 when the emulator did not run, and 5 when this script is what broke.
"""

import argparse
import re
import sys
import traceback
from collections.abc import Iterator
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from machine import BROKEN, CRASHED, Failure, Wait, write_png
from walk import LANGUAGES, MS, Limits, Walk, said

LIMITS = Limits(stack=2048, wait=8 * MS)
GRIPS = ("landscape", "portrait")


def walked(firmware: Path, card: Path | None, language: str, grip: str, steps: int) -> Walk | tuple[int, str]:
    walk = Walk(firmware, card, language, grip, steps, LIMITS)
    try:
        walk.run()
    except Failure as failure:
        # It does not get out of this process whole.
        return failure.code, f"{walk.name}: {failure}"
    return walk


def milliseconds(time: int) -> str:
    return f"{time / MS:.1f}"


def told(walk: Walk) -> Iterator[str]:
    ended = "it ended" if walk.not_tried else "nothing was left to try"
    yield f"== {walk.name}: {len(walk.screens)} screens, {ended} after {walk.steps} steps"
    if walk.start:
        wait = milliseconds(walk.start.wait.whole())
        yield f"The start: {walk.start.stack} bytes of the stack left, {wait} ms the longest wait"
    if walk.keys:
        yield f"To get there from a cold start: {said(walk.keys)}. Every way below begins with that"
    yield f"{'':>4}  {'stack':>6} {'wait':>5} {'answer':>6}  {'back':<15} screen, and its keys"
    for screen in walk.screens:
        answer = "-" if screen.answer is None else milliseconds(screen.answer)
        if screen.back:
            back = f"{screen.back[0]} to {screen.back[1]}"
        else:
            back = "NONE" if screen.is_stuck else "the first one" if walk.is_first(screen.page) else "not known"
        keys = said(screen.keys[len(walk.keys) :])
        moves = ", moves" if screen.moves else ""
        yield (
            f"{screen.number:>4}  {screen.stack:>6} {milliseconds(screen.wait.whole()):>5} {answer:>6}  {back:<15} "
            f"{screen.name}{moves} ({keys})"
        )
    if walk.others:
        yield f"Held in another way, only looked at and left again: {', '.join(sorted(walk.others))}"
    if walk.left_out:
        yield "Left out, because of their words:"
        for out in walk.left_out:
            yield f"  {out.place}: {out.key} on {out.words!r}, which {out.why}"
    if walk.not_tried:
        yield f"NOT TRIED: {walk.not_tried} keys on {sum(bool(screen.to_try) for screen in walk.screens)} screens"
    for fault in walk.faults:
        again = "came" if fault.comes_again else "did NOT come"
        yield f"FAULT, {fault.kind}, {fault.place}: {fault.says}. It {again} again from a cold start"
        yield f"  Keys: {said(fault.keys)}"


def keep_pictures(walk: Walk, folder: Path) -> None:
    for screen in walk.screens:
        name = re.sub(r"[^a-z0-9]+", "-", screen.name.lower()).strip("-")
        path = folder / f"{walk.language}-{walk.grip}" / f"{screen.number:03}-{name}.png"
        path.parent.mkdir(parents=True, exist_ok=True)
        write_png(screen.page.dots, path)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path, metavar="FIRMWARE")
    parser.add_argument("--steps", type=int, default=400, metavar="N", help="at most, for each walk (400)")
    parser.add_argument("--card", type=Path, metavar="IMAGE", help="its SD card. Nothing is written to the image")
    parser.add_argument("--only", metavar="LANGUAGE,GRIP", help="one of the four walks")
    parser.add_argument("--pictures", type=Path, metavar="FOLDER", help="where to keep a picture of each screen")
    parser.add_argument("--at-once", type=int, default=2, metavar="N", help="walks beside each other (2)")
    given = parser.parse_args()
    for path in (given.firmware, given.card):
        if path and not path.is_file():
            parser.error(f"{path} is not a file")
    if given.steps < 1 or given.at_once < 1:
        parser.error("less than one is not a number of steps or walks")
    kinds = [(language, grip) for language in LANGUAGES for grip in GRIPS]
    if given.only:
        kinds = [kind for kind in kinds if ",".join(kind) == given.only]
        if not kinds:
            parser.error(f"{given.only} is not a language and a way to hold it, such as pt-BR,portrait")

    longest, least, faults, steps = Wait(0, 0), sys.maxsize, 0, 0
    with ProcessPoolExecutor(given.at_once, max_tasks_per_child=1) as walks:
        card = given.card and given.card.absolute()
        going = [walks.submit(walked, given.firmware.absolute(), card, *kind, given.steps) for kind in kinds]
        for walk in (one.result() for one in going):
            if isinstance(walk, tuple):
                raise Failure(*walk)
            print("\n".join(told(walk)) + "\n", flush=True)
            if given.pictures:
                keep_pictures(walk, given.pictures)
            looks = [look for look in (walk.start, *walk.screens) if look]
            longest = max(longest, *(look.wait for look in looks), key=Wait.whole)
            least = min(least, *(look.stack for look in looks))
            faults += len(walk.faults)
            steps += walk.steps
    print(
        f"In all: {steps} steps, at least {least} bytes of the stack left, {milliseconds(longest.whole())} ms "
        f"the longest wait ({milliseconds(longest.work)} of work, {milliseconds(longest.wire)} of the wire), "
        f"{faults} faults"
    )
    return CRASHED if faults else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Failure as failure:
        print(failure, file=sys.stderr)
        sys.exit(failure.code)
    except Exception:  # Python would end with 1, which says that the firmware has a fault.
        traceback.print_exc()
        sys.exit(BROKEN)
