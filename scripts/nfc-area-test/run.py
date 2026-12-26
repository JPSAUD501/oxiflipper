#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Uses the cards of the device in the emulator as a person does, with firmware/examples/nfc_area_test.rs: its keys are
pressed, cards and readers are held to it, and a program asks it for what programs can ask.

    OXIFLIPPER_NO_STORE=1 CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo firmware --example nfc_area_test
    run.py target/thumbv7em-none-eabihf/release/examples/nfc_area_test EMULATOR [PART...]

EMULATOR is a folder that scripts/emulator/setup.sh made. What a card has comes from the emulator, and so does the reader
that says whether the device is that card. What the device has comes from its screens, from its SD card and from what was
said on the air. All jobs of the area at once are more than the flash has for a firmware, so this one is made as small as
it gets, and has the pages where a device keeps things. It needs mtools and dosfstools. It ends with 0 when all was right,
1 when it was not, and 4 when the emulator did not run.
"""

import argparse
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

SCRIPTS = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(SCRIPTS / "nfc-test"), str(SCRIPTS / "radios-test"), str(SCRIPTS / "emulator")]
from cards import OTHERS, together  # noqa: E402
from run import CARDS, Cards, Stuck, made  # noqa: E402
from run import given as as_read_by  # noqa: E402
from trial import PATIENCE, NoEmulator  # noqa: E402

MARK = b"oxi nfc area 01\0"
WORDS = ("millis", "pictures", "began", "over", "restless", "left_on", "asked", "rested", "ending", "future",
         "stack_left", "answered", "wish", "letter_length")
WISH, LETTER = 4 * WORDS.index("wish"), 4 * len(WORDS)
LONGEST, TEXT = 640, 1024
A_LETTER, A_DROP = 1, 2
DONE, STOPPED, FAILED, DROPPED = 1, 2, 3, 4
LEFT_ON = "a channel of DMA", "the clock of the bus", "timer 2", "the line of the chip"

KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "ok": "ret", "back": "backspace"}
AT_ONCE = 60
"""Milliseconds in which a job that nobody wants any more is over and at rest. A picture takes some of them."""
SETTLE = 350
"""Milliseconds in which keys do nothing, after a screen came by itself, and a few more."""

REQUESTS = {"tag_read": 13, "tag_facts": 280, "tag_save": 281, "tag_edit": 282, "tag_contents": 283, "tag_use": 284,
            "tag_copy": 285, "nfc_undo": 420, "nfc_kinds": 421, "nfc_edit": 422, "nfc_log": 423, "nfc_open": 424,
            "nfc_listen": 425, "nfc_scan": 426, "nfc_send": 427, "page_read": 428, "page_write": 429}
"""The number of each in `Request`, in crates/protocol/proto/oxi.proto."""

SAVED = {
    "Door": ("ntag215", "04AABBCCDDEE01"),
    "Key": ("ulc", "04AABBCCDDEE02"),
    "Link": ("t4t", "04AABBCCDDEE03"),
    "Lite": ("felica", "012E4CD21A8B3C77"),
    "Label": ("slix", "E004010812345699"),
}
"""The cards that are on the SD card already, by their names, with their kinds and numbers."""
READERS = {"ntag215": "ntag", "ulc": "ulc", "t4t": "t4t", "felica": "felica", "slix": "vicinity"}
KEY_OF_ULC = bytes.fromhex("49454D4B41455242214E4143554F5946")
"""The one that a new Ultralight C has from its maker."""
BLANK = "04112233445599"
"""The number of a tag that a copy goes to."""

SILENT = 20_000
"""How many times a card that left does not answer. It is more than anybody asks here before it is told so."""
BROKEN = {
    "absent": "ST25R3916: IC identity (3F)",
    "no-crystal": "ST25R3916: oscillator (31)",
    "mute": "ST25R3916: interrupts (1A-1D)",
}
"""What the details say of each way in which the chip breaks."""


class Row(NamedTuple):
    is_selected: bool
    text: str
    value: str


class Report:
    def __init__(self, memory: bytes):
        self.words = dict(zip(WORDS, struct.unpack_from(f"<{len(WORDS)}I", memory), strict=True))
        screen, self.is_whole = page(memory, LETTER + LONGEST)
        self.found, is_whole = page(memory, LETTER + LONGEST + TEXT + 12)
        self.is_whole &= is_whole
        self.name, self.title, *lines = [*screen.splitlines(), "", ""]
        self.lines = [line for line in lines if line]
        self.rows = [Row(line[0] == ">", *line[1:].split("|", 1)) for line in self.lines if line[0] in "> "]

    def __getattr__(self, name: str) -> int:
        return self.words[name]

    @property
    def selected(self) -> int:
        return next((at for at, row in enumerate(self.rows) if row.is_selected), 0)

    def says(self, words: str) -> bool:
        return any(words in line for line in (self.title, *self.lines))

    def __str__(self) -> str:
        return " / ".join((self.name, self.title, *self.lines))


def page(memory: bytes, at: int) -> tuple[str, bool]:
    is_written, length = struct.unpack_from("<II", memory, at)
    (is_begun,) = struct.unpack_from("<I", memory, at + 8 + TEXT)
    return memory[at + 8 : at + 8 + length].decode(errors="replace"), is_written == is_begun


class Said(NamedTuple):
    """One question on the air and its answer."""

    who: str
    technology: str
    question: bytes
    answer: str
    line: str

    @classmethod
    def of(cls, line: str) -> "Said":
        _, who, rest = line.split(" ", 2)
        question, _, answer = rest.partition(" > ")
        technology, _, data = question.split()[:3]
        return cls(who, technology, bytes.fromhex(data), answer.partition(" @")[0], rest.partition(" @")[0])

    @property
    def is_write(self) -> bool:
        return self.technology == "a" and self.question[0] == 0xA2 and len(self.question) == 8


class Device(Cards):
    """The device, whoever has it in the hand, and a program on a computer."""

    def __init__(self, firmware: Path, emulator: Path, card: Path):
        super().__init__(firmware, emulator, card=card)
        self.sd = card

    # ------------------------------------------------------------- what is there

    def until(self, is_so: Callable[[Report], bool], what: str) -> Report:
        """Only of what the device has written down whole."""
        end, now = time.monotonic() + PATIENCE, None
        while time.monotonic() < end:
            if (memory := self.after(MARK)) and (now := Report(memory)).is_whole and is_so(now):
                return now
            if fault := self.fault():
                raise Stuck(f"the program stopped: {fault}")
            time.sleep(0.01)
        raise Stuck(f"{what} did not come, and this is there: {now}")

    def report(self) -> Report:
        return self.until(lambda _: True, "the report")

    # --------------------------------------------------------------------- keys

    def press(self, *keys: str) -> Report:
        """The monitor lets go of it by the time of the device, which goes on while this reads what it says."""
        for key in keys:
            self.ask(f"sendkey {KEYS[key]} 60")
            self.rest(160)
        return self.report()

    def rest(self, millis: int) -> Report:
        start = self.report().millis
        return self.until(lambda report: report.millis >= start + millis, "time")

    def comes(self, name: str, words: str = "") -> Report:
        self.until(lambda report: report.name == name and report.says(words), f"the screen {name} {words}")
        return self.rest(SETTLE)

    def ends(self) -> Report:
        """Every job that began."""
        return self.until(lambda report: report.began == report.over, "the end of the job")

    def choose(self, words: str) -> Report:
        """Gets to the row with these words, and presses OK on it."""
        now = self.until(lambda report: any(row.text == words for row in report.rows), f"the row {words}")
        wanted = next(at for at, row in enumerate(now.rows) if row.text == words)
        for _ in now.rows:
            if (selected := self.report().selected) != wanted:
                self.press("down" if wanted > selected else "up")
        if not self.report().rows[wanted].is_selected:
            raise Stuck(f"{words} is not selected: {self.report()}")
        return self.press("ok")

    def go_home(self) -> None:
        for _ in range(14):
            now = self.report()
            if now.name.startswith("home"):
                self.ends()
                return
            if now.name == "nfc.losing":
                self.press("down", "ok")
            else:
                self.press("back")
        raise Stuck(f"Back does not lead home: {self.report()}")

    def go_to_favorites(self) -> None:
        self.go_home()
        while self.report().name != "home.favorites":
            self.press("right")

    def go_to(self, *rows: str) -> Report:
        """From the first screen, by these rows of the area."""
        self.go_to_favorites()
        self.choose("NFC")
        self.comes("nfc.home")
        self.ends()
        for row in rows:
            self.choose(row)
        return self.report()

    def open(self, name: str) -> Report:
        """A card that is saved."""
        self.go_to_favorites()
        self.choose(name)
        self.until(lambda now: now.name in ("nfc.ready", "nfc.details", "nfc.broken"), f"the card {name}")
        self.ends()
        return self.rest(SETTLE)

    def open_more(self, name: str, row: str) -> Report:
        """What a saved card can do beside its use."""
        self.open(name)
        self.press("down")
        self.comes("nfc.details")
        self.press("ok")
        self.comes("nfc.edit")
        return self.choose(row)

    # ------------------------------------------------------------------ programs

    def asks(self, name: str, **fields: int | bytes | str) -> str:
        """A program asks for this, by the numbers of its fields. It gives what it is told at the end."""
        before = self.begins(name, **fields)
        now = self.until(lambda now: now.over > before.over or now.began == before.began, f"the end of {name}")
        self.ends()
        return now.found

    def begins(self, name: str, **fields: int | bytes | str) -> Report:
        before = self.report()
        message = b"".join(field(int(number[1:]), value) for number, value in fields.items())
        self.wish(A_LETTER, field(REQUESTS[name], message))
        self.until(lambda now: now.answered > before.answered, "whoever takes the question")
        self.rest(100)
        return before

    def wish(self, wish: int, letter: bytes = b"") -> None:
        at, _ = self.find(MARK) or (0, b"")
        assert at and len(letter) <= LONGEST
        self.write([(at + LETTER, letter), (at + WISH, struct.pack("<II", wish, len(letter)))])

    # ------------------------------------------------------------------- the air

    def take_away(self) -> None:
        self.give("nfc", "card", "none")
        self.give("nfc", "cards", "none")

    def talk(self) -> list[Said]:
        """Since this was asked last."""
        said = self.look_at("nfc", "talk").splitlines()
        self.give("nfc", "talk", "none")
        return [Said.of(line) for line in said]

    def is_quiet(self, what: str) -> None:
        said, radio = self.talk(), self.look_at("nfc", "radio")
        self.tell(f"nothing is on the air {what}", not said and radio == "idle",
                  "; ".join([radio, *(one.line for one in said[:3])]) if said else "")

    def is_over_at_once(self, what: str, how: int) -> Report:
        now = self.ends()
        after = now.rested - now.asked
        self.tell(f"{what} ends it at once", now.ending == how and 0 <= after <= AT_ONCE,
                  f"ended as {now.ending} after {after} ms")
        self.rests()
        return now

    def rests(self) -> None:
        now, radio = self.report(), self.look_at("nfc", "radio")
        names = [name for at, name in enumerate(LEFT_ON) if now.left_on >> at & 1]
        if radio != "idle" or names:
            self.tell("the hardware rests", False, ", ".join([radio, *names]))

    def record(self, card: str, read: Callable[[], object]) -> list[str]:
        """All that is said while this card lies there, as a list for `cards`."""
        self.hold(card)
        self.talk()
        read()
        said = [one.line for one in self.talk()]
        self.take_away()
        return said

    def come_and_go(self, times: int) -> None:
        """A reader that leaves in the middle, after a question that another kind of card has."""
        import fe_nfc_reader

        link = fe_nfc_reader.ReaderLink(self.device / "nfc.sock")
        for at in range(times):
            link.on()
            # A card has at least 5 ms of field before the first question, by ISO14443-3.
            self.rest(5)
            link.ask("activate")
            link.ask(("send 32 3000028A", "send 32 E0803173", "send 40 260100F60A", "send 32 E0803173")[at % 4])
            link.off()
            # The next reader only comes to a field that was off. ISO14443-3 has at least 5 ms for that.
            self.rest(10)
        link.close()

    # --------------------------------------------------------------------- files

    def file(self, name: str) -> str:
        """What is on the SD card by now."""
        # The buffers of the emulator are its own until it writes them.
        self.ask("commit all")
        call = ["mcopy", "-n", "-i", str(self.sd), f"::nfc/{name}", "-"]
        found = subprocess.run(call, capture_output=True)
        return found.stdout.decode() if found.returncode == 0 else ""

    def save(self) -> str:
        """The card that was read, with the first name that is offered."""
        self.choose("Save")
        self.comes("nfc.name")
        self.ends()
        name = self.report().rows[0].text
        self.choose(name)
        self.until(lambda now: now.name != "nfc.name", "the end of the saving")
        self.ends()
        return name

    def read_card(self) -> Report:
        """What lies on the back."""
        self.go_to("Read a card")
        now = self.comes("nfc.found")
        self.ends()
        return now

    def file_of_card(self) -> str:
        """What lies on the back, by its file."""
        self.read_card()
        return self.file(f"{self.save()}.nfc")

    # --------------------------------------------------------------------- parts

    def reads(self) -> None:
        """One card of each kind, from the first screen to its file."""
        for name, (kind, uid) in CARDS.items():
            print(f" {name}", flush=True)
            card, wanted = made(kind, bytes.fromhex(uid))
            self.go_to()
            self.is_quiet("before OK")
            self.choose("Read a card")
            self.comes("nfc.read")
            self.hold(card)
            now = self.comes("nfc.found")
            self.take_away()
            self.talk()
            self.compare(f"it is {now.title}, and its file is the card", self.file(f"{self.save()}.nfc"), wanted)
            self.is_quiet("afterwards")

    def uses(self) -> None:
        """The device is each of the cards that are saved, for a reader that comes, goes, and comes back."""
        for name, (kind, uid) in SAVED.items():
            print(f" {name}, {kind}", flush=True)
            reader = READERS[kind]
            wanted = as_read_by(reader, described(file_of(kind, uid, for_reader=True)), KEY_OF_ULC)
            now = self.open(name)
            self.is_quiet(f"before OK, on {now.name}")
            self.press("ok")
            self.comes("nfc.use")
            self.compare("a reader reads the same", self.read(reader, KEY_OF_ULC), wanted)
            self.comes("nfc.use", "A reader asked for it")
            self.come_and_go(20)
            self.compare("and again after it came and went 20 times", self.read(reader, KEY_OF_ULC), wanted)
            self.press("back")
            self.is_over_at_once("Back", STOPPED)
            self.talk()
            self.is_quiet("afterwards")
            self.tell("the file is as it was", self.file(f"{name}.nfc") == file_of(kind, uid))

    PARTS: dict[str, Callable[["Device"], None]] = {
        "reads": reads,
        "uses": uses,
    }

    def try_all(self, parts: list[str]) -> None:
        self.until(lambda report: report.name.startswith("home"), "the first screen")
        self.rest(1500)
        self.talk()
        for name, part in self.PARTS.items():
            if not parts or name in parts:
                print(name, flush=True)
                part(self)
                self.take_away()
                self.go_home()
                now, forbidden = self.report(), self.look_at("nfc", "misuse")
                self.tell("the data sheet forbids none of it", not forbidden, forbidden)
                self.give("nfc", "misuse", "none")
                self.tell("all is at rest after it", not now.restless, now.restless or "")
        now = self.report()
        print(f"      the largest future has {now.future} bytes, and {now.stack_left} bytes of the stack were never used")


def field(number: int, value: int | bytes | str) -> bytes:
    """As protobuf writes it."""
    if isinstance(value, int):
        return varint(number << 3) + varint(value)
    data = value.encode() if isinstance(value, str) else value
    return varint(number << 3 | 2) + varint(len(data)) + data


def varint(number: int) -> bytes:
    return bytes([number]) if number < 0x80 else bytes([number & 0x7F | 0x80]) + varint(number >> 7)


def described(file: str) -> str:
    import fe_nfc

    return fe_nfc.describe(fe_nfc.parse_nfc_text(file))


def file_of(kind: str, uid: str, for_reader: bool = False) -> str:
    """As the other firmware writes it, or with what a reader without a key gets of it."""
    import fe_nfc

    number = bytes.fromhex(uid)
    if kind in fe_nfc.BLANK:
        return fe_nfc.nfc_file(fe_nfc.blank(kind, number, "https://example.com"))
    if kind == "felica" and for_reader:
        return fe_nfc.SAMPLES[kind][0](number, keyed=False)
    return fe_nfc.SAMPLES[kind][0](number)


def make_card(path: Path) -> None:
    """With the cards that are saved already, which are favorites, so that a person gets to them."""
    cards, home = path.parent / "nfc", path.parent / "oxiflipper"
    cards.mkdir()
    home.mkdir()
    favorites = ["place nfc"]
    for name, card in SAVED.items():
        (cards / f"{name}.nfc").write_text(file_of(*card))
        favorites.append(f"thing /ext/nfc/{name}.nfc")
    lines = ["Filetype: Oxiflipper Home", "Version: 1", *(f"Favorite: {favorite}" for favorite in favorites)]
    (home / "home.txt").write_text("\n".join(lines) + "\n")
    for call in (
        ["truncate", "-s", "64M", path],
        ["mkfs.vfat", "-F", "32", "-s", "1", path],
        ["mcopy", "-s", "-i", path, cards, home, "::"],
    ):
        subprocess.run([str(part) for part in call], check=True, capture_output=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("parts", nargs="*", metavar="PART", choices=[[], *Device.PARTS], help=", ".join(Device.PARTS))
    given = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="nfc-area-test-") as folder:
        sys.path.insert(0, str(given.emulator.resolve() / "scripts"))
        card = Path(folder) / "sd.img"
        make_card(card)
        try:
            with Device(given.firmware.resolve(), given.emulator.resolve(), card) as trial:
                trial.try_all(given.parts)
                return 0 if trial.is_right else 1
        except Stuck as stuck:
            print(stuck, file=sys.stderr)
            return 1
        except NoEmulator as trouble:
            print(trouble, file=sys.stderr)
            return 4


if __name__ == "__main__":
    sys.exit(main())
