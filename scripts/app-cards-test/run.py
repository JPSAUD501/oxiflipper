#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/app_cards_test.rs in the emulator with three apps on its card, presses the keys, and plays the
other side: cards, keys, their readers, and a master of 1-Wire.

    cargo apps --example app_cards_test
    run.py target/thumbv7em-none-eabihf/release/examples/app_cards_test target/apps/trial/app_cards_test EMULATOR [PART...]

EMULATOR is a folder where scripts/emulator/setup.sh built one, with our patches. It ends with 0 when all was right, 1
when it was not, and 4 when the emulator did not run.
"""

import argparse
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from pulses import Pulses, golden, without_ends  # noqa: E402
from signals import SPEEDS, Reader, Turn, played, whole_round  # noqa: E402
from trial import PATIENCE, NoEmulator, Trial  # noqa: E402

MARK = b"oxi cards test1\0"
SAID = 2048
PRESS = 100
"""How many milliseconds a key is held, which is more than the longest that the display takes."""
DEEDS = {
    "cards": ["Read card", "Write card", "Be card", "Record", "Play", "Hear"],
    "contacts": ["Read key", "Write key", "Be key", "Ask chip", "Be chip", "Be chip on 17"],
}
REST = "(all is at rest|.* is not at rest)"
CARD = "EM4100 5800856402"
KEY = "01 11 22 33 44 55 66"


class Stuck(Exception):
    """The program crashed, or does not go on."""


class Cards(Trial):
    def __init__(self, firmware: Path, emulator: Path, card: Path, trace: Path):
        super().__init__(firmware, emulator, "--unplugged", card=card)
        self.trace, self.trace_starts = trace, 0
        self.is_right, self.at = True, 0
        self.app, self.deed = "cards", 0
        self.known = {name: dict(fields) for name, fields in golden("lfrfid/cards")}[CARD]
        heard = {name: dict(fields) for name, fields in golden("lfrfid/decode")}[CARD]
        self.round = whole_round(heard["pulses"])

    # ------------------------------------------------------------ the device

    def report(self) -> tuple[int, str]:
        """How many milliseconds it runs, and what it said that nobody waited for yet."""
        memory = self.after(MARK)
        if memory is None:
            return 0, ""
        millis, length = struct.unpack_from("<II", memory)
        assert length - self.at <= SAID, "more was said than there is room for"
        return millis, bytes(memory[8 + at % SAID] for at in range(self.at, length)).decode()

    def wait(self, pattern: str) -> re.Match[str]:
        """For the next line that is all this. What came before it is forgotten."""
        return self.wait_for_all(pattern)[0]

    def wait_for_all(self, *patterns: str) -> list[re.Match[str]]:
        """The same for one line each, in any order."""
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end:
            _, said = self.report()
            found = [match for pattern in patterns if (match := re.search(f"^{pattern}\n", said, re.M))]
            if len(found) == len(patterns):
                self.at += len(said[: max(match.end() for match in found)].encode())
                return found
            if fault := self.fault():
                raise Stuck(f"it stopped, by {fault}, after {said!r}")
            time.sleep(0.05)
        raise Stuck(f"{patterns} did not come in {said!r}")

    def pass_time(self, millis: int) -> None:
        end = self.report()[0] + millis
        until = time.monotonic() + PATIENCE
        while self.report()[0] < end:
            if time.monotonic() > until:
                raise Stuck(f"the time stands still: {self.fault()}")
            time.sleep(0.02)

    def touch(self, key: str) -> None:
        self.ask(f"sendkey {({'ok': 'ret', 'back': 'backspace'}).get(key, key)} {PRESS}")
        self.pass_time(2 * PRESS)

    def go(self, deed: str) -> None:
        """Goes to what the app can do, and presses OK for it."""
        deeds = DEEDS[self.app]
        while deeds[self.deed] != deed:
            self.touch("right")
            self.deed = (self.deed + 1) % len(deeds)
        self.trace_starts = self.trace.stat().st_size
        self.touch("ok")

    def tell(self, what: str, is_right: bool, more: str = "") -> None:
        self.is_right &= is_right
        print(f"  {'ok ' if is_right else 'BAD'} {what}{f': {more}' if more else ''}", flush=True)

    def hears(self, what: str, pattern: str) -> None:
        """The app says this next."""
        self.tell(what, True, self.wait(f"> {pattern}")[0][2:-1])

    def rests(self, what: str) -> None:
        said = self.wait(REST)[1]
        self.tell(what, said == "all is at rest", said)

    def gives_way(self) -> None:
        """Somebody else needs what the app has."""
        self.touch("up")
        somebody, rest, _ = self.wait_for_all(
            r"somebody else has it, after (\d+) us", REST, re.escape("> lost InUse(Other)")
        )
        waited = int(somebody[1])
        self.tell("somebody else gets it", waited < 8000 and rest[1] == "all is at rest", f"after {waited} us, {rest[1]}")
        self.wait("nobody else has it")

    def closes(self, name: str, limit: int = 8) -> None:
        said = self.wait(r"others waited for (\d+) us at most, and (\d+) bytes of its stack were used")
        self.wait(f"{name} closed")
        self.tell(f"{name} kept others waiting for {int(said[1]) / 1000:.1f} ms at most", int(said[1]) <= 1000 * limit,
                  f"{said[2]} bytes of its stack were used")
        self.rests("after it")

    # ---------------------------------------------------------- the other side

    def look(self, part: str, name: str) -> str:
        return self.look_at(part, name).strip()

    def lay(self, is_there: bool = True) -> None:
        self.give("rfid", "tag", ",".join(map(str, self.round)) if is_there else "none")

    def loads(self) -> Pulses:
        """What a reader hears since the last key, in microseconds."""
        with self.trace.open() as file:
            file.seek(self.trace_starts)
            turns = [turn for turn in map(Turn, file) if turn.timer == 2]
        return without_ends([part * 8 for turn in played(turns) for part in turn.level(3, True)])

    def is_the_card(self, loads: Pulses, limit: int) -> bool:
        """Whether two whole rounds of it are there, and no edge is off by more than this."""
        count = len(self.round)
        for start in range(max(0, len(loads) - 3 * count)):
            for first in range(0 if loads[start] * self.round[0] > 0 else 1, count, 2):
                pairs = [(loads[start + at], self.round[(first + at) % count]) for at in range(2 * count)]
                if all(abs(one - other) <= limit for one, other in pairs):
                    return True
        return False

    def key(self, kind: str, *data: str) -> None:
        script = str(self.emulator / "scripts/fe_ibutton.py")
        text = subprocess.run([sys.executable, script, kind, *data], capture_output=True, text=True, check=True).stdout
        self.give("ibutton", "key", text)

    def reader(self, words: str, what: str, wanted: str, *steps: tuple[list[int], int] | None) -> None:
        """One that reads something. As any master, it asks again when that is damaged, twice at most."""
        for tries in range(1, 4):
            reader = Reader(SPEEDS[words], *steps)
            self.give("ibutton", "line", reader.signal)
            while (said := self.look("ibutton", "line")) == "busy":
                time.sleep(0.02)
            reader.hear(said)
            if reader.is_told and reader.read == bytes.fromhex(wanted):
                break
        self.tell(f"{words} is told that it is there", reader.is_told, reader.presence)
        if reader.bits:
            self.tell(f"{words} reads {what}, asked {tries} times", reader.read == bytes.fromhex(wanted),
                      f"{reader.read.hex(' ')}, {reader.latest:.1f} us after the reader at the latest, and until "
                      f"{reader.shortest:.1f} us at least")

    def writer(self, words: str, sent: list[int], pattern: str) -> None:
        """One that tells the chip something, until the app says that it heard it. Nothing on the wire says that."""
        for tries in range(1, 4):
            self.reader(words, "nothing", "", (sent, 0))
            self.pass_time(300)
            if re.search(f"^> {pattern}\n", self.report()[1], re.M):
                break
        self.hears(f"the app hears what it was told {tries} times", pattern)

    # ---------------------------------------------------------------- the parts

    def cards(self) -> None:
        self.lay()
        self.go("Read card")
        self.hears("reads a card", re.escape("EM4100 [58, 00, 85, 64, 02]"))
        self.lay(False)
        self.hears("hears that it went", "gone")
        self.ask("qom-set /machine/rfid t5577 blank")
        self.go("Write card")
        self.hears("writes it on a blank", "written")
        blocks, wanted = self.look("rfid", "t5577").split(), self.known["t5577"].split()
        self.tell("which is the card", blocks[: len(wanted)] == wanted, " ".join(blocks))
        self.lay(False)
        self.go("Be card")
        self.hears("is the card", "begins")
        self.pass_time(500)
        self.tell("a reader hears it", self.is_the_card(self.loads(), 0))
        self.touch("back")
        self.wait("Back ended what was sent")
        self.hears("the app hears of it", "ended Stopped")

        self.go("Be card")
        self.hears("is the card again", "begins")
        self.gives_way()

        self.lay()
        self.go("Record")
        self.hears("records", "begins")
        self.pass_time(1000)
        self.touch("ok")
        self.hears("has recorded", "stopped")
        self.lay(False)
        self.go("Play")
        self.hears("plays that", "begins")
        self.hears("to its end", "ended Whole")
        self.tell("a reader hears the card", self.is_the_card(self.loads(), 16))
        self.lay()
        self.go("Hear")
        self.hears("hears 1000 pulses", "enough")
        self.lay(False)

        self.lay()
        self.go("Read card")
        self.hears("reads a card", "EM4100 .*")
        self.touch("left")
        self.wait("locked")
        self.rests("under the lock")
        self.lay(False)
        self.touch("left")
        self.wait("unlocked")
        self.hears("looks for it again after it", "gone")

    def keys(self) -> None:
        self.key("ds1990", *KEY.split())
        self.go("Read key")
        found = self.wait(r"> (Dallas.*)")[1]
        self.tell("reads a contact key", "[01, 11, 22, 33, 44, 55, 66, " in found, found)
        number = bytes(int(byte, 16) for byte in re.findall(r"\b[0-9A-F]{2}\b", found)).hex(" ")
        self.ask("qom-set /machine/ibutton key none")
        self.hears("hears that it went", "gone")
        self.key("rw1990.1")
        self.hears("reads a blank", "Dallas.*")
        self.go("Write key")
        self.hears("writes the key on it", "written")
        self.hears("reads that it is there", re.escape(found))
        self.ask("qom-set /machine/ibutton key none")
        self.hears("hears that it went too", "gone")
        self.go("Be key")
        self.hears("is the key", "begins")
        for words in ("a fast reader", "a slow one"):
            self.reader(words, "its number", number, ([0x33], 8))
        self.touch("back")
        self.wait("Back ended what was sent")
        self.hears("the app hears of it", "ended Stopped")

    def asks(self) -> None:
        self.ask("qom-set /machine one-wire-pin 4")
        self.key("ds1992", *"08 11 22 33 44 55 66".split())
        self.go("Ask chip")
        self.hears("asks a chip on A4", re.escape("[08, 11, 22, 33, 44, 55, 66, ") + "..?" + re.escape("] [00, ") + ".*")
        self.ask("qom-set /machine/ibutton key none")
        self.go("Ask chip")
        self.hears("nobody there", r"refused Missing\(Chip\)")

    def chip(self, deed: str, pin: int) -> None:
        self.ask(f"qom-set /machine one-wire-pin {pin}")
        self.go(deed)
        self.hears(f"is a thermometer on pin {pin}", "begins")
        number = "28 01 02 03 04 05 06"
        for words, says in zip(SPEEDS, ([1, 2, 3], [4, 5, 6], [7, 8, 9]), strict=True):
            # The number has its own check in the last byte, so a search is not needed to see that it is whole.
            before = "50 05 4B" if says[0] == 1 else bytes(at - 3 for at in says).hex(" ")
            self.reader(words, "its number and what it measured", f"{number} {crc(number):02x} {before}",
                        ([0x33], 8), None, ([0xCC, 0xBE], 3))
            told = ", ".join(f"{byte:02X}" for byte in says)
            self.writer(words, [0xCC, 0x4E, *says], re.escape(f"told 4E [{told}]"))
        self.touch("left")
        self.wait("locked")
        self.rests("under the lock")
        self.touch("left")
        self.wait("unlocked")
        self.go(deed)
        self.hears("is one again", "begins")
        self.gives_way()
        self.go(deed)
        self.hears("is one until it closes", "begins")

    def hostile(self) -> None:
        self.hears("as it opens, without a key", r"opens refused NotAllowed\(Key\)")
        self.touch("ok")
        # An app does not even carry the calls of what it names no right for.
        self.hears("a pin without the right", "asks refused NotPossible")
        self.touch("right")
        self.hears("with an arrow", r"arrow refused NotAllowed\(.*\)")
        self.touch("ok")
        self.hears("the lock that is for ever", r"asks refused NotAllowed\(.*\)")
        self.touch("right")
        self.touch("ok")
        self.hears("a coil that stays on", "asks refused NotPossible")
        self.touch("right")
        self.touch("ok")
        self.hears("a field that a key was for", "asks begins")
        self.tell("it is there", self.look("rfid", "field") != "off", self.look("rfid", "field"))
        self.touch("back")
        self.wait("Back ended what was sent")
        self.hears("and wants to go on", r"ended Stopped, again refused NotAllowed\(Key\)")
        self.rests("after Back")
        for steps, what in ((1, "it hangs while it sends"), (5, "it asks again and again")):
            for _ in range(steps):
                self.touch("right")
            self.touch("ok")
            said = self.wait(r"others waited for (\d+) us at most, .*")
            end = self.wait(r"hostile_cards is over: (.*)")[1]
            self.tell(what, int(said[1]) <= 8000, f"{end}, and others waited for {int(said[1]) / 1000:.1f} ms at most")
            self.rests("after its end")
            self.wait("hostile_cards opens")

    PARTS = {
        "cards": cards,
        "keys": keys,
        "asks": asks,
        "chip-on-a4": lambda self: self.chip("Be chip", 4),
        "chip-on-17": lambda self: self.chip("Be chip on 17", 17),
    }

    def try_all(self, parts: list[str]) -> None:
        sizes = self.wait(r"(\d+) bytes for all that an app has, and (\d+) for what keeps it")
        print(f"  {sizes[1]} bytes for all that an app has, and {sizes[2]} for the future that keeps it", flush=True)
        for name in parts or self.PARTS:
            for app in DEEDS:
                self.wait(f"{app} opens")
                self.app, self.deed = app, 0
                if name != "hostile" and (name == "cards") == (app == "cards"):
                    print(name, flush=True)
                    self.PARTS[name](self)
                self.touch("back")
                # A master at overdrive speed has the device for itself, until it is quiet for 15 ms.
                self.closes(app, 17 if name.startswith("chip") else 8)
            self.wait("hostile_cards opens")
            if name in ("cards", "hostile"):
                print("hostile", flush=True)
                self.hostile()
            self.touch("back")
            self.closes("hostile_cards")
        if fault := self.fault():
            raise Stuck(fault)


def crc(number: str) -> int:
    rest = 0
    for byte in bytes.fromhex(number):
        for bit in range(8):
            rest = rest >> 1 ^ (0x8C if (rest ^ byte >> bit) & 1 else 0)
    return rest


def card_with(apps: Path, folder: Path, emulator: Path) -> Path:
    """The image of a card with the three apps."""
    (folder / "card/apps").mkdir(parents=True)
    for name in (*DEEDS, "hostile_cards"):
        shutil.copy(apps / f"{name}.oxi", folder / "card/apps")
    script = emulator / "scripts/make_sdcard.py"
    call = [sys.executable, script, folder / "sd.img", "--resources", folder / "card", "--size", "64M"]
    subprocess.run(call, check=True, stdout=subprocess.DEVNULL)
    return folder / "sd.img"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("apps", type=Path)
    parser.add_argument("emulator", type=Path)
    names = [*Cards.PARTS, "hostile"]
    parser.add_argument("parts", nargs="*", metavar="PART", choices=[[], *names], help=", ".join(names))
    given = parser.parse_args()
    emulator = given.emulator.resolve()
    with tempfile.TemporaryDirectory(prefix="app-cards-test-") as name:
        folder = Path(name)
        os.environ["OXIFLIPPER_TIMER_TRACE"] = str(folder / "trace")
        (folder / "trace").touch()
        try:
            card = card_with(given.apps, folder, emulator)
            with Cards(given.firmware.resolve(), emulator, card, folder / "trace") as trial:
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
