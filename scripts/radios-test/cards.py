#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/nfc_test.rs in the emulator, and makes it hard to read a card of each family: it leaves in the
middle, it answers with bad bits, there are two of them, or the chip breaks.

    cargo firmware --example nfc_test
    cards.py target/thumbv7em-none-eabihf/release/examples/nfc_test EMULATOR

EMULATOR is a folder where scripts/emulator/setup.sh built one. Whatever happens, the file is that of the card or there is
none, the chip rests, and the next reading is right. It ends with 0 when all was right, 1 when it was not, and 4 when the
emulator did not run. scripts/nfc-test/run.py says whether the file of a card is right.
"""

import argparse
import sys
import time
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(SCRIPTS / "nfc-test"), str(SCRIPTS / "emulator")]
from frames import choosing, frame  # noqa: E402
from run import CARDS, FAULTS, Cards, Report, Stuck, made  # noqa: E402
from trial import NoEmulator  # noqa: E402

SILENT_FOR = 60
"""For how many questions a card is gone, which is more than a reading asks of nobody."""
TURNS = 5
"""How often a reader can choose a card again and start from the beginning."""
POINTS = 7
"""At how many places of a reading something happens, at most."""
SECONDS = 3
"""How long a reading of a broken chip may take, in those of the chip."""
OF_THE_CHIP = {"absent": "another chip", "no-crystal": "the oscillator", "mute": "the chip is stuck", "endless": ""}
"""What the driver says of each fault. In the last one it hears nothing, as when no card is there."""
HAS_MORE = ("SLIX2",)
"""It is asked for its locks and its signature after its memory, and a tag that does not have them can be silent."""
TWO = {
    "NTAG215": "04112233447788",
    "ISO 14443-4 of type B": "1A2B3C5E",
    "FeliCa Lite-S": "012E4CD21A8B3C60",
    "SLIX2": "E004010812345699",
}


class Hard(Cards):
    def go(self, key: str) -> Report:
        """What a reading came to, which left the chip at rest."""
        before = self.begin(key)
        after = self.until(lambda report: report.words["done"] > before.words["done"], "the end of a reading")
        if self.look_at("nfc", "radio") != "idle":
            self.tell("the chip rests", False)
        return after

    def begin(self, key: str) -> Report:
        before = self.until(lambda report: report.words["pictures"] > 2, "the first picture")
        self.give("nfc", "states", "none")
        self.ask(f"sendkey {key} 30")
        return before

    def read(self, cards: list[str]) -> str:
        self.give("nfc", "cards", "\n".join(cards) or "none")
        after = self.go("ret")
        if fault := after.words["fault"]:
            raise Stuck(f"the driver gave up: {FAULTS[fault]}")
        return after.file

    def record(self, name: str, uid: str) -> tuple[list[str], str]:
        """All that is said while the emulator's own card is read, as a list for `cards`, and its file."""
        self.hold(made(CARDS[name][0], bytes.fromhex(uid))[0])
        self.give("nfc", "talk", "none")
        file = self.read([])
        said = [line.split(" ", 2)[2].partition(" @")[0] for line in self.look_at("nfc", "talk").splitlines()]
        self.give("nfc", "card", "none")
        return said, file

    def try_card(self, name: str, uid: str) -> None:
        said, whole = self.record(name, uid)
        self.tell("a card that answers as late as the standard has it is read", self.read(said) == whole != "")
        answers = [at for at, line in enumerate(said) if not line.endswith("> -")]
        places = sorted({answers[at * (len(answers) - 1) // (POINTS - 1)] for at in range(POINTS)})

        silence = [f"{question} > -" for question in dict.fromkeys(line.split(" > ")[0] for line in said)]
        left = [self.read(said[:at] + silence * SILENT_FOR) for at in places]
        if name in HAS_MORE:
            # Its memory is in the file, and nothing in there says that the rest did not come.
            left = [file for file in left if memory(file) != memory(whole)]
        self.tell(f"it leaves before one of {len(places)} answers, and there is no file of half a card", not any(left))

        read = [self.read(damaged_once(said, at)) for at in places]
        others = [at for at, file in zip(places, read) if file != whole]
        self.tell(f"one of {len(places)} answers is damaged, and it is read", not others, str(others or ""))
        always = [f"{line} bad" if at in answers else line for at, line in enumerate(said)]
        self.tell("all answers are damaged, and there is no file", not self.read(always))

        if name in TWO:
            other, file = self.record(name, TWO[name])
            got = self.read(together(said, other))
            wanted = (file,) if name == "NTAG215" else ("", whole, file)
            self.tell("two of them at once are not mixed", got in wanted, "none is read" if not got else "one is read")

    def try_broken(self, said: list[str], whole: str) -> None:
        cards = "\n".join(said)
        for fault, wanted in OF_THE_CHIP.items():
            print(f"the chip is broken: {fault}", flush=True)
            for when, key in ("from the start", "ret"), ("while it reads", "right"):
                self.give("nfc", "cards", cards)
                if key == "ret":
                    self.give("nfc", "fault", fault)
                    after = self.go(key)
                else:
                    self.give("nfc", "talk", "none")
                    before = self.begin(key)
                    while not self.look_at("nfc", "talk"):
                        time.sleep(0.01)
                    self.give("nfc", "fault", fault)
                    after = self.until(lambda report: report.words["done"] > before.words["done"], "the end")
                said_so = FAULTS[after.words["fault"]]
                self.tell(f"{when} it is told, and there is no file", said_so == wanted and not after.file, said_so)
                times = [int(line.split()[0]) for line in self.look_at("nfc", "states").splitlines()]
                if key == "ret" and times:
                    lasted = (times[-1] - times[0]) / 1e9
                    self.tell("soon", lasted < SECONDS, f"{lasted:.3f} s")
                self.give("nfc", "fault", "none")
                if fault == "no-crystal":
                    # It stopped in the middle, where the driver could only find out by what it said next.
                    self.give("nfc", "misuse", "none")
                self.tell("and then a card is read", self.read(said) == whole)

    def try_all(self) -> None:
        for name, (_, uid) in CARDS.items():
            print(name, flush=True)
            self.try_card(name, uid)
            self.forbids_nothing()
        self.try_broken(*self.record("NTAG215", CARDS["NTAG215"][1]))
        self.forbids_nothing()

    def forbids_nothing(self) -> None:
        forbidden = self.look_at("nfc", "misuse")
        self.tell("the data sheet forbids none of it", not forbidden, forbidden)
        self.give("nfc", "misuse", "none")


def memory(file: str) -> list[str]:
    return [line for line in file.splitlines() if line.startswith("Data Content")]


def damaged_once(said: list[str], at: int) -> list[str]:
    """This answer is damaged the first time. A reader asks the same again, has a block of ISO14443-4 repeated, or chooses
    the card again and starts from the beginning."""
    question, _, answer = said[at].partition(" > ")
    technology, _, block = question.split()[:3]
    repeats = []
    if technology in "ab":
        number = int(block[:2], 16) & 1
        repeats = [f"{technology} {frame(technology, bytes([0xB2 | number]))} > {answer}"]
    return [*said[:at], f"{said[at]} bad", *repeats, *said[at:], *said * TURNS]


def together(one: list[str], other: list[str]) -> list[str]:
    """Both cards at once. Of type A, the reader goes on with the one that has a one where their numbers differ, which is
    `other`."""
    if one[0].startswith("a") and not one[0].endswith("> -"):
        first, second = (number_a(said) for said in (one, other))
        atqa = bytes.fromhex(one[0].split()[-1])
        return [
            *choosing(first[0], atqa=atqa, sak=0x04),
            *choosing(first[1], second[1], atqa=atqa, sak=0x00, level=0x95),
            *(line for line in other if not line.startswith(("a 7 ", "a 16 9320 ", "a 16 9520 ", "a 72 9370", "a 72 9570"))),
        ]
    answers = {question: answer for question, _, answer in (line.partition(" > ") for line in other)}
    both = []
    for line in one:
        question, _, answer = line.partition(" > ")
        its = answers.get(question, "-")
        both.append(line if its in ("-", answer) else f"{question} > {answer} + {its}")
    heard = {line.partition(" > ")[0] for line in one}
    return both + [line for line in other if line.partition(" > ")[0] not in heard]


def number_a(said: list[str]) -> tuple[bytes, bytes]:
    """The two halves of a number of seven bytes, as the reader hears them."""
    return tuple(
        next(bytes.fromhex(line.split()[-1])[:4] for line in said if line.startswith(f"a 16 {level}20 > 40"))
        for level in ("93", "95")
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    try:
        with Hard(given.firmware.resolve(), given.emulator.resolve()) as trial:
            trial.try_all()
            return 0 if trial.is_right else 1
    except Stuck as stuck:
        print(stuck, file=sys.stderr)
        return 1
    except NoEmulator as trouble:
        print(trouble, file=sys.stderr)
        return 4


if __name__ == "__main__":
    sys.exit(main())
