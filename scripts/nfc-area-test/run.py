#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Uses the cards of the device in the emulator as a person does, with firmware/examples/nfc_area_test.rs: its keys are
pressed, cards and readers are held to it, and a program asks it for what programs can ask.

    OXIFLIPPER_NO_STORE=1 CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo firmware --example nfc_area_test
    run.py target/thumbv7em-none-eabihf/release/examples/nfc_area_test EMULATOR [PART...]

EMULATOR is a folder that scripts/emulator/setup.sh made. What a card has comes from the emulator, and so does the reader
that says whether the device is that card. What the device has comes from its screens, from its SD card and from what was
said on the air. All jobs of the area at once are more than the flash has for a firmware, so this one is made as small as
it gets, and has the pages where a device keeps things. That is not enough any more, and it does not link until it loads
the parts of the area from its card. It needs mtools and dosfstools. It ends with 0 when all was right,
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
         "stack_left", "answered", "is_job", "wish", "letter_length")
WISH, LETTER = 4 * WORDS.index("wish"), 4 * len(WORDS)
LONGEST, TEXT = 640, 1024
A_LETTER, A_DROP = 1, 2
DONE, STOPPED, FAILED, DROPPED = 1, 2, 3, 4
LEFT_ON = "a channel of DMA", "the clock of the bus", "timer 2", "the line of the chip"

KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "ok": "ret", "back": "backspace"}
AT_ONCE = 90
"""Milliseconds in which a job that nobody wants any more is over and at rest, after the key went down. It stays down for 60
of them, and where nothing is at work Back leaves only when it comes up."""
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

NEW = bytes.fromhex("0A0B0C0D")
"""What is written to a page."""
WRITE, PWD_AUTH, ACK = 0xA2, 0x1B, 0x0A
"""Commands of NXP's tags, and their yes."""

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
        if not self.report().is_job:
            return self.report().found
        now = self.until(lambda now: now.began > before.began and now.over == now.began, f"the end of {name}")
        self.is_over_as = now.ending
        return self.rest(20).found

    def begins(self, name: str, **fields: int | bytes | str) -> Report:
        before = self.report()
        message = b"".join(field(int(number[1:]), value) for number, value in fields.items())
        self.wish(A_LETTER, field(REQUESTS[name], message))
        self.until(lambda now: now.answered > before.answered, "whoever takes the question")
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
        """All that is said while this card lies there, as a list for `cards`. It is the emulator's own card, and that one
        takes what is written to it."""
        self.hold(card)
        self.talk()
        read()
        said = [one.line for one in self.talk()]
        self.take_away()
        return said

    def same_pages(self, what: str, file: str, wanted: str) -> None:
        got, right = pages(file), pages(wanted)
        off = [at for at in {**got, **right} if got.get(at) != right.get(at)]
        off = [f"page {at} is {got.get(at)}, and not {right.get(at)}" for at in off]
        self.tell(what, not off, "; ".join(off[:4]) or f"{len(got)} pages")

    def write_page(self, page: int, data: bytes) -> bool:
        """A reader comes, writes to the device as to a tag, and leaves. It says whether the device took it."""
        import fe_nfc_reader

        link = fe_nfc_reader.ReaderLink(self.device / "nfc.sock")
        try:
            link.on()
            link.activate()
            return link.send(checked(bytes([WRITE, page]) + data))[:2] == (4, bytes([ACK]))
        except fe_nfc_reader.Silence:
            return False
        finally:
            link.off()
            link.close()

    def come_and_go(self, times: int) -> None:
        """A reader that leaves in the middle, after a question that another kind of card has."""
        import fe_nfc_reader

        link = fe_nfc_reader.ReaderLink(self.device / "nfc.sock")
        for at in range(times):
            link.on()
            link.ask("activate")
            link.ask(("send 32 3000028A", "send 32 E0803173", "send 40 260100F60A", "send 32 E0803173")[at % 4])
            link.off()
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

    def wrote(self) -> None:
        """What a reader writes to the device is kept beside the file, is there for the next reader, and can be undone."""
        saved = file_of(*SAVED["Door"])
        new = with_pages(saved, {6: NEW})
        self.open("Door")
        self.press("ok")
        self.comes("nfc.use")
        self.tell("a reader writes a page", self.write_page(6, NEW))
        self.comes("nfc.use", "The reader wrote")
        log = self.asks("nfc_log")
        self.tell("the log has what was said", f"A206{NEW.hex()}".upper() in log.replace(" ", ""), log)
        self.press("back")
        self.is_over_at_once("Back", STOPPED)
        self.same_pages("the card is as the reader left it", self.file("Door.shd"), new)
        self.tell("and its file is as it was", self.file("Door.nfc") == saved)
        self.press("ok")
        self.comes("nfc.use")
        wanted = as_read_by("ntag", described(new))
        self.compare("the next reader reads what the one before wrote", self.read("ntag"), wanted)
        self.open_more("Door", "Inside")
        self.comes("nfc.inside")
        self.choose("Undo")
        self.comes("nfc.undo")
        self.choose("Undo")
        self.comes("nfc.undo.over", "Undone")
        self.ends()
        self.same_pages("undone, it is the card of its file", self.file("Door.shd") or saved, saved)

    def copies(self) -> None:
        """A saved card on a blank tag: only on the one that is there at OK, only of its kind, and also when it is cut."""
        blank = empty(BLANK)
        saved = pages(file_of(*SAVED["Door"]))
        self.open_more("Door", "Copy")
        self.comes("nfc.copy.ready", "Put an NTAG215")
        self.hold(described(file_of("ulc", BLANK)))
        self.comes("nfc.copy.ready", "Another kind")
        self.press("ok")
        self.comes("nfc.copy.ready", "Another kind")
        self.hold(described(blank))
        self.comes("nfc.copy.ready", "It is")
        self.tell("nothing is written before OK", not any(one.is_write for one in self.talk()))
        self.press("ok")
        now = self.comes("nfc.copy.over")
        self.ends()
        said = self.talk()
        self.tell("it is copied", now.says("Copied"), str(now))
        written = [one.question[1] for one in said if one.is_write]
        self.tell("only the pages that differ are written, once", written == [4, 5, 6, 7, 8], str(written))
        wanted = with_pages(blank, {at: bytes.fromhex(saved[at]) for at in written})
        self.same_pages("the tag has the pages of the card, and its own number", self.file_of_card(), wanted)
        self.take_away()

        print(" cut in the middle", flush=True)
        self.hold(described(blank))
        self.open_more("Door", "Copy")
        self.comes("nfc.copy.ready", "It is")
        self.press("ok")
        self.comes("nfc.copy.over", "Copied")
        self.take_away()
        # The device looks who is there until OK, however often that is, and then begins in the same way.
        lines = [one.line for one in said]
        begins = max(at for at, line in enumerate(lines[: lines.index(next(one.line for one in said if one.is_write))])
                     if line.startswith("a 7 52 > 16"))
        look = lines[begins : begins + 6]
        writes = [at for at, one in enumerate(said) if one.is_write]
        for count in 0, 2, len(writes) - 1:
            self.hold(described(blank))
            self.open_more("Door", "Copy")
            self.comes("nfc.copy.ready", "It is")
            self.talk()
            # It is the tag of the list from the next question on, and answers so many writings.
            self.give("nfc", "cards", "\n".join(look * 200 + leaving(lines, writes[count])))
            self.press("ok")
            self.comes("nfc.copy", "Put it back")
            self.talk()
            self.hold(described(empty("04998877665544")))
            self.give("nfc", "cards", "none")
            self.comes("nfc.copy", "Another card")
            self.tell("another tag gets nothing of it", not any(one.is_write for one in self.talk()))
            self.press("back")
            self.ends()
            now = self.rest(SETTLE)
            is_said = now.says(f"Pages 4 to {3 + count} are new") if count else now.name != "nfc.copy.over"
            self.tell(f"after {count} pages, Back says how many", is_said, str(now))
            self.take_away()

    def opens(self) -> None:
        """The tag of a figure, by the password that is made from its number."""
        uid = bytes.fromhex(BLANK)
        password, pack = password_of_figure(uid), bytes.fromhex("80800000")
        # From page 4 on nobody reads it without the password.
        settings = {131: bytes.fromhex("04000004"), 132: bytes.fromhex("5F000000")}
        locked = with_pages(file_of("ntag215", BLANK), {5: NEW, **settings, 133: password, 134: pack})
        self.hold(described(locked))
        self.go_to("Unlock", "Amiibo")
        self.comes("nfc.open.ready")
        self.rest(1000)
        self.tell("no password is said before OK", not any(one.question[0] == PWD_AUTH for one in self.talk()))
        self.press("ok")
        now = self.until(lambda now: now.name in ("nfc.open.over", "nfc.failed"), "the end of the opening")
        self.ends()
        said = [one.question[1:5].hex() for one in self.talk() if one.question[0] == PWD_AUTH]
        self.tell("it says the right one, and no other", set(said) == {password.hex()}, f"{now} {said}")
        self.rest(SETTLE)

    def programs(self) -> None:
        """What a program asks for, with the tag on the back and without."""
        with_tag = f"uid: {[*bytes.fromhex(BLANK)]}"
        print(" with no tag there", flush=True)
        self.says("page_read", "NoCardThere", _1=6)
        self.asks("nfc_scan", _1=1)
        self.tell("nfc_scan: there is no card", self.report().ending == FAILED)
        self.hold(described(file_of("ntag215", BLANK)))
        print(" with a tag", flush=True)
        self.says("page_read", "contents: [225, 16, 62, 0]", _1=3)
        self.says("page_read", "NoSuchPage", _1=400)
        self.says("page_write", f"end: Done, why: NotSaid, {with_tag}", _1=6, _2=NEW)
        self.says("page_write", "end: Same", _1=6, _2=NEW)
        self.says("page_write", "end: OtherCard", _1=6, _2=bytes(4), _5=bytes(7))
        self.talk()
        for page, data in (2, "00000100"), (3, "E1103E0F"), (130, "000001BD"):
            self.says("page_write", "why: ForGood", _1=page, _2=bytes.fromhex(data))
        self.tell("and none of these is on the air", not any(one.is_write for one in self.talk()))
        self.says("page_write", "end: Done", _1=3, _2=bytes.fromhex("E1103E0F"), _4=1)
        self.tell("with its yes, it is", [one.question[1] for one in self.talk() if one.is_write] == [3])
        self.says("nfc_scan", f"NTAG/Ultralight {BLANK}", _1=1)
        self.says("nfc_send", 'answers: "041122BF33445599BB480000E1103E0F"', _1="3000", _2=3)
        self.says("tag_read", f'kind: "NTAG215", id: "{BLANK}", read: 135, total: 135', _1=1)
        self.says("tag_copy", "end: OtherCard", _1="/ext/nfc/Door.nfc", _4=1, _5=bytes(7))
        self.says("tag_copy", "end: Copied", _1="/ext/nfc/Door.nfc", _4=1, _5=bytes.fromhex(BLANK))
        self.take_away()
        print(" with a reader", flush=True)
        self.begins("tag_use", _1="/ext/nfc/Door.nfc", _4=3)
        self.comes("nfc.use")
        wanted = as_read_by("ntag", described(file_of(*SAVED["Door"])))
        self.compare("the device is the card that a program named", self.read("ntag"), wanted)
        now = self.ends()
        self.tell("for as long as it said", now.ending == DONE and "TagUse" in now.found, now.found)
        self.rests()
        self.begins("nfc_listen", _1="/ext/nfc/Door.nfc", _2=20)
        self.comes("nfc.listen")
        self.say_password(NEW)
        now = self.ends()
        self.tell("it hears the password of a reader", f"password: {[*NEW]}" in now.found, now.found)
        self.rests()
        print(" with files", flush=True)
        self.says("nfc_kinds", "NTAG215")
        self.says("tag_save", "", _1="/ext/nfc/Made.nfc", _2="NTAG213", _3=bytes.fromhex("04010203040506"))
        self.says("tag_facts", 'kind: "NTAG213"', _1="/ext/nfc/Made.nfc")
        revision = int(self.asks("tag_facts", _1="/ext/nfc/Made.nfc").partition("revision: ")[2].partition(",")[0])
        self.says("tag_edit", "", _1="/ext/nfc/Made.nfc", _2=revision, _5=16, _6=NEW)
        self.says("tag_contents", f"[{', '.join(map(str, NEW))}", _1="/ext/nfc/Made.nfc", _2=16)

    def says(self, name: str, words: str, **fields: int | bytes | str) -> None:
        """A program asks for it, and is told these words."""
        found = self.asks(name, **fields)
        self.tell(f"{name}: {words or 'it is done'}", words in found and self.report().ending != FAILED, found)
        self.rests()

    def say_password(self, password: bytes) -> None:
        import fe_nfc_reader

        link = fe_nfc_reader.ReaderLink(self.device / "nfc.sock")
        link.on()
        link.activate()
        try:
            link.send(checked(bytes([PWD_AUTH]) + password))
        except fe_nfc_reader.Silence:
            pass
        link.off()
        link.close()

    def is_hard(self) -> None:
        """The card leaves in the middle, two of them lie there, or nothing of what it says is right."""
        file = empty(BLANK)
        said = self.record(described(file), self.read_card)
        reads = [at for at, line in enumerate(said) if line.startswith("a 40 3A")]
        self.go_to("Read a card")
        self.comes("nfc.read")
        self.give("nfc", "cards", "\n".join(leaving(said, reads[len(reads) // 2])))
        self.comes("nfc.reading", "The card moved")
        self.press("back")
        self.comes("nfc.found")
        self.ends()
        self.rests()
        self.take_away()
        part = self.report()
        self.tell("Back gives the part of it that was read", part.title == "64 of 135 parts", str(part))
        self.choose("Go on")
        self.hold(described(file))
        self.until(lambda now: now.name == "nfc.found" and now.title != part.title, "the rest")
        self.take_away()
        self.ends()
        self.rest(SETTLE)
        self.same_pages("and it gets the rest when the card is back", self.file(f"{self.save()}.nfc"), file)

        other = empty(OTHERS["NTAG215"])
        both = together(said, self.record(described(other), self.read_card))
        self.go_to("Read a card")
        self.comes("nfc.read")
        self.give("nfc", "cards", "\n".join(both))
        self.comes("nfc.found")
        self.take_away()
        self.same_pages("of two cards, one is read whole", self.file(f"{self.save()}.nfc"), other)

        self.go_to("Read a card")
        self.comes("nfc.read")
        self.give("nfc", "cards", "\n".join(line if line.endswith(" -") else f"{line} bad" for line in said))
        now = self.rest(3000)
        self.tell("a card that says nothing right is no card", now.name in ("nfc.read", "nfc.reading"), str(now))
        self.press("back")
        self.is_over_at_once("Back", STOPPED)

    def is_broken(self) -> None:
        """The chip does not answer, and the person hears that, and why. Afterwards all works again."""
        ways: dict[str, Callable[[], object]] = {
            "a card is read": lambda: self.go_to("Read a card"),
            "the device is a card": lambda: (self.open("Door"), self.press("ok")),
            "a card is copied": lambda: self.open_more("Door", "Copy"),
        }
        for fault, details in BROKEN.items():
            print(f" {fault}", flush=True)
            for what, begin in ways.items():
                self.go_home()
                self.give("nfc", "fault", fault)
                begin()
                self.fails(f"from the start, {what}", details)
            self.go_to("Read a card")
            self.comes("nfc.read")
            self.give("nfc", "fault", fault)
            # The driver hears of it by whatever it asks next.
            self.fails("in the middle of a search", "ST25R3916: ")
            # It stopped in the middle, where the driver could only find out by what it said next.
            self.give("nfc", "misuse", "none")
        file = empty(BLANK)
        self.hold(described(file))
        self.same_pages("and then a card is read", self.file_of_card(), file)
        self.rests()

    def fails(self, what: str, details: str) -> None:
        now = self.until(lambda now: now.name.startswith("nfc.failed"), "the sentence for it")
        self.ends()
        self.rest(SETTLE)
        self.press("down")
        after = self.comes("nfc.failed.details")
        self.give("nfc", "fault", "none")
        self.tell(what, now.says("NFC does not answer") and after.says(details), f"{now} {after}")

    def ends_at_once(self) -> None:
        """Back, somebody who drops the job, and a program that wants the hardware: a screen that is at work keeps it, and
        one that only looks who is there gives it away."""
        blank = described(file_of("ntag215", BLANK))
        ways: dict[str, tuple[Callable[[], object], str]] = {
            "a search": (lambda: self.go_to("Read a card"), "nfc.read"),
            "a use": (lambda: (self.open("Door"), self.press("ok")), "nfc.use"),
            "a use of FeliCa": (lambda: (self.open("Lite"), self.press("ok")), "nfc.use"),
            "a use of ISO15693": (lambda: (self.open("Label"), self.press("ok")), "nfc.use"),
            "a look for a tag": (lambda: self.open_more("Door", "Copy"), "nfc.copy.ready"),
        }
        others: dict[str, tuple[Callable[[], object], int]] = {
            "Back": (lambda: self.press("back"), STOPPED),
            "a drop": (lambda: self.wish(A_DROP), DROPPED),
            "a program": (lambda: self.begins("page_read", _1=4), STOPPED),
        }
        for what, (begin, name) in ways.items():
            print(f" {what}", flush=True)
            for who, (end, how) in others.items():
                self.go_home()
                self.hold(blank) if name == "nfc.copy.ready" else self.take_away()
                begin()
                self.comes(name)
                over = self.report().over
                end()
                if who == "a program" and not self.report().is_job:
                    now = self.rest(100)
                    self.tell("a program hears that it is busy, and it goes on", now.found == "Busy" and now.over == over)
                    continue
                self.until(lambda now, over=over: now.over > over and now.ending, "the end of the job")
                self.is_over_at_once(who, how)

    PARTS: dict[str, Callable[["Device"], None]] = {
        "reads": reads,
        "uses": uses,
        "wrote": wrote,
        "copies": copies,
        "opens": opens,
        "programs": programs,
        "hard": is_hard,
        "broken": is_broken,
        "ends": ends_at_once,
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


def leaving(said: list[str], at: int) -> list[str]:
    """A card that is gone before this answer, and stays away."""
    questions = dict.fromkeys(line.partition(" > ")[0] for line in said)
    silence = [f"{question} > -" for question in questions]
    return [*said[:at], *silence * 60, *["a 7 52 > -", "a 7 26 > -"] * SILENT]


def checked(command: bytes) -> bytes:
    import fe_nfc_reader

    return command + fe_nfc_reader.crc_a(command)


def pages(file: str) -> dict[int, str]:
    lines = [line[5:].split(": ") for line in file.splitlines() if line.startswith("Page ")]
    return {int(number): data for number, data in lines}


def empty(uid: str) -> str:
    """An NTAG215 as it is sold."""
    import fe_nfc

    # It says its password to nobody, and a reader knows it because all new ones have this one.
    return with_pages(fe_nfc.nfc_file(fe_nfc.blank("ntag215", bytes.fromhex(uid))), {133: b"\xff" * 4})


def with_pages(file: str, new: dict[int, bytes]) -> str:
    for at, data in new.items():
        before, _, after = file.partition(f"\nPage {at}: ")
        file = f"{before}\nPage {at}: {data.hex(' ').upper()}{after[11:]}"
    return file


def password_of_figure(uid: bytes) -> bytes:
    """As the readers of those figures make it."""
    return bytes(a ^ b ^ c for a, b, c in zip(uid[1:5], uid[3:7], (0xAA, 0x55, 0xAA, 0x55), strict=True))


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
