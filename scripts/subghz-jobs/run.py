#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/subghz_jobs.rs in the emulator with a card, and uses the Sub-GHz area as a person does: it
reads the screen, presses the keys, puts what Momentum's captures have on the air, and looks at what the chip does.

    OXIFLIPPER_LARGE_EXAMPLE=1 cargo firmware --example subghz_jobs
    run.py target/thumbv7em-none-eabihf/release/examples/subghz_jobs EMULATOR [PART...]

The area, all in one program, is larger than the flash of the chip, so this links only when FLASH in memory.x is moved to
where there is room for it, in an emulator that was given as much. For the firmware the area is cut into parts.

EMULATOR is a folder where scripts/emulator/setup.sh built one. It needs mtools and dosfstools for the cards. Without a
PART it does all of them. It ends with 0 when all was right, 1 when it was not, and 4 when the emulator did not run.
"""

import argparse
import json
import re
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from pulses import Pulses, golden, unpack, without_ends  # noqa: E402
from trial import PATIENCE, RAM, NoEmulator, Trial, tell  # noqa: E402

MARK = b"oxi subghz jobs\0"
KEYS = {"ok": "ret", "back": "backspace"}
HERTZ = 433_920_000
# What firmware/memory.x gives to what is always there, with the stack at its end.
ALWAYS = 80 * 1024


class Screen(NamedTuple):
    """The report of the example, in its order."""

    now: int
    begun: int
    over: int
    ending: int
    rest: int
    rivals: int
    waited: int
    job: int
    all: int
    shell: int
    held: int
    samples: int
    name: str
    says: str
    title: str
    ok: str
    rows: tuple[tuple[bool, str, str], ...]
    lines: tuple[str, ...]

    @property
    def selected(self) -> str:
        return next((text for is_on, text, _ in self.rows if is_on), "")

    @property
    def words(self) -> str:
        """All that a person can read there."""
        rows = [f"{'>' if is_on else ' '} {text} | {value}" for is_on, text, value in self.rows]
        return "\n".join([f"[{self.name}] {self.says} {self.title!r} OK: {self.ok!r}", *rows, *self.lines])


def read(memory: bytes) -> Screen | None:
    """Nothing while the example is writing it."""
    sequence, *numbers = struct.unpack_from("<14I", memory)
    if sequence % 2 or not sequence:
        return None
    text = memory[56 : 56 + numbers.pop()].decode(errors="replace")
    # A title, a row and a line may each go on in a second line.
    head, *content = re.split(r"\n(?=[=> ])", text.removesuffix("\n"))
    name, says, *titles, ok = head.split("\n")
    title, rows, lines = " ".join(titles), {}, []
    for line in content:
        line = line.replace("\n", " ")
        if line.startswith("="):
            lines.append(line[1:])
        else:
            node, what, value = (line.split("\t") + ["", ""])[:3]
            # What cannot be chosen has no number of its own.
            rows[int(node[1:]), "" if int(node[1:]) else what] = (node[0] == ">", what, value)
    return Screen(*numbers, name, says, title, ok, tuple(rows[at] for at in sorted(rows)), tuple(lines))


class Failure(Exception):
    pass


class Device(Trial):
    is_right = True

    def check(self, what: str, got: object, wanted: object) -> None:
        self.is_right &= tell(what, got, wanted)

    def of(self, name: str) -> str:
        return self.look_at("subghz", name)

    def screen(self) -> Screen:
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end:
            memory = self.after(MARK)
            if memory and (screen := read(memory)):
                return screen
            if fault := self.fault():
                raise Failure(fault)
            time.sleep(0.01)
        raise Failure("It says nothing.")

    def until(self, what: str, is_right: Callable[[Screen], bool]) -> Screen:
        end = time.monotonic() + PATIENCE
        while not is_right(screen := self.screen()):
            if time.monotonic() > end:
                raise Failure(f"It is never {what}:\n{screen.words}\n{screen}")
            time.sleep(0.02)
        return screen

    def hold(self, key: str, milliseconds: int) -> None:
        """In the time of the device."""
        self.ask(f"sendkey {KEYS.get(key, key)} {milliseconds}")

    def tap(self, key: str) -> Screen:
        """Presses it, and gives the screen the time to say what it did."""
        self.hold(key, 60)
        return self.pause(700)

    def pause(self, milliseconds: int) -> Screen:
        """In the time of the device."""
        end = self.screen().now + milliseconds
        return self.until("so late", lambda screen: screen.now >= end)

    def choose(self, row: str) -> None:
        """Goes to a row that begins like this, and presses OK."""
        for _ in range(40):
            if self.screen().selected.startswith(row):
                self.tap("ok")
                return
            self.tap("down")
        raise Failure(f"There is no {row!r}:\n{self.screen().words}")


def tool(*call: object) -> None:
    subprocess.run([str(part) for part in call], check=True, stdout=subprocess.DEVNULL)


def recorded(name: str, part: str) -> dict[str, str]:
    """One part of a file of crates/golden, with the first of each kind of line."""
    lines = dict(golden(f"subghz/{name}"))[part]
    return dict(reversed(lines))


def capture(name: str) -> Pulses:
    """One that Momentum has."""
    return unpack(recorded("captures", name)["pulses"])


HEAD = "Filetype: Flipper SubGhz %s File\nVersion: 1\nFrequency: %d\nPreset: FuriHalSubGhzPresetOok650Async\n"


def saved(lines: str, hertz: int = HERTZ) -> bytes:
    return (HEAD % ("Key", hertz) + lines).encode()


def recording(pulses: Pulses, hertz: int = HERTZ) -> bytes:
    rows = [pulses[at : at + 512] for at in range(0, len(pulses), 512)]
    lines = "".join(f"RAW_Data: {' '.join(map(str, row))}\n" for row in rows)
    return (HEAD % ("RAW", hertz) + "Protocol: RAW\n" + lines).encode()


GATE = "Protocol: Princeton\nBit: 24\nKey: 00 00 00 00 00 12 34 56\nTE: 350\nGuard_time: 30\n"
# It is 0.3 s long, and the other one 15.
BELL = [500, -1000] * 200 + [100, -20_000]
LONG = [500, -500] * 15_000


def files() -> dict[str, bytes]:
    return {
        ".int/.region_data": REGION,
        "subghz/Code.sub": saved(json.loads(recorded("encode", "princeton")["file"])),
        "subghz/Bits.sub": saved(json.loads(recorded("binraw", "came_raw")["heard"])),
        "subghz/Bell.sub": recording(BELL),
        "subghz/Long.sub": recording(LONG),
        "subghz/Far.sub": saved(GATE, 315_000_000),
    }


# As upstream has it for Brazil: 433.05 to 434.79 MHz, with 10 dBm.
REGION = bytes.fromhex("0A 02 42 52 12 0E 08 90 A3 BF CE 01 10 F0 BC A9 CF 01 18 0A")


def make_card(path: Path, files: dict[str, bytes]) -> None:
    path.unlink(missing_ok=True)
    tool("truncate", "-s", "64M", path)
    tool("mkfs.vfat", "-F", "32", "-s", "1", path)
    folders = sorted({str(folder) for name in files for folder in Path(name).parents if str(folder) != "."})
    tool("mmd", "-i", path, *(f"::{folder}" for folder in folders))
    with tempfile.NamedTemporaryFile() as given:
        for name, content in files.items():
            Path(given.name).write_bytes(content)
            tool("mcopy", "-i", path, given.name, f"::{name}")


def off(got: Pulses, wanted: Pulses) -> str:
    """How far one is from the other."""
    got, wanted = without_ends(got), without_ends(wanted)
    if len(got) != len(wanted):
        return f"{len(got)} pulses, and not {len(wanted)}"
    return f"{max(map(abs, map(int.__sub__, got, wanted)), default=0)} us off"


def rounds_of(got: Pulses, round_: Pulses) -> int:
    """How often the round went out, whole and with nothing between two of them, or 0."""
    got = without_ends(got)
    count = round((sum(map(abs, got)) + 100_000) / sum(map(abs, round_)))
    return next((times for times in range(1, count + 2) if got == without_ends(round_ * times)), 0)


def princeton(key: int, pace: int) -> Pulses:
    """A round of it, by what Momentum has of this protocol: 24 bits, and thirty times the pace after them."""
    bits = [key >> at & 1 for at in reversed(range(24))]
    return [pulse for bit in bits for pulse in ([3 * pace, -pace] if bit else [pace, -3 * pace])] + [pace, -30 * pace]


class Area(Device):
    """The things that a person does with the area."""

    def begin(self) -> None:
        self.until("open", lambda screen: screen.name == "subghz" and len(screen.rows) > 5)
        self.pause(700)

    def on_the_air(self, pulses: Pulses, hertz: int = HERTZ) -> None:
        """Somebody else sends this now, once. It waits until that is over and the screen
        takes keys again, which it does not do as it changes by itself."""
        self.play(pulses, hertz)
        self.pause(sum(map(abs, pulses)) // 1000 + 500)

    def play(self, pulses: Pulses, hertz: int = HERTZ) -> None:
        self.give("subghz", "rx", f"@{hertz}," + ",".join(map(str, pulses)))

    @property
    def states(self) -> list[str]:
        return [line.split()[1] for line in self.of("states").splitlines()]

    @property
    def sendings(self) -> int:
        return self.states.count("TX")

    def sent(self) -> tuple[int, Pulses]:
        """Where the last sending was, and what it was."""
        where, *pulses = self.of("tx").split(",")
        return int(where.removeprefix("@")), [int(pulse) for pulse in pulses]

    def over(self) -> Screen:
        return self.until("over", lambda screen: screen.over == screen.begun)

    def is_at_rest(self, after: str) -> None:
        """The chip sleeps, its antenna is off, and it was used as it wants to be."""
        self.pause(50)
        self.check(f"{after}: the chip", self.states[-1], "SLEEP")
        self.check(f"{after}: the antenna", self.of("antenna"), "isolated")
        self.check(f"{after}: what the chip was asked wrongly", self.of("misuse"), "")

    def says(self, when: str, *sentences: str) -> None:
        screen = self.screen()
        found = [sentence for sentence in sentences if sentence in screen.words]
        self.check(f"{when}: the person reads", found, list(sentences))
        if found != list(sentences):
            print(screen.words)

    def file(self, name: str) -> str:
        """What is on the card there now."""
        call = ["mtype", "-i", str((self.device / "sd.img").resolve()), f"::{name}"]
        return subprocess.run(call, check=True, capture_output=True, text=True).stdout

    def recording(self, name: str) -> Pulses:
        return [int(pulse) for row in re.findall(r"^RAW_Data: (.*)$", self.file(name), re.M) for pulse in row.split()]

    @property
    def samples(self) -> int:
        """How many different samples the speaker plays, looked at a few times."""
        at, memory = self.screen().samples, Path(self.scratch.name) / "samples"
        seen: set[int] = set()
        for _ in range(5):
            self.ask(f'pmemsave {at} 1024 "{memory}"')
            seen |= set(struct.unpack("<512H", memory.read_bytes()))
        return len(seen)

    def on_pin_17(self, act: Callable[[], object]) -> tuple[int, int]:
        """How often the pin rose and fell meanwhile."""
        record = Path(self.scratch.name) / "header"
        self.ask(f"qom-set /machine header-record {record}")
        act()
        self.ask("qom-set /machine header-record off")
        head, text = record.read_text().split("$dumpvars")
        name = re.search(r"\$var wire 1 (\S+) PB14 ", head)[1]
        levels = ["0", *(line[0] for line in text.splitlines() if line[1:] == name and line[0] in "01")]
        turns = [level for before, level in zip(levels, levels[1:]) if level != before]
        return turns.count("1"), turns.count("0")

    def open_file(self, name: str) -> None:
        self.choose("Saved")
        self.pause(300)
        self.choose(name)
        self.pause(500)

    def change(self, row: str, value: str) -> None:
        """Turns this row until it has this value."""
        for _ in range(40):
            if self.screen().selected.startswith(row):
                break
            self.tap("down")
        for _ in range(16):
            if any(is_on and text.startswith(row) and now == value for is_on, text, now in self.screen().rows):
                return
            self.tap("ok" if value == "on" else "right")
        raise Failure(f"{row!r} is never {value!r}:\n{self.screen().words}")


DID_NOT_START = "The radio did not start"
HEARD = {
    "came_raw 1": "CAME 0216",
    "nice_flo_raw 1": "Nice FLO 14E4",
    "gate_tx_raw 1": "GateTX EDCD",
    "holtek_raw 1": "Holtek AABA",
    "somfy_telis_raw 1": "Somfy Telis",
    "princeton_raw 1": "Princeton 5703",
}


def listen(device: Area) -> None:
    """What is on the air is on the screen, as Momentum says it, and nobody sends."""
    begin_listening(device)
    device.check("the antenna while it listens", device.of("antenna"), "433")
    for name, says in HEARD.items():
        device.on_the_air(capture(name))
        device.pause(300)
        rows = [text for _, text, _ in device.screen().rows]
        device.check(name, next((text for text in rows if text.startswith(says)), rows)[: len(says)], says)
    device.tap("back")
    device.check("Back: how it ended", device.screen().ending, 2)
    device.is_at_rest("Back")
    device.check("how often it sent", device.sendings, 0)


def record(device: Area) -> None:
    """What was on the air is in the file, and goes out again as it was."""
    device.choose("Record")
    pulses = capture("princeton_raw 1")
    device.on_the_air(pulses)
    device.tap("ok")
    device.is_at_rest("OK")
    kept = device.recording("subghz/.draft.sub")
    device.check("the file", off(kept, pulses), "0 us off")
    device.says("OK", "Princeton 5703")
    while device.screen().selected != "Send":
        device.tap("down")
    device.check("how often it sent before OK", device.sendings, 0)
    device.tap("ok")
    device.over()
    where, sent = device.sent()
    device.check("where it sent it", where, HERTZ)
    device.check("what it sent", off(sent, kept), "0 us off")
    device.is_at_rest("sent")


def send(device: Area) -> None:
    """What is in a file goes out whole, after OK and not before, for as long as OK is held."""
    given = {
        "Code": unpack(recorded("encode", "princeton")["round"]),
        "Bits": unpack(recorded("binraw", "came_raw")["round"]),
        "Bell": BELL,
    }
    for name, round_ in given.items():
        before = device.sendings
        device.open_file(name)
        device.pause(1000)
        device.check(f"{name}: how often it sent before OK", device.sendings - before, 0)
        device.tap("ok")
        device.over()
        where, sent = device.sent()
        device.check(f"{name}: where it sent", where, HERTZ)
        once = rounds_of(sent, round_)
        device.check(f"{name}: whole, {once} times", once > 0, True)
        device.is_at_rest(name)
        device.pause(700)
        device.hold("ok", 3000)
        device.pause(500)
        device.over()
        held = rounds_of(device.sent()[1], round_)
        device.check(f"{name}: whole while OK is held, {held} times", held > once, True)
        device.check(f"{name}: how often it sent", device.sendings - before, 2)
        device.is_at_rest(name)
        go_home(device)

    before = device.sendings
    device.open_file("Far")
    device.tap("ok")
    device.says("Far", "Only listening here", "Not allowed in your region")
    device.check("Far: how often it sent", device.sendings - before, 0)
    device.is_at_rest("Far")


def sound(device: Area) -> None:
    """The speaker and pin 17 do what is on the air, both ways."""
    begin_listening(device)
    device.check("samples while it is off", device.samples, 1)
    device.tap("down")
    device.change("Sound", "on")
    device.choose("Settings")
    device.change("Pin 17", "on")
    device.tap("back")
    device.tap("back")
    pulses = capture("princeton_raw 1")
    marks = sum(pulse > 0 for pulse in pulses)
    heard = []

    def hear() -> None:
        device.play(pulses * 40)
        device.pause(50)
        heard.append(device.samples > 1)
        device.pause(40 * sum(map(abs, pulses)) // 1000 + 500)

    rose, _ = device.on_pin_17(hear)
    device.check("listening: the speaker plays", heard, [True])
    device.check("listening: how often pin 17 rose", rose, 40 * marks)
    device.tap("back")
    device.is_at_rest("Back")
    go_home(device)
    device.open_file("Code")
    heard.clear()

    def press() -> None:
        device.hold("ok", 10_000)
        device.pause(300)
        heard.append(device.samples > 1)
        device.pause(10_000)
        device.over()

    rose, fell = device.on_pin_17(press)
    sent = sum(pulse > 0 for pulse in device.sent()[1])
    device.check("sending: the speaker plays", heard, [True])
    device.check("sending: how often pin 17 rose and fell", (rose, fell), (sent, sent))
    device.is_at_rest("sent")


def repeater(device: Area) -> None:
    """It sends again what it hears, once somebody started it."""
    device.choose("Repeater")
    pulses = capture("princeton_raw 1")
    device.on_the_air(pulses)
    device.check("before OK: the chip never woke up", {"RX", "TX"} & set(device.states), set())
    device.tap("ok")
    device.pause(500)
    device.check("how often it sent before it heard one", device.sendings, 0)
    device.on_the_air(pulses)
    device.pause(1000)
    times = rounds_of(device.sent()[1], princeton(0x7C5703, 545))
    device.check(f"what it heard goes out whole, {times} times", times > 0, True)
    device.tap("back")
    device.is_at_rest("Back")
    device.says("Back", "Princeton 5703")


def find(device: Area) -> None:
    """The remote is close, and only its strength counts, so the antenna is off."""
    device.choose("Frequency")
    seen = set()
    for _ in range(5):
        device.on_the_air([500, -500] * 400)
        seen.add(device.of("antenna"))
    device.check("the antenna", seen, {"isolated"})
    megahertz = [float(line) for line in device.screen().lines if line.startswith("4")]
    # The air of the emulator is as loud in the whole band that a chip hears, so it is not exact.
    device.check(f"it found it, {megahertz}", [abs(it - HERTZ / 1e6) < 0.5 for it in megahertz], [True])
    device.tap("back")
    device.is_at_rest("Back")
    device.check("how often it sent", device.sendings, 0)


def begin_listening(device: Area) -> None:
    device.choose("Listen")


def begin_recording(device: Area) -> None:
    device.choose("Record")
    device.play([500, -500] * 4000)


def begin_sending(device: Area) -> None:
    device.open_file("Long")
    device.tap("ok")


def go_home(device: Area) -> None:
    """To its first row."""
    for _ in range(6):
        if device.screen().name == "subghz":
            while device.screen().selected != "Listen":
                device.tap("up")
            return
        device.tap("back")
    raise Failure(device.screen().words)


WORK = {"listening": begin_listening, "recording": begin_recording, "sending": begin_sending}


def stop(device: Area) -> None:
    """Back, a job that is dropped and somebody else who takes the hardware end it at once."""
    for doing, begin in WORK.items():
        for who in ("Back", "a drop", "a rival"):
            begin(device)
            device.pause(200)
            before = device.screen()
            device.check(f"{doing}, {who}: it goes on", before.begun - before.over, 1)
            if who == "Back":
                device.hold("back", 60)
            else:
                device.ask(f"qom-set /machine header {'PA4' if who == 'a drop' else 'PB3'}=1")
            screen = device.until("stopped", lambda screen: screen.over > before.over)
            took = screen.waited if who == "a rival" else screen.rest
            device.check(f"{doing}, {who}: it took {took} us", took < 5000, True)
            device.is_at_rest(f"{doing}, {who}")
            if who != "Back":
                begun = DID_NOT_START if who == "a drop" else "The radio is busy"
                why = ["Something else uses it"] if who == "a rival" else []
                device.says(f"{doing}, {who}", "Not sent" if doing == "sending" else begun, *why)
            device.ask("qom-set /machine header PA4=0")
            device.ask("qom-set /machine header PB3=0")
            device.pause(100)
            go_home(device)


def trouble(device: Area) -> None:
    """What goes wrong in the radio gets to the person in words, and is over when its cause is."""
    for fault in ("absent", "no-lock", "mute"):
        device.give("subghz", "fault", fault)
        for doing, begin in WORK.items():
            begin(device)
            device.pause(400)
            device.over()
            if doing != "sending":
                device.says(f"{fault}, {doing}", DID_NOT_START, "Turn it off and on")
            elif fault != "mute":
                device.says(f"{fault}, {doing}", "Not sent", DID_NOT_START)
            else:
                device.says(f"{fault}, {doing}", "Not sent")
            device.check(f"{fault}, {doing}: the antenna", device.of("antenna"), "isolated")
            go_home(device)
        device.give("subghz", "fault", "none")
    device.check("how often it sent", device.sendings, 0)
    device.give("subghz", "fault", "stuck")
    begin_listening(device)
    device.on_the_air(capture("came_raw 1"))
    device.tap("back")
    device.check("one that does not stop: the antenna", device.of("antenna"), "isolated")
    device.check("one that does not stop: the chip", device.states[-1] in ("SLEEP", "IDLE"), True)
    device.give("subghz", "fault", "none")
    go_home(device)
    begin_listening(device)
    device.on_the_air(capture("princeton_raw 1"))
    device.says("after all of it", "Princeton 5703")
    device.tap("back")
    device.is_at_rest("after all of it")


def card(device: Area) -> None:
    """Somebody takes the card out of a recording, and out of what is sent."""
    for doing in ("recording", "sending"):
        WORK[doing](device)
        device.pause(500)
        device.ask("qom-set /machine sd-card off")
        device.over()
        device.pause(500)
        device.says(f"{doing}: without a card", "SD card taken out", "Put it back to go on")
        device.is_at_rest(doing)
        device.ask("qom-set /machine sd-card on")
        device.pause(3000)
        device.says(f"{doing}: with it again", "Recorded" if doing == "recording" else "Press OK")
        go_home(device)


def modulation(device: Area) -> None:
    """The person has one of their own, and one that the chip cannot use for signals."""
    begin_listening(device)
    device.tap("down")
    device.change("Modulation", "Wide")
    device.tap("back")
    device.on_the_air(capture("princeton_raw 1"))
    device.says("Wide", "Princeton 5703")
    device.check("Wide: how the chip listens", re.search(r"bw=\d+", device.of("radio"))[0], "bw=812500")
    device.tap("back")
    device.choose("Options")
    device.change("Modulation", "Packets")
    device.tap("back")
    device.choose("Listen more")
    device.pause(300)
    device.says("Packets", "Its modulation is not right", "Choose another in Options")
    device.is_at_rest("Packets")


def time_up(device: Area) -> None:
    """Where the region wants it to be silent for most of the time, it stops when that is up, and says for how long."""
    begin_sending(device)
    for _ in range(8):
        device.over()
        if device.screen().name == "subghz.refused":
            break
        device.tap("ok")
    device.says("time up", "Time is up", "Limit of your region: wait ")
    sent = device.sendings
    device.is_at_rest("time up")
    go_home(device)
    device.open_file("Code")
    device.tap("ok")
    device.says("another one", "Time is up", "Limit of your region: wait ")
    device.check("how often it sent after that", device.sendings - sent, 0)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("parts", nargs="*", metavar="PART", choices=[[], *PARTS], help=", ".join(PARTS))
    given = parser.parse_args()
    is_right = True
    for name in given.parts or PARTS:
        print(name, flush=True)
        part = PARTS[name]
        with tempfile.TemporaryDirectory(prefix="subghz-jobs-") as folder:
            card = Path(folder) / "card.img"
            make_card(card, files() | MORE.get(name, {}))
            try:
                with Area(given.firmware.absolute(), given.emulator.absolute(), card=card) as device:
                    device.begin()
                    part(device)
                    is_right &= device.is_right
            except Failure as failure:
                print(f"  BAD {failure}", flush=True)
                is_right = False
            except NoEmulator as trouble:
                print(trouble, file=sys.stderr)
                return 4
    return 0 if is_right else 1


PRESET = """Custom_preset_name: %s
Custom_preset_module: CC1101
Custom_preset_data: 02 0D 03 07 08 %s 0B 06 14 00 13 00 12 30 11 32 10 07 18 18 19 18 1D 91 1C 00 1B 07 20 FB 22 11 \
21 B6 00 00 00 C0 00 00 00 00 00 00
"""
# The other one is for packets, which do not come out of the data pin.
PRESETS = "Filetype: Flipper SubGhz Setting File\nVersion: 1\n" + PRESET % ("Wide", "32") + PRESET % ("Packets", "05")
# The same band, for one hundredth of the time.
SILENT = bytes.fromhex("0A 02 42 52 12 10 08 90 A3 BF CE 01 10 F0 BC A9 CF 01 18 0A 20 01")
# What the card has beside `files`.
MORE = {
    "modulation": {"subghz/assets/setting_user": PRESETS.encode()},
    "time-up": {".int/.region_data": SILENT},
}
PARTS = {
    "listen": listen,
    "record": record,
    "send": send,
    "sound": sound,
    "repeater": repeater,
    "find": find,
    "stop": stop,
    "trouble": trouble,
    "card": card,
    "modulation": modulation,
    "time-up": time_up,
}

if __name__ == "__main__":
    sys.exit(main())
