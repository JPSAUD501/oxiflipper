#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/ibutton_test.rs in the emulator, presses the keys of the device, holds keys and readers to its
pins, and says whether the area of the contact keys did what its screens say.

    OXIFLIPPER_LARGE_EXAMPLE=1 cargo firmware --example ibutton_test
    run.py target/thumbv7em-none-eabihf/release/examples/ibutton_test EMULATOR [PART...]

EMULATOR is a folder where scripts/emulator/setup.sh built one, with our patches: a memory key can be written there, and
one can want the 5 V. The keys are those of crates/golden, and what the device keeps of them has to be the files that
Momentum wrote. The readers are those of scripts/emulator/signals.py. It ends with 0 when all was right, 1 when it was
not, and 4 when the emulator did not run.

The code of the driver is not in the program but beside it, and this puts it on the card.
"""

import argparse
import importlib.util
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import PATIENCE, NoEmulator  # noqa: E402

spec = importlib.util.spec_from_file_location("signals", ROOT / "scripts/signals-test/run.py")
signals = importlib.util.module_from_spec(spec)
spec.loader.exec_module(signals)

MARK = b"oxi ibutton test"
SAID = 32 * 1024
AT_ONCE = 50
"""In how many milliseconds after a key all is at rest. The keys are looked at every 5, and a page takes most of it."""
A_NUMBER = 2_000
"""The same while a number is written, which is not left by halves. The slowest blank takes this long."""
PRESS = 60
BLANKS = ("rw1990.1", "RW1990"), ("rw1990.2", "RW1990"), ("tm2004", "TM2004"), ("tm01x", "TM01x")
OTHERS = {"ds1992": "08 77 66 55 44 33 22", "ds1971": "14 77 66 55 44 33 22", "ds1996": "0C 77 66 55 44 33 22"}
"""Memory keys to write to."""


class File(NamedTuple):
    text: str
    number: bytes
    memory: bytes


def files() -> dict[str, File]:
    """Those that Momentum saves again as they were, and one with the largest memory."""
    found = {}
    for name, fields in signals.golden("ibutton/files"):
        fields = dict(fields)
        if fields.get("saved") == "the same":
            text = fields["file"].strip('"').encode().decode("unicode_escape")
            number = re.search(r"^(?:Rom )?Data: (.*)$", text, re.M)[1]
            memory = re.search(r"^(?:Sram|Eeprom) Data: (.*)$", text, re.M)
            found[name] = File(text, bytes.fromhex(number), bytes.fromhex(memory[1]) if memory else b"")
    number, memory = bytes.fromhex("0C 12 34 56 78 9A BC 05"), bytes(at * at >> 3 & 0xFF for at in range(8192))
    head = "Filetype: Flipper iButton key\nVersion: 2\nProtocol: DS1996\n"
    text = f"{head}Rom Data: {number.hex(' ').upper()}\nSram Data: {memory.hex(' ').upper()}\n"
    return found | {"a DS1996": File(text, number, memory)}


FILES = files()
TALKING = {name: (kind.split()[0].lower(), kind.split(" ", 1)[1], sent) for name, kind, sent in signals.talking_keys()}

SENT = "Cyfral 1234", "Metakom 12355678", "Cyfral FFFF"
"""The ones of these that the device is itself."""


class Keys(signals.Signals):
    def __init__(self, firmware: Path, emulator: Path, card: Path):
        super().__init__(firmware, emulator, card=card)
        self.image = card
        self.lines: list[tuple[int, str]] = []
        self.length, self.rest_of_line = 0, ""

    # -------------------------------------------------------- what the device says

    def read_on(self) -> int:
        """Gives its milliseconds."""
        memory = self.after(MARK)
        if memory is None:
            return 0
        millis, length = (int.from_bytes(memory[at : at + 4], "little") for at in (0, 4))
        assert length - self.length <= SAID, "more was said than there is room for"
        new = bytes(memory[8 + at % SAID] for at in range(self.length, length)).decode()
        *lines, self.rest_of_line = (self.rest_of_line + new).split("\n")
        self.length = length
        for micros, _, text in (line.partition(" ") for line in lines):
            self.lines.append((int(micros), text))
            if "is not at rest" in text:
                self.tell("all is at rest after each job", False, text)
        return millis

    def now(self) -> int:
        self.read_on()
        return len(self.lines)

    def wait(self, pattern: str, since: int) -> tuple[int, str]:
        """The first line with this from this one on, and at which microsecond it came. It may take long, as long as
        something is said."""
        end, seen = time.monotonic() + PATIENCE, 0
        while time.monotonic() < end:
            self.read_on()
            if len(self.lines) > seen:
                end, seen = time.monotonic() + PATIENCE, len(self.lines)
            for micros, text in self.lines[since:]:
                if re.search(pattern, text):
                    return micros, text
            time.sleep(0.02)
        self.check()
        last = "\n    ".join(f"{micros} {text}" for micros, text in self.lines[max(0, since - 5) :])
        raise signals.Stuck(f"{pattern!r} did not come. It said\n    {last}")

    def pass_by(self, millis: int) -> None:
        end = self.read_on() + millis
        while self.read_on() < end:
            time.sleep(0.01)

    def press(self, key: str, pattern: str) -> int:
        """Until this is said. Gives the first line that came after it."""
        # A key that is on its way to one screen does nothing on the one that came up just before it.
        self.pass_by(400)
        since = self.now()
        self.touch(key, PRESS)
        self.wait(pattern, since)
        return since

    def screen(self, name: str, words: str, since: int) -> str:
        return self.wait(rf"^screen ibutton\.{re.escape(name)}: .*{words}", since)[1]

    def is_shown(self) -> str:
        return next((text for _, text in reversed(self.lines) if text.startswith("screen ")), "")

    def tab(self, name: str) -> None:
        """One of those of the first screen."""
        tabs = ["read", "favorites", "remotes", "cards"]
        while (now := self.is_shown().split(":")[0].removeprefix("screen home.")) != name:
            self.press("right" if tabs.index(now) < tabs.index(name) else "left", r"^screen home\.")

    def open_read(self) -> int:
        self.tab("read")
        return self.press("ok", r"^screen ibutton\.read: ")

    def open_pins(self) -> int:
        self.open_read()
        self.press("down", r"^screen ibutton\.read\.kind: ")
        self.press("down", r"^screen ibutton\.read\.kind: ")
        return self.press("ok", r"^screen ibutton\.pins: ")

    def open_key(self, name: str) -> int:
        """One that is saved."""
        self.tab("cards")
        self.wait(r"^screen home\.cards: .*\|", 0)
        self.select(name)
        return self.press("ok", r"^screen ibutton\.ready: ")

    def home(self) -> None:
        self.nothing()
        end = time.monotonic() + PATIENCE
        while not self.is_shown().startswith("screen home."):
            if time.monotonic() > end:
                raise signals.Stuck(f"Back does not leave {self.is_shown()!r}")
            self.press("back", "^key Back")
            self.pass_by(150)

    def leave(self) -> None:
        self.home()
        self.pass_by(100)
        volts = [text for _, text in self.lines if text.startswith("5 V: ")]
        self.tell("the 5 V are off after it", volts[-1].startswith("5 V: Off"), volts[-1])

    def select(self, row: str) -> None:
        """With Down, in the list that is shown."""
        seen = []
        while f"|>{row}=" not in (shown := self.is_shown()):
            if shown in seen:
                raise signals.Stuck(f"there is no {row!r} in {shown!r}")
            seen.append(shown)
            self.press("down", "^screen ")

    def stop(self, key: str, what: str, within: int = AT_ONCE) -> int:
        """Ends the job that is at the pins with one of the three ways that there are."""
        end = {"back": "is at rest$", "left": "is at rest$", "right": "^somebody else has it$"}[key]
        since = self.press(key, end)
        begun = self.wait(f"^key {key.capitalize()}$", since)[0]
        ended = self.wait(end, since)[0]
        who = {"back": "Back stops", "left": "to drop it stops", "right": "somebody else gets the hardware of"}[key]
        self.tell(f"{who} {what}", ended - begun <= within * 1000, f"after {(ended - begun) / 1000:.1f} ms")
        if key == "right":
            self.wait("^somebody else is done$", since)
        return since

    # --------------------------------------------------------- what is on the pins

    def hold(self, kind: str, *data: str, more: str = "") -> None:
        text = self.key(kind, *data)
        if more:
            self.give("ibutton", "key", text + more)

    def hold_file(self, file: File) -> None:
        path = Path(self.scratch.name) / "key.ibtn"
        path.write_text(file.text)
        text = self.key(str(path))
        if len(file.memory) == 8192:
            lines = [line for line in text.splitlines() if not line.startswith("mem ")]
            lines += [f"mem {file.memory[at : at + 32].hex(' ')}" for at in range(0, 8192, 32)]
            self.give("ibutton", "key", "\n".join(lines) + "\n")

    def hold_talking(self, sent: signals.Pulses) -> None:
        round_ = ",".join(f"{pulse:+d}" for pulse in signals.joined(sent))
        self.give("ibutton", "key", f"type wave\nwave {round_}\n")

    def nothing(self) -> None:
        self.ask("qom-set /machine/ibutton key none")

    def is_kept(self, since: int) -> str:
        """What is in the file that a key has until it gets a name."""
        job = self.wait("begins: ibutton.keep", since)[1].split()[1]
        self.wait(f"^job {job} is over: Done", since)
        call = ["mcopy", "-n", "-i", str(self.image), "::ibutton/.draft.ibtn", "-"]
        return subprocess.run(call, capture_output=True, text=True, check=True).stdout

    # ------------------------------------------------------------------- the parts

    def read(self) -> None:
        for name, file in FILES.items():
            if len(file.number) != 8 or name.startswith("the "):
                continue
            self.open_read()
            since = self.now()
            self.hold_file(file)
            shown = self.screen("found", "", since)
            kept = self.is_kept(since)
            self.tell(f"{name} is read, and kept as Momentum's file has it", kept == file.text,
                      f"{shown.partition(': ')[2]}, {len(file.memory)} bytes")
            self.home()
        for name, (kind, number, sent) in TALKING.items():
            self.open_read()
            since = self.now()
            self.hold_talking(sent)
            shown = self.screen("found", "", since)
            kept = self.is_kept(since)
            self.tell(f"{name} is read, and kept", kept.endswith(f"Protocol: {kind.capitalize()}\nData: {number}\n"),
                      shown.partition(": ")[2])
            self.home()

    def read_badly(self) -> None:
        self.open_read()
        since = self.now()
        self.hold_file(FILES["a DS1990"]._replace(text=FILES["a DS1990"].text.replace("BC 3D", "BC 3E")))
        self.tell("a wrong check is not taken for a key", True, self.screen("unsure", "Read it again", since))
        self.nothing()
        since = self.press("ok", r"^screen ibutton\.read: ")
        self.hold("dsgeneric", *["00"] * 8)
        self.tell("one that says nothing but zeros is something", True, self.screen("read", "Something is there", since))
        self.nothing()
        self.tell("and then gone", True, self.screen("read", "Hold it to the pins", self.now()))

    def stop_to_read(self) -> None:
        for key in ("back", "left", "right"):
            since = self.open_read()
            self.wait("begins: ibutton.read", since)
            self.pass_by(300)
            self.stop(key, "the look for a key")
            self.home()
            since = self.open_read()
            self.hold_file(FILES["a DS1996"])
            self.screen("read", "Hold it still", since)
            self.stop(key, "it halfway in a memory")
            self.home()

    def search(self) -> None:
        since = self.open_pins()
        # A thermometer, which has no kind of its own here.
        self.hold("dsgeneric", *"28 FF 64 1F 80 16 04".split())
        self.tell("a thermometer is found by its number", True, self.screen("pins", "FF 64 1F 80 16 04", since))
        since = self.now()
        self.hold_file(FILES["a DS1992"])
        self.tell("and so is a memory key", True, self.screen("pins", "12 34 56 78 9A BC F1", since))
        self.select("12 34 56 78 9A BC F1")
        since = self.press("ok", r"^screen ibutton\.found: ")
        kept = self.is_kept(since)
        self.tell("which is read from the list", kept == FILES["a DS1992"].text)
        self.select("More")
        self.press("ok", r"^screen ibutton\.more: ")
        self.select("See memory")
        since = self.press("ok", "is over: Done")
        self.wait("is over: Done", since)
        shown = self.screen("data", "00", since)
        self.tell("and shows its memory", "00070E15" in shown.replace(" ", ""), shown)
        self.home()
        for key in ("back", "left", "right"):
            since = self.open_pins()
            self.wait("begins: ibutton.search", since)
            self.pass_by(300)
            self.stop(key, "the search")
            self.home()

    def ready_to_copy(self, key: str, row: str, name: str) -> int:
        self.open_key(key)
        self.press("down", r"^screen ibutton\.details: ")
        self.press("ok", r"^screen ibutton\.edit: ")
        self.select(row)
        return self.press("ok", rf"^screen ibutton\.{name}\.ready: .*Put the new key")

    def copy(self) -> None:
        wanted = FILES["a DS1990"].number
        since = self.ready_to_copy("a DS1990", "Copy", "copy")
        for blank, words, more in (*((*both, "") for both in BLANKS), ("rw1990.1", "RW1990", "volts 5\n")):
            what = f"a {blank}{' that wants 5 V' if more else ''}"
            self.hold(blank, more=more)
            self.screen("copy.ready", r"\| It is ", since)
            self.pass_by(300)
            had = self.number()
            since = self.press("ok", r"^screen ibutton\.copy: .*Copying")
            shown = self.screen("copy.over", "", since)
            is_right = "Copied" in shown and words in shown and had[0] == 1 and not any(had[1:7])
            self.tell(f"{what} has its own number until OK, and the new one after",
                      is_right and self.number() == wanted, shown.partition(": ")[2])
            since = self.press("ok", r"^screen ibutton\.copy\.ready: ")
        # This one is no blank, and keeps its number.
        self.hold("ds1990", *"01 77 66 55 44 33 22".split())
        self.screen("copy.ready", r"\| It is 01", since)
        since = self.press("ok", r"^screen ibutton\.copy: ")
        shown = self.screen("copy.over", "It does not change", since)
        self.tell("what is no blank stays as it is", self.number()[1] == 0x77, shown.partition(": ")[2])
        since = self.press("ok", r"^screen ibutton\.copy\.ready: ")
        self.screen("copy.ready", r"\| It is 01", since)
        self.pass_by(400)
        since = self.now()
        self.nothing()
        self.touch("ok", PRESS)
        self.tell("a key that is gone is missed", True, self.screen("copy.over", "No key there", since))

    def stop_a_copy(self) -> None:
        for key, within in (("back", A_NUMBER), ("left", AT_ONCE), ("right", A_NUMBER)):
            since = self.ready_to_copy("a DS1990", "Copy", "copy")
            self.wait("begins: ibutton.look", since)
            self.pass_by(300)
            # Back leaves a screen that only looks when it goes up again, as everywhere.
            self.stop(key, "the look for the other key", AT_ONCE + PRESS)
            self.home()
            since = self.ready_to_copy("a DS1990", "Copy", "copy")
            self.hold("ds1990", *"01 77 66 55 44 33 22".split())
            self.screen("copy.ready", r"\| It is 01", since)
            self.press("ok", r"^screen ibutton\.copy: ")
            self.pass_by(100)
            self.stop(key, "a copy", within)
            self.home()

    def number(self) -> bytes:
        return bytes.fromhex(self.look_at("ibutton", "rom"))

    def copy_memory(self) -> None:
        for kind, more in (("ds1992", ""), ("ds1971", "volts 5\n"), ("ds1996", "")):
            wanted = FILES[f"a {kind.upper()}"].memory
            since = self.ready_to_copy(f"a {kind.upper()}", "Copy memory", "memory")
            self.hold(kind, *OTHERS[kind].split(), more=more)
            self.screen("memory.ready", r"\| It is ", since)
            self.pass_by(300)
            is_blank = not any(bytes.fromhex(self.look_at("ibutton", "mem")))
            since = self.press("ok", r"^screen ibutton\.memory: ")
            if kind == "ds1996":
                self.screen("memory", "of 8", since)
                self.pass_by(500)
                self.stop("back", "it between two parts")
                shown = self.screen("memory.stopped", "Stopped", since)
                self.tell("it says how far it came", True, shown.partition(": ")[2])
                since = self.press("ok", r"^screen ibutton\.memory: ")
            shown = self.screen("memory.over", "", since)
            now = bytes.fromhex(self.look_at("ibutton", "mem"))
            self.tell(f"a {kind.upper()}{' that wants 5 V' if more else ''} has the {len(wanted)} bytes after OK",
                      is_blank and now == wanted and "Memory copied" in shown, shown.partition(": ")[2])
            self.tell("and its own number", self.number().hex(" ").upper().startswith(OTHERS[kind]))
            self.home()

    def is_asked(self, words: str, count: int) -> tuple[signals.Reader, str]:
        """For its number, and for what is left of `count` from the start of its memory. Gives what the device did too."""
        steps = [([0x33], 8), ([0xF0, 0, 0], count - 8)] if count > 8 else [([0x33], 8)]
        reader = signals.Reader(signals.SPEEDS[words], *steps)
        return reader, self.play_line(reader.signal, self.sleep_until)

    def is_answered(self) -> bool:
        _, said = self.is_asked("a fast reader", 8)
        return bool(said.strip())

    def sleep_until(self, is_over: Callable[[], bool]) -> None:
        while not is_over():
            self.check()
            time.sleep(0.02)

    def be_a_key(self) -> None:
        for name in ("a DS1990", "a DS1992", "a DS1996"):
            file = FILES[name]
            number = file.number + file.memory[:32]
            self.open_key(name)
            self.pass_by(300)
            self.tell("nobody is answered before OK", not self.is_answered())
            since = self.press("ok", "begins: ibutton.use")
            self.screen("use", "Its pins to the reader", since)
            self.pass_by(300)
            # Of these keys, only this one knows overdrive speed.
            for words in list(signals.SPEEDS)[: 3 if name == "a DS1996" else 2]:
                self.judge_reader(f"{name}: {words}", *self.is_asked(words, len(number)), number)
            self.tell("the person hears of a reader", True, self.screen("use", "It was read", since))
            since = self.now()
            # Another key begins to say that it is there after this one did, and does not let go.
            self.play_line("100,-480,60,-600,500", self.sleep_until)
            self.tell("and of another key", True, self.screen("use", "Another key is there", since))
            since = self.now()
            self.is_answered()
            self.tell("until it is gone", True, self.screen("use", "It was read", since))
            self.stop({"a DS1990": "back", "a DS1992": "left", "a DS1996": "right"}[name], "it")
            self.home()
            self.pass_by(300)
            self.tell("nobody is answered after it", not self.is_answered())

    def be_a_key_that_talks(self) -> None:
        for key, name in zip(("back", "left", "right"), SENT, strict=True):
            sent = TALKING[name][2]
            self.trace_starts = self.trace.stat().st_size
            self.open_key(name)
            self.pass_by(300)
            self.tell("nothing is sent before OK", not self.played(1))
            since = self.press("ok", "begins: ibutton.use")
            self.screen("use", "Its pins to the reader", since)
            self.pass_by(500)
            self.stop(key, "it")
            pulses = sent * 20
            if name.startswith("Metakom"):
                # Its gap comes first here.
                pulses = [-125, *pulses]
            played = [part for turn in self.played(1) for part in turn.level(2, False)]
            self.judge(name, played, [pulse * signals.BEATS for pulse in pulses], 0, "beats", is_low_at_rest=False)
            self.home()
        self.open_key(SENT[0])
        since = self.press("ok", "begins: ibutton.use")
        self.screen("use", "Its pins to the reader", since)
        self.pass_by(100)
        # The device does nothing else for so long that the pulses run out.
        since = self.press("up", "is over: Failed")
        self.tell("the person hears that it was cut off", True, self.screen("use.cut-off", "It was cut off", since))
        since = self.press("ok", "begins: ibutton.use")
        self.tell("and OK begins again", True, self.screen("use", "Its pins to the reader", since))

    def pull_the_card(self) -> None:
        """Before, while and after the code of the driver is read."""
        self.card_goes(False)
        since = self.open_read()
        self.tell("without the card there is no driver", True, self.wait("has no contact: ", since)[1])
        self.wait("is at rest$", since)
        self.home()
        self.card_goes(True)
        for millis in range(0, 60, 6):
            since = self.open_read()
            self.wait("begins: ibutton.read", since)
            self.pass_by(millis)
            self.card(False)
            came = self.wait("has (the|no) contact", since)[1]
            self.home()
            self.wait("is at rest$", since)
            self.tell(f"all is at rest when it goes {millis} ms after the beginning", True, came)
            self.card_goes(True)
        since = self.open_read()
        self.wait("has the contact", since)
        self.card_goes(False)
        since = self.now()
        self.hold_file(FILES["a DS1992"])
        self.tell("a driver that is there stays without the card", True, self.screen("found", "", since))
        self.home()
        self.card_goes(True)
        self.open_key("a DS1990")
        since = self.press("ok", "begins: ibutton.use")
        self.screen("use", "Its pins to the reader", since)
        since = self.now()
        self.card_goes(False)
        self.wait("is at rest$", since)
        self.tell("a key from the card is gone with it", not self.is_answered())
        self.card_goes(True)

    def card_goes(self, is_in: bool) -> None:
        """Until the device has seen it."""
        self.card(is_in)
        self.pass_by(1500)

    TRIED = {
        "read": read,
        "read-badly": read_badly,
        "stop-to-read": stop_to_read,
        "search": search,
        "copy": copy,
        "stop-a-copy": stop_a_copy,
        "copy-memory": copy_memory,
        "be-a-key": be_a_key,
        "be-a-key-that-talks": be_a_key_that_talks,
        "pull-the-card": pull_the_card,
    }

    def try_all(self, parts: list[str]) -> None:
        self.wait("^screen home", 0)
        for name in parts:
            print(name, flush=True)
            self.TRIED[name](self)
            self.leave()
        self.check()


def fill(folder: Path, emulator: Path, firmware: Path) -> Path:
    """The card with the keys, and the code that `cargo firmware` put beside the program."""
    parts = folder / "files/oxiflipper/parts"
    parts.mkdir(parents=True)
    for piece in Path(f"{firmware}.pieces").glob("*.piece"):
        shutil.copy(piece, parts)
    keys = folder / "files/ibutton"
    keys.mkdir(parents=True)
    for name, file in FILES.items():
        (keys / f"{name}.ibtn").write_text(file.text)
    for name, (kind, number, _) in TALKING.items():
        head = "Filetype: Flipper iButton key\nVersion: 2\n"
        (keys / f"{name}.ibtn").write_text(f"{head}Protocol: {kind.capitalize()}\nData: {number}\n")
    card = folder / "card.img"
    call = [sys.executable, emulator / "scripts/make_sdcard.py", card, "--resources", folder / "files", "--size", "256M"]
    subprocess.run(call, check=True, stdout=subprocess.DEVNULL)
    return card


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("parts", nargs="*", metavar="PART", choices=[[], *Keys.TRIED], help=", ".join(Keys.TRIED))
    given = parser.parse_args()
    parts, emulator = given.parts or list(Keys.TRIED), given.emulator.resolve()
    with tempfile.TemporaryDirectory(prefix="ibutton-test-") as name:
        folder = Path(name)
        os.environ["OXIFLIPPER_TIMER_TRACE"] = str(folder / "trace")
        try:
            with Keys(given.firmware.resolve(), emulator, fill(folder, emulator, given.firmware)) as trial:
                trial.try_all(parts)
                return 0 if trial.right else 1
        except signals.Stuck as stuck:
            print(stuck, file=sys.stderr)
            return 1
        except NoEmulator as trouble:
            print(trouble, file=sys.stderr)
            return 4


if __name__ == "__main__":
    sys.exit(main())
