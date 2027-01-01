#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/look_test.rs in the emulator, and uses the themes and the first screen as a person does.

    cargo firmware --example look_test
    run.py [--stops N] [--pulls N] [--seed N] target/thumbv7em-none-eabihf/release/examples/look_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. The card is made by card.py, with themes and animations of
our own, and with the code that `cargo firmware` puts beside the program. It needs mkfs.vfat and mcopy.

What it presses goes through the shell, the works of the areas `look` and `home`, the card and the flash, all of them the
ones of the firmware. It ends with 0 when all is right, 1 when something is not, and 4 when the emulator did not run.

Times are those of the emulator: 16 ns for each instruction, and a card and a flash that are as quick as their wires.
"""

import argparse
import random
import sys
import tempfile
import time
from pathlib import Path

import card as cards
from card import POND, SHOWER, THEMES
from device import DONE, FAILED, GOES_ON, IN_USE, KEYS, NO_ANSWER, READY, STOPPED, Device, Job, Report, Wrong
from trial import NoEmulator

ROWS = ["", *sorted(THEMES)]
"""The rows of the screen of the themes after the one that says how to add one. The first is the original."""
GREEN = 0x00FF00
CODE = 12_000
"""In bytes. Nothing else takes as much of the arena for a moment."""
AT_ONCE = 100
"""In milliseconds. Back does what it does when it is let go, 60 ms after it went down."""


def check(what: str, holds: object, report: Report) -> None:
    if not holds:
        raise Wrong(f"{what}: {report}")


def say(what: str) -> None:
    print(f"ok  {what}", flush=True)


class Person:
    """Whoever holds the device, and knows on which row they are."""

    def __init__(self, device: Device, image: Path, code: Path):
        self.device, self.image, self.code = device, image, code
        self.row = 0

    def open_themes(self) -> Report:
        """From the dolphin."""
        self.device.type("Up", "OK")
        return self.reads_themes()

    def reads_themes(self, row: str | None = None) -> Report:
        """They are on this row then, or on that of the theme that is in use."""
        report = self.device.until("the list of themes", lambda now: now.screen == "look.themes" and now.is_quiet)
        job = report.last_job("look.themes")
        check("the themes are read", job and job.ending == DONE, report)
        self.row = ROWS.index(report.theme if row is None else row)
        return report

    def go_to(self, theme: str) -> Report:
        steps = ROWS.index(theme) - self.row
        self.row += steps
        return self.device.type(*["Down" if steps > 0 else "Up"] * abs(steps))

    def use(self, theme: str) -> tuple[Report, Job, int]:
        """What there is when it is over, its job, and after how many milliseconds the screens had it."""
        before = self.go_to(theme)
        self.device.type("OK")
        report = self.device.until(f"the end of {theme!r}", lambda now: now.job > before.job and now.is_quiet)
        job = report.last_job("look.use")
        assert job
        check("it says that the theme is coming", "look.theme.using" in names_since(before, report), report)
        return report, job, report.dressed_at - report.key_at

    def takes(self, theme: str) -> tuple[Report, int]:
        """Uses one that has nothing wrong."""
        report, job, after = self.use(theme)
        check("the theme is used", job.ending == DONE and report.theme == theme, report)
        check("the screens have it", report.is_themed == bool(theme), report)
        self.reads_themes()
        return report, after

    def leaves(self) -> Report:
        """From the themes to the dolphin."""
        self.device.type("Back", "Back")
        return self.device.until("the dolphin", lambda now: now.screen == "home.dolphin")

    def pulls_card(self) -> None:
        self.device.card(False)
        self.device.until("no card", lambda now: now.is_out)

    def puts_card(self) -> None:
        """Either screen has something to read then."""
        before = self.device.report()
        self.device.card(True)
        self.device.until("the card", lambda now: now.card == READY and now.job > before.job)


def names_since(before: Report, report: Report) -> list[str]:
    return [name for name, since in report.screens if since > before.now]


def try_animations(person: Person, name: str, animation: cards.Animation) -> None:
    device = person.device
    since = device.until(f"{name}", lambda now: now.plays == name).shows
    report = device.until("ten pictures", lambda now: now.shows > since + 10)
    steps = [later - one for one, later in zip(report.shown_at[-9:], report.shown_at[-8:])]
    wanted = 1000 // animation.per_second
    # The shell goes round each 10 ms, and a picture comes with the round after its time.
    check(f"a picture each {wanted} ms, and not {steps}", all(abs(step - wanted) <= 10 for step in steps), report)
    seen = set[int]()
    calm = set(animation.order[: animation.passive])
    device.until("each of its pictures", lambda now: seen.add(now.bar) or seen >= calm)
    check(f"only its own pictures, and not {seen}", seen == calm, report)
    say(f"the dolphin plays {name}: a picture each {min(steps)} to {max(steps)} ms, and all {len(calm)} of them")


def try_key(person: Person) -> None:
    """The active part, with what the dolphin says there."""
    device, busy = person.device, set(SHOWER.order[SHOWER.passive :])
    before = device.report()
    device.type("Left")
    report = device.until("its active part", lambda now: now.bar in busy)
    check("the screen stays", report.screen == "home.dolphin" and report.job == before.job, report)
    check("the bubble is there", report.dark(60, 4, 40, 12) > 0, report)
    back = device.until("its calm part", lambda now: now.bar not in busy and now.bar is not None)
    check("and goes with it", back.dark(60, 4, 40, 12) == 0, back)
    say("a key wakes it, and it says its line and is calm again")


def try_themes(person: Person) -> None:
    device = person.device
    plain = device.type("Up")
    device.type("Back")

    person.open_themes()
    report, after = person.takes("Rain")
    say(f"a theme is on the screens {after} ms after the key, with its files read and written")
    _, after = person.takes("Rain")
    say(f"the same again: {after} ms")
    device.type("Back")
    themed = device.report()
    check("the screens look like it", themed.screen == plain.screen and themed.picture != plain.picture, themed)
    device.type("OK")
    person.reads_themes()

    # Somebody has other files in the theme that is worn.
    person.pulls_card()
    for name, inside in cards.fonts(1).items():
        cards.put(person.image, f"asset_packs/Rain/{name}", inside)
    person.puts_card()
    person.reads_themes()
    person.takes("Rain")
    device.type("Back")
    other = device.report()
    check("the files of now count", other.is_themed and other.picture not in (themed.picture, plain.picture), other)
    say("the same name with other files: those are taken")

    device.type("Back")
    try_animations(person, "Shower", SHOWER)
    try_key(person)

    device.type("Right")
    report = device.report()
    check("the passport", report.screen == "home.passport" and report.is_themed, report)
    device.type("Back")

    person.pulls_card()
    device.until("nobody plays", lambda now: not now.is_playing)
    report = device.until("the dolphin says it", lambda now: now.bar is None)
    check("the letters stay", report.is_themed and report.theme == "Rain", report)
    check("so does the screen", report.screen == "home.dolphin", report)
    person.puts_card()
    device.until("the animation", lambda now: now.plays == "Shower")
    say("the card is pulled out while it plays: that ends, the letters stay, and with the card it plays again")

    person.open_themes()
    _, after = person.takes("")
    device.type("Back")
    report = device.report()
    check("ours are back", report.picture == plain.picture, report)
    say(f"the original: {after} ms")
    device.type("Back")
    try_animations(person, "Pond", POND)


def try_what_goes_wrong(person: Person) -> None:
    device = person.device
    person.open_themes()
    report, job, _ = person.use("Broken")
    check("it says that not all of it is used", report.screen == "look.theme.used" and job.ending == DONE, report)
    check("the rest of it is", report.is_themed and report.theme == "Broken", report)
    device.type("Back")
    before = person.reads_themes()
    say("a theme with a damaged icon is used without it, and that is said")

    # The shell itself says what is wrong with a card.
    for theme, code, screen in (
        ("Card held", IN_USE, "sdcard.in-use"),
        ("Flash held", FAILED, "look.theme.failed"),
    ):
        report, job, _ = person.use(theme)
        check("it does not work", job.ending == code and report.screen == screen, report)
        check("the theme of before stays", report.theme == "Broken" and report.is_themed, report)
        check("without a moment in ours", report.lost == before.lost, report)
        say(f"{theme}: after {job.ended_at - job.began_at} ms it says so, and nothing else changed")
        # Whoever has it gives it back.
        device.until("the other one is done", lambda now: now.now > job.began_at + 8500)
        device.type("Back")
        person.reads_themes(theme)
    person.leaves()


def try_light(person: Person) -> None:
    device = person.device
    # The color of the first LED, after the switch and the one for all three.
    device.type("Up", *["Down"] * 5, "OK", "Down", "Down")
    before = device.type("OK")
    check("the colors", before.screen == "look.light.color", before)
    report = device.type("Down", "Down")
    check("the LED shows the row", report.lights[0] not in (GREEN, before.lights[0]), report)
    check("and only that one", report.lights[1:] == before.lights[1:], report)
    job = report.last_job("look.light")
    check("a job shows it", job and job.ending == GOES_ON, report)
    device.type("Back")
    report = device.until("the light of before", lambda now: set(now.lights) == {GREEN})
    job = report.last_job("look.light")
    check("it was stopped", job and job.ending == STOPPED and job.ended_at - report.key_at < AT_ONCE, report)
    say(f"the light shows the color of each row, and Back brings the one of before")
    device.type("Back", "Back", "Back")


def try_keys_beside_code(person: Person) -> None:
    """A theme of the first versions of Momentum, with a name that there is already, stays where it is. So each time that
    the card comes, the code that moves them is read and runs."""
    device = person.device
    person.pulls_card()
    cards.call("mmd", "-i", str(person.image), "::dolphin_custom", "::dolphin_custom/Rain")
    device.type("Up")
    calm, beside = list[int](), list[int]()
    for turn in range(24):
        device.card(True)
        device.type_at_once(("f12", 40 + 5 * turn), *[("down", 40), ("up", 40)] * 4)
        report = device.until("the card", lambda now: now.card == READY and now.is_calm)
        most = max(free for free, _ in report.answers)
        for free, after in report.answers[-8:]:
            check("each key has a picture", after != NO_ANSWER, report)
            (beside if free < most - CODE else calm).append(after)
        device.card(False)
        device.until("no card", lambda now: now.is_out and now.is_calm)
    check("some keys came while code was there", beside, report)
    say(f"{len(beside)} keys while code came from the card and ran: a picture after {min(beside)} to {max(beside)} us")
    say(f"    and {len(calm)} others: after {min(calm)} to {max(calm)} us")
    check("as fast as without it", max(beside) <= max(calm) + 1000, report)
    device.card(True)
    device.type("Back")


def rests(person: Person, wanted: bytes) -> Report:
    """The theme of before is on the screens, and the screen of themes looks as it did."""
    return person.device.until(
        "the theme of before",
        lambda now: now.theme == "Rain" and now.is_themed and now.is_quiet and now.picture == wanted,
    )


def with_new_card(person: Person) -> bytes:
    """Only Rain, which is worn, was prepared on it. It gives the picture with the row of Snow."""
    device = person.device
    person.pulls_card()
    cards.make(person.image, person.code)
    person.puts_card()
    person.reads_themes(ROWS[person.row])
    person.takes("Rain")
    return person.go_to("Snow").picture


def try_stops(person: Person, count: int) -> None:
    device = person.device
    person.open_themes()
    whole, late, took = 0, 0, []
    for number in range(count):
        wanted = with_new_card(person)
        before = device.report()
        # A key that the device does not have only takes time.
        device.type_at_once(("f12", 2000), (KEYS["OK"], 40), ("f12", 1 + 4 * number), (KEYS["Back"], 60))
        report = device.until("both keys", lambda now: now.keys == before.keys + 2 and now.is_quiet)
        job = report.last_job("look.use")
        assert job
        if report.theme == "Snow":
            check("a whole theme", report.is_themed, report)
            whole += 1
            if report.screen == "look":
                # It was over already, so Back left the screen of the themes.
                device.type("OK")
            person.reads_themes()
            continue
        check("it was stopped", job.ending == STOPPED, report)
        took.append(job.ended_at - report.key_at)
        late += report.lost > before.lost
        rests(person, wanted)
    check("at once", max(took, default=0) < AT_ONCE, device.report())
    check(f"some were stopped, and not all {count} were whole", took, device.report())
    say(f"Back in the middle, {len(took)} times: over {max(took)} ms after the key at most, and the theme of before is there")
    say(f"    {late} times its pages were being written, and {whole} times the theme was whole before Back came")
    person.leaves()


def try_pulls(person: Person, count: int) -> None:
    device = person.device
    person.open_themes()
    whole, late = 0, 0
    for _ in range(count):
        wanted = with_new_card(person)
        before = device.report()
        device.type_at_once(("f12", 500), (KEYS["OK"], 40))
        device.until("the job", lambda now: now.job > before.job)
        time.sleep(random.uniform(0, 0.25))
        person.pulls_card()
        report = device.until("its end", lambda now: now.is_out and now.is_quiet)
        if report.theme == "Snow":
            check("a whole theme", report.is_themed, report)
            whole += 1
            person.puts_card()
            person.reads_themes()
            continue
        late += report.lost > before.lost
        check("the name of before", report.theme == "Rain", report)
        check("it says what is wrong", report.screen == "sdcard.gone", report)
        person.puts_card()
        device.until("the theme of before", lambda now: now.is_themed)
        if device.report().screen != "look.themes":
            device.type("Back")
        person.reads_themes("Snow")
        rests(person, wanted)
    check(f"some came in the middle, and not all {count} were whole", whole < count, device.report())
    say(f"the card pulled out in the middle, {count - whole} times: the theme of before is there with the next card")
    say(f"    {late} times its pages were being written, and {whole} times the theme was whole before that")
    person.leaves()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("--stops", type=int, default=24, help="how often Back comes in the middle (24)")
    parser.add_argument("--pulls", type=int, default=12, help="how often the card goes in the middle (12)")
    parser.add_argument("--seed", type=int, default=1, help="chooses the moments of the pulls (1)")
    given = parser.parse_args()
    random.seed(given.seed)
    with tempfile.TemporaryDirectory(prefix="look-") as scratch:
        try:
            image = Path(scratch) / "card.img"
            code = Path(f"{given.firmware}.pieces")
            cards.make(image, code)
            with Device(given.firmware, given.emulator, image) as device:
                person = Person(device, image, code)
                try_animations(person, "Pond", POND)
                try_themes(person)
                try_what_goes_wrong(person)
                try_light(person)
                try_keys_beside_code(person)
                try_stops(person, given.stops)
                try_pulls(person, given.pulls)
                report = device.report()
                look, dolphin, all_of_it = report.futures
                print(f"    a job of a look takes {look} bytes, the animations {dolphin}, and with the runner {all_of_it}")
                print(f"    {device.stack_used()} bytes of the stack were used, and nobody waited longer than")
                print(f"    {report.stood_still} ms")
        except Wrong as wrong:
            print(f"BAD {wrong}", file=sys.stderr)
            return 1
        except NoEmulator as failure:
            print(failure, file=sys.stderr)
            return 4
    return 0


if __name__ == "__main__":
    sys.exit(main())
