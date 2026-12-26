#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Uses the remotes of the device in the emulator as a person does, with firmware/examples/infrared_test.rs: its keys are
pressed, a remote points at it, and what its light says is put together from what DMA wrote to the timer.

    cargo firmware --example infrared_test
    cargo libraries
    run.py [--everything] target/thumbv7em-none-eabihf/release/examples/infrared_test EMULATOR target/card [PART...]

EMULATOR is a folder that scripts/emulator/setup.sh made, and target/card is what `cargo libraries` laid out. With
--everything each signal of each library goes out, which takes an hour, and without it those of one button of each.

What goes in are captures that Momentum's own tests have, and what comes out of them has to be what Momentum says, both
from crates/golden. A code of a library has to be what the encoder of the emulator makes of it, and a recording what the
file says. It needs mtools and dosfstools. It ends with 0 when all was right, 1 when it was not, and 4 when the emulator
did not run.
"""

import argparse
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "signals-test"))
from run import BEATS, Pulses, Signals, Stuck, golden, joined, made, unpack, with_highest_bit, without_ends
from trial import PATIENCE, NoEmulator

MARK = b"oxi infrared 01\0"
WORDS = ("millis", "pictures", "began", "over", "ending", "restless", "left_on", "asked", "rested", "has_other",
         "has_power", "future", "stack_left", "is_written", "length")
TEXT = 1024
DONE, STOPPED, FAILED, DROPPED = 1, 2, 3, 4
LEFT_ON = "a channel of DMA", "timer 1", "timer 2", "the light inside", "pin 2"

KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "ok": "ret", "back": "backspace"}
AT_ONCE = 60
"""Milliseconds in which a job that nobody wants any more is over and at rest. A picture takes some of them."""

SETTLE = 350
"""Milliseconds in which keys do nothing, after a screen came by itself, and a few more."""

MODULE = "PA7"
"""Pin 2. A module pulls it down."""
WANTS_THE_PIN, DROPS, TOO_MUCH, BUSY = "PC3", "PB2", "PB3", "PA4"
"""What the example makes happen while one of these is high."""
CARRIER_ON = {"inside": (3, 1 << 10), "module": (1, 1 << 2)}
"""The channel of the timer, and the bit of CCER that lets it out."""

MISSING = "monitor"
"""The library that is not on the card."""
ROWS = {"tv": "TV", "projectors": "Projector", "audio": "Sound", "ac": "Air cond.", "leds": "LED lights", "fans": "Fan",
        "bluray_dvd": "Blu-ray", "digital_sign": "Sign"}


class Code(NamedTuple):
    protocol: str
    address: int
    command: int

    @classmethod
    def of(cls, message: str) -> "Code":
        """As crates/golden says it, and maybe that it is held."""
        protocol, address, command, *_ = message.split()
        return cls(protocol, int(address, 16), int(command, 16))

    def __str__(self) -> str:
        return f"{self.protocol} 0x{self.address:X} 0x{self.command:X}"


class Row(NamedTuple):
    is_selected: bool
    text: str
    value: str


class Report:
    def __init__(self, memory: bytes):
        words = struct.unpack_from(f"<{len(WORDS)}I", memory)
        self.words = dict(zip(WORDS, words, strict=True))
        at = 4 * len(WORDS)
        (is_begun,) = struct.unpack_from("<I", memory, at + TEXT)
        self.is_whole = is_begun == self.is_written
        text = memory[at : at + self.length].decode(errors="replace")
        self.name, self.title, *self.lines = [*text.splitlines(), "", ""] if self.is_whole else ["", ""]
        self.lines = [line for line in self.lines if line]
        self.rows = [Row(line[0] == ">", *line[1:].split("|", 1)) for line in self.lines if line[0] in "> "]

    def __getattr__(self, name: str) -> int:
        return self.words[name]

    @property
    def selected(self) -> int:
        return next((at for at, row in enumerate(self.rows) if row.is_selected), 0)

    @property
    def done_rows(self) -> int:
        return sum(row.value == "chosen" for row in self.rows)

    def says(self, words: str) -> bool:
        return any(words in line for line in (self.title, *self.lines))

    def __str__(self) -> str:
        return " / ".join((self.name, self.title, *self.lines))


class Play(NamedTuple):
    """What went out from the moment that the light began until it rested."""

    lamp: str
    wave: int
    """In beats of the clock."""
    pulses: Pulses


class Remote(Signals):
    """The device, and whoever has it in the hand."""

    MARK, REPORT = MARK, Report

    def __init__(self, firmware: Path, emulator: Path, card: Path | None):
        # The monitor puts one key after the other. This one has them down together.
        self.folder = tempfile.TemporaryDirectory(prefix="keys-")
        self.socket = Path(self.folder.name) / "keys"
        self.keys: socket.socket | None = None
        super().__init__(firmware, emulator, card=card, parts=("-qmp", f"unix:{self.socket},server=on,wait=off"))
        self.card = card
        self.asked_at = 0

    def __exit__(self, *how: object) -> None:
        if self.keys:
            self.keys.close()
        super().__exit__(*how)
        self.folder.cleanup()

    def until(self, is_so: Callable[[Report], bool], what: str) -> Report:
        """Only of what the device has written down whole."""
        try:
            return super().until(lambda report: report.is_whole and is_so(report), what)
        except Stuck as stuck:
            now = self.after(self.MARK)
            raise Stuck(f"{stuck}, and this is there: {now and Report(now)}") from None

    # -------------------------------------------------------------------- keys

    def command(self, what: str, **given: object) -> None:
        assert self.keys
        self.keys.sendall(json.dumps({"execute": what, "arguments": given}).encode() + b"\n")
        answer = b""
        # What it tells by itself comes between.
        while not any(line.startswith((b'{"return"', b'{"error"')) for line in answer.splitlines()):
            if not (more := self.keys.recv(4096)):
                raise NoEmulator("the emulator is gone")
            answer += more
        if b'"error"' in answer:
            raise NoEmulator(answer.decode())

    def key(self, key: str, is_down: bool) -> None:
        if not self.keys:
            self.keys = socket.socket(socket.AF_UNIX)
            self.keys.settimeout(PATIENCE)
            self.keys.connect(str(self.socket))
            self.keys.recv(4096)
            self.command("qmp_capabilities")
        event = {"down": is_down, "key": {"type": "qcode", "data": KEYS[key]}}
        self.command("input-send-event", events=[{"type": "key", "data": event}])

    @contextmanager
    def held(self, key: str) -> Iterator[None]:
        self.key(key, True)
        yield
        self.key(key, False)

    def press(self, *keys: str, millis: int = 60) -> Report:
        """The monitor lets go of it by the time of the device, which goes on while this reads what it says."""
        for key in keys:
            self.ask(f"sendkey {KEYS[key]} {millis}")
            self.rest(millis + 100)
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
        for _ in range(abs(wanted - now.selected)):
            self.press("down" if wanted > now.selected else "up")
        if (row := self.report().rows[wanted]) != Row(True, words, row.value):
            raise Stuck(f"{words} is not selected: {self.report()}")
        return self.press("ok")

    def go_home(self) -> None:
        for _ in range(12):
            if self.report().name.startswith("home"):
                return
            self.press("back")
        raise Stuck(f"Back does not lead home: {self.report()}")

    def go_to(self, *rows: str) -> Report:
        """From the first screen, by these rows of the area."""
        self.go_home()
        while self.report().name != "home.favorites":
            self.press("right")
        self.choose("Infrared")
        self.comes("infrared")
        self.ends()
        for row in rows:
            self.choose(row)
        return self.report()

    # --------------------------------------------------------------- what is so

    def expect(self, what: str, is_right: bool, more: object = "") -> None:
        self.tell(what, is_right, str(more))

    def plays(self) -> list[Play]:
        """What went on the air since this was asked last."""
        starts, self.trace_starts = self.trace_starts, self.trace.stat().st_size
        ends = self.trace_starts
        self.trace_starts = starts
        turns = self.turns(1)
        self.trace_starts = ends
        found, now, was_on = [], None, False
        for turn in turns:
            if turn.what == "u":
                # The first one was put there by hand, before the timer ran.
                if turn.is_on:
                    found[-1].append(turn)
                now = turn
            elif turn.is_on and not was_on and now:
                found.append([now])
            was_on = turn.is_on
        return [self.play_of(play) for play in found]

    @staticmethod
    def play_of(turns: list) -> Play:
        lit = [turn for turn in turns if turn.ccer & (CARRIER_ON["inside"][1] | CARRIER_ON["module"][1])]
        lamp = "module" if lit and lit[0].ccer & CARRIER_ON["module"][1] else "inside"
        channel, bit = CARRIER_ON[lamp]
        assert all(not turn.ccer & ~bit & CARRIER_ON["inside"][1] for turn in turns if lamp == "module"), "both are lit"
        waves = {turn.wave for turn in turns if turn.carrier(channel) > 0}
        return Play(lamp, max(waves, default=0), joined([turn.carrier(channel) for turn in turns]))

    def is_quiet(self, what: str) -> None:
        self.expect(f"nothing is on the air {what}", not (plays := self.plays()), plays and f"{len(plays)} signals")

    def one_play(self, what: str) -> Play | None:
        plays = self.plays()
        if len(plays) != 1:
            self.expect(what, False, f"{len(plays)} signals went out: {self.report()}")
            return None
        return plays[0]

    def judge_play(self, what: str, play: Play | None, *ways: Pulses, frequency: int = 38_000) -> None:
        """All that went out has to be one of these, in microseconds. The device rounds each edge to a wave of the carrier,
        and counts from the silence that it begins with, which has to be there."""
        if play is None:
            return
        wave = (BEATS * 1_000_000 + frequency // 2) // frequency
        played = play.pulses[: len(play.pulses) - (play.pulses[-1] < 0)]
        most = wave / BEATS / 2 + 0.1
        off = min(off_by(played, way) if way[0] < 0 else off_by(played[1:], way) / 2 for way in ways)
        millis = sum(map(abs, played)) / BEATS / 1000
        self.expect(what, played[0] < 0 and play.wave == wave and off <= most,
                    f"{len(played)} pulses in {millis:.0f} ms, {wave} beats for each wave, off by {off:.1f} us of {most:.1f}")

    def judge_held(self, play: Play | None, code: Code, least: int, most: int) -> None:
        """A key that was down for a time between these: the code, and what says that it is held, as Momentum does it."""
        if play is None:
            return
        fields = next(fields for name, fields in golden("infrared/encode") if name == str(code))
        more = [unpack(text) for key, text in fields if key == "held"]
        ways = []
        # The next press of some protocols has a bit turned over, and each press begins as either.
        for frame in (unpack(text) for key, text in fields if key != "held"):
            way, last = joined(frame), frame
            count = 1
            while len(way) < len(play.pulses) - 1:
                last = more[min(count, len(more)) - 1] if more else frame
                way, count = joined(way + last), count + 1
            ways.append(way[: len(way) - (way[-1] < 0)])
        self.judge_play(f"{code}, and all of it {count} times", play, *ways, frequency=frequency_of(code))
        ends = sum(map(abs, ways[0])) / 1000
        began = ends - sum(map(abs, last)) / 1000
        self.expect("it goes on while the key is down, and no longer", ends >= least and began <= most + AT_ONCE,
                    f"down for {least} to {most} ms, and the last one is from {began:.0f} to {ends:.0f} ms")

    def is_over_at_once(self, what: str, how: int) -> Report:
        now = self.ends()
        after = now.rested - now.asked
        self.expect(f"{what} ends it at once", now.ending == how and 0 <= after <= AT_ONCE,
                    f"ended as {now.ending} after {after} ms")
        return now

    def wire(self, pin: str, is_high: bool | None) -> None:
        answer = self.ask(f"qom-set /machine header {pin}={'z' if is_high is None else int(is_high)}").strip()
        assert not answer, answer

    @contextmanager
    def pulse(self, pin: str) -> Iterator[None]:
        self.wire(pin, True)
        self.rest(3)
        yield
        self.wire(pin, False)
        self.rest(3)

    def hear(self, pulses: Pulses, millis: int = 300) -> Report:
        """A remote points at it. The emulator takes no more than 4096 at once."""
        self.give("ir", "rx", ",".join(str(abs(pulse)) for pulse in pulses))
        self.meanwhile(lambda: not self.look_at("ir", "rx"), "the end of a signal")
        return self.rest(millis)

    def file(self, name: str) -> str:
        """What is on the card by now."""
        # The buffers of the emulator are its own until it writes them.
        self.ask("commit all")
        call = ["mcopy", "-n", "-i", str(self.card), f"::infrared/{name}", "-"]
        return subprocess.run(call, capture_output=True, check=True).stdout.decode()

    # -------------------------------------------------------------------- parts

    def learn_a_panel(self) -> None:
        """All the keys of a remote of Sony, one after the other as Momentum's own test has them."""
        fields = next(fields for name, fields in golden("infrared/decode") if name == "test_sirc decoder_input1")
        pulses = unpack(dict(fields)["pulses"])
        codes = list(dict.fromkeys(Code.of(value) for key, value in fields if key == "message"))
        self.go_to("Learn", "TV")
        self.comes("infrared.learn")
        for piece in pieces(without_ends(pulses)):
            self.hear(piece)
        now = self.rest(300)
        self.expect(f"a panel of {len(codes)} buttons is heard in one go", now.name == "infrared.learn", now)
        self.is_quiet("while it listens")
        self.press("back")
        self.comes("infrared.learned", f"{len(codes)} buttons")
        self.is_over_at_once("Back", STOPPED)
        self.save_as("TV Living room", codes)

    def save_as(self, name: str, codes: list[Code]) -> None:
        self.choose("Save")
        self.comes("infrared.name")
        self.choose(name)
        self.comes("infrared.remote", name)
        self.ends()
        saved = [code_of(signal) for signal in self.signals_of(self.file(f"{name}.ir"))]
        self.expect("the file has what was heard", saved == codes, f"{len(saved)} codes" if saved == codes else saved)
        self.is_quiet("before a key is pressed")

    def signals_of(self, text: str) -> list[dict[str, str]]:
        import fe_ir

        file = Path(self.scratch.name) / "signals.ir"
        file.write_text(text)
        return fe_ir.signals(str(file))

    def try_and_send(self) -> None:
        """What was just learned is tried before it is kept, and sent for as long as a key is down."""
        self.go_to("Learn", "TV")
        self.comes("infrared.learn")
        *captures, (last, code) = [*captures_of("Kaseikyo")[:3], *captures_of("NEC")[:1]]
        codes = [code for _, code in captures]
        # The second and the third come while the ones before them are written to the card.
        self.hear([part for pulses, _ in captures for part in (*pulses, -200_000)][:-1])
        now = self.report()
        self.expect(f"{len(codes)} buttons in one second are heard", now.done_rows == len(codes), now)
        self.is_quiet("while it listens")
        self.press("up")
        start = self.report()
        with self.held("ok"):
            self.rest(700)
        # The job that listened is over, and the one that sends.
        self.until(lambda now: now.over >= start.over + 2, "the end of the signal")
        self.judge_code("it is tried", self.one_play("it is tried"), codes[2])
        # Then it listens again.
        self.press("down")
        now = self.hear(last)
        self.expect("and then it listens again", now.done_rows == 4, now)
        codes.append(code)
        self.press("back")
        self.comes("infrared.learned", "4 buttons")
        self.save_as("TV Bedroom", codes)

    def judge_code(self, what: str, play: Play | None, code: Code) -> None:
        """Its first frame, by the encoder of the emulator, which is not ours."""
        if play:
            ways = frames_of(code)
            frame = play._replace(pulses=play.pulses[: len(ways[0]) + 1])
            self.judge_play(f"{what}: {code}", frame, *ways, frequency=frequency_of(code))

    def send_while_held(self) -> None:
        """Each of these has a frame of its own and another way to say that it is held."""
        self.go_to("Saved ones")
        self.comes("files.pick")
        self.choose("Held.ir")
        self.comes("infrared.remote.keys")
        self.ends()
        self.is_quiet("before a key is pressed")
        for at, code in enumerate(HELD):
            if at:
                self.press("down")
            now = self.report()
            self.expect(f"the row of {code.protocol}", now.rows[now.selected].text == code.protocol, now.rows[now.selected])
            with self.held("ok"):
                start = self.report().millis
                least = self.rest(500).millis - start
            most = self.report().millis - start
            self.ends()
            self.judge_held(self.one_play(str(code)), code, least, most)
        # A tap says it as often as the protocol wants, and a recording once.
        self.press("down")
        self.press("ok")
        self.ends()
        self.judge_play("a recording goes out as it is", self.one_play("a recording"), RECORDED)
        self.expect("all is at rest", not self.report().restless, left_on(self.report()))

    PARTS: dict[str, Callable[["Remote"], None]] = {
        "learn-a-panel": learn_a_panel,
        "try-and-send": try_and_send,
        "send-while-held": send_while_held,
    }

    def try_all(self, parts: list[str]) -> None:
        self.until(lambda report: report.name.startswith("home"), "the first screen")
        self.trace_starts = 0
        self.rest(1500)
        for name, part in self.PARTS.items():
            if not parts or name in parts:
                print(name, flush=True)
                part(self)
                self.go_home()
                self.ends()
                now = self.report()
                self.expect("all is at rest after it", not now.restless and not now.has_power, left_on(now))
        self.check()
        now = self.report()
        print(f"      the largest future has {now.future} bytes, and {now.stack_left} bytes of the stack were never used")


HELD = [Code("NEC", 0x0, 0x4D), Code("Samsung32", 0xE, 0xC), Code("SIRC", 0x10, 0x12), Code("RC5", 0x0, 0x0),
        Code("RC6", 0x0, 0x0), Code("Kaseikyo", 0x0, 0x0), Code("RCA", 0x0, 0x0), Code("Pioneer", 0x0, 0x0)]
RECORDED = without_ends(made(301, 300, 900))


def captures_of(protocol: str) -> list[tuple[Pulses, Code]]:
    """Of one button each, and each of another one."""
    found: dict[Code, Pulses] = {}
    for _, fields in golden("infrared/decode"):
        codes = {Code.of(value) for key, value in fields if key == "message"}
        if len(codes) == 1 and (code := codes.pop()).protocol == protocol:
            found.setdefault(code, without_ends(unpack(dict(fields)["pulses"])))
    # Some go on with the first half of another press, which is a button of its own, that nobody knows.
    return [(pulses, code) for code, pulses in found.items() if len(pulses) <= 4096 and min(pulses) > -200_000]


def frequency_of(code: Code) -> int:
    return {"RC5": 36_000, "RC6": 36_000, "SIRC": 40_000, "Pioneer": 40_000}.get(code.protocol.rstrip("X120"), 38_000)


def frames_of(code: Code) -> list[Pulses]:
    """What says it once, with the bit that some protocols turn over from one press to the next, and without."""
    import fe_ir

    ways = [fe_ir.frame(*code, toggle=toggle) for toggle in (0, 1)]
    return [without_ends([length if level else -length for level, length in way]) for way in ways]


def off_by(played: Pulses, wanted: Pulses) -> float:
    """How far an edge is off at most, in microseconds, or without an end when it is something else. What was played is in
    beats."""
    if len(played) != len(wanted) or any((one > 0) != (other > 0) for one, other in zip(played, wanted)):
        return float("inf")
    here = there = worst = 0.0
    for one, other in zip(played, wanted):
        here, there = here + abs(one) / BEATS, there + abs(other)
        worst = max(worst, abs(here - there))
    return worst


def left_on(report: Report) -> str:
    names = [name for at, name in enumerate(LEFT_ON) if report.left_on >> at & 1]
    return f"{report.restless} jobs left something on, the last one {', '.join(names)}" if names else ""


def pieces(pulses: Pulses) -> list[Pulses]:
    """Cut in long silences, with no more than the emulator takes at once."""
    found: list[Pulses] = [[]]
    for pulse in pulses:
        if pulse < -20_000 and len(found[-1]) > 2000:
            found.append([])
        else:
            found[-1].append(pulse)
    return found


def code_of(signal: dict[str, str]) -> Code:
    def number(text: str) -> int:
        return int.from_bytes(bytes.fromhex(text), "little")

    code = Code(signal["protocol"], number(signal["address"]), number(signal["command"]))
    return Code.of(with_highest_bit(str(code)))


def written(signals: list[tuple[str, Code | Pulses]]) -> str:
    def four(number: int) -> str:
        return number.to_bytes(4, "little").hex(" ").upper()

    text = "Filetype: IR signals file\nVersion: 1\n"
    for name, signal in signals:
        text += f"# \nname: {name}\n"
        if isinstance(signal, Code):
            text += f"type: parsed\nprotocol: {signal.protocol}\naddress: {four(signal.address)}\ncommand: {four(signal.command)}\n"
        else:
            data = " ".join(str(abs(pulse)) for pulse in signal)
            text += f"type: raw\nfrequency: 38000\nduty_cycle: 0.330000\ndata: {data}\n"
    return text


def make_card(path: Path, laid_out: Path) -> None:
    """What `cargo libraries` made but one of them, and the remotes of this trial."""
    folder = path.parent / "infrared"
    shutil.copytree(laid_out / "infrared", folder)
    for file in (folder / "assets").glob(f"{MISSING}.ir*"):
        file.unlink()
    held: list[tuple[str, Code | Pulses]] = [(code.protocol, code) for code in HELD]
    (folder / "Held.ir").write_text(written([*held, ("Recorded", RECORDED)]))
    home = path.parent / "oxiflipper"
    home.mkdir()
    (home / "home.txt").write_text("Filetype: Oxiflipper Home\nVersion: 1\nFavorite: place infrared\n")
    for call in (
        ["truncate", "-s", "64M", path],
        ["mkfs.vfat", "-F", "32", "-s", "1", path],
        ["mcopy", "-s", "-i", path, folder, home, "::"],
    ):
        subprocess.run([str(part) for part in call], check=True, capture_output=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--everything", action="store_true")
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("card", type=Path)
    parser.add_argument("parts", nargs="*", metavar="PART", choices=[[], *Remote.PARTS], help=", ".join(Remote.PARTS))
    given = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="infrared-test-") as folder:
        os.environ["OXIFLIPPER_TIMER_TRACE"] = str(Path(folder) / "trace")
        card = Path(folder) / "sd.img"
        make_card(card, given.card)
        trial = None
        try:
            with Remote(given.firmware.resolve(), given.emulator.resolve(), card) as trial:
                trial.try_all(given.parts)
                return 0 if trial.right else 1
        except Stuck as stuck:
            print(stuck, file=sys.stderr)
            return 1
        except NoEmulator as trouble:
            print(trouble, file=sys.stderr)
            return 4


if __name__ == "__main__":
    sys.exit(main())
