#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Uses the remotes of the device in the emulator as a person does, with firmware/examples/infrared_test.rs: its keys are
pressed, a remote points at it, and what its light says is put together from what DMA wrote to the timer.

    OXIFLIPPER_NO_STORE=1 CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo firmware --example infrared_test
    cargo libraries
    run.py target/thumbv7em-none-eabihf/release/examples/infrared_test EMULATOR target/card [PART...]

EMULATOR is a folder that scripts/emulator/setup.sh made, and target/card is what `cargo libraries` laid out. Each signal
of each library goes out, which is what takes the most time.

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
from collections.abc import Callable, Iterator, Sequence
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
VOLUME = {"Volume +": "Vol_up", "Volume −": "Vol_dn", "Mute": "Mute"}
LIBRARIES = {
    "tv": ("TV", {"Power": "Power", **VOLUME, "CH +": "Ch_next", "CH −": "Ch_prev"}),
    "projectors": ("Projector", {"Power": "Power", **VOLUME, "Play": "Play", "Pause": "Pause"}),
    "audio": ("Sound", {"Power": "Power", **VOLUME, "Play": "Play", "Pause": "Pause", "Next": "Next", "Previous": "Prev"}),
    "ac": ("Air cond.", {"Turn off": "Off", "Coldest": "Cool_hi", "Cool 23°": "Cool_lo", "Hottest": "Heat_hi",
                         "Heat 23°": "Heat_lo", "Dry": "Dh"}),
    "leds": ("LED lights", {"Turn on": "Power_on", "Turn off": "Power_off", "Light +": "Brightness_up",
                            "Light −": "Brightness_dn", "Red": "Red", "Green": "Green", "Blue": "Blue", "White": "White"}),
    "fans": ("Fan", {"Power": "Power", "Speed +": "Speed_up", "Speed −": "Speed_dn", "Swing": "Rotate", "Mode": "Mode",
                     "Timer": "Timer"}),
    "bluray_dvd": ("Blu-ray", {"Power": "Power", "OK": "Ok", "Play": "Play", "Pause": "Pause", "Forward": "Fast_fo",
                               "Rewind": "Fast_ba", "Eject": "Eject", "Subtitles": "Subtitle"}),
    "digital_sign": ("Sign", {"Power": "POWER", "Play": "PLAY", "Stop": "STOP", "Input": "SOURCE"}),
}
"""What the screen calls each library and each of its buttons, and what the files do."""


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

    @property
    def said_length(self) -> int:
        return 0

    def said(self, _: int) -> str:
        """It keeps no list of what it said: this is what the screen says."""
        return str(self)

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

    def __init__(self, firmware: Path, emulator: Path, card: Path | None, laid_out: Path):
        # The monitor puts one key after the other. This one has them down together.
        self.folder = tempfile.TemporaryDirectory(prefix="keys-")
        self.socket = Path(self.folder.name) / "keys"
        self.keys: socket.socket | None = None
        super().__init__(firmware, emulator, card=card, parts=("-qmp", f"unix:{self.socket},server=on,wait=off"))
        self.card = card
        self.libraries = laid_out / "infrared/assets"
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

    def open(self, remote: str) -> Report:
        """All the buttons of a remote, with the first one selected."""
        self.go_to("Saved")
        self.comes("files.pick")
        self.choose(remote)
        now = self.until(lambda report: report.name.startswith("infrared.remote"), f"the remote {remote}")
        self.ends()
        self.rest(SETTLE)
        if now.name == "infrared.remote":
            # The arrows are keys of this one, and OK leads to all of them.
            self.press("ok")
        # A second OK right after that one would not send.
        return self.rest(SETTLE)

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

    def is_told(self, what: str, words: str) -> None:
        now = self.report()
        end = now.millis + 1500
        while not now.says(words) and now.millis < end:
            now = self.report()
        self.expect(f"{what} is told", now.says(words), now if not now.says(words) else words)

    def is_quiet(self, what: str) -> None:
        self.expect(f"nothing is on the air {what}", not (plays := self.plays()), plays and f"{len(plays)} signals")

    def one_play(self, what: str) -> Play | None:
        plays = self.plays()
        if len(plays) != 1:
            self.expect(what, False, f"{len(plays)} signals went out: {self.report()}")
            return None
        return plays[0]

    def judge_play(self, what: str, play: Play | None, *ways: Pulses, frequency: int = 38_000, lamp: str = "inside") -> None:
        """All that went out has to be one of these."""
        if play is not None:
            fault = wrong(play, ways, frequency, lamp)
            self.expect(what, not fault, fault or f"{len(play.pulses)} pulses")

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

    def is_over_at_once(self, what: str, how: int, millis: int = 0) -> Report:
        """After so many milliseconds in which no task had its turn, or in which a code goes out to its end."""
        now = self.ends()
        after = now.rested - now.asked
        self.expect(f"{what} ends it at once", now.ending == how and 0 <= after <= millis + AT_ONCE,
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
        self.touch_until(lambda: not self.look_at("ir", "rx"), "the end of a signal")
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
        self.has_all("Living room TV", codes)

    def has_all(self, name: str, codes: list[Code]) -> None:
        saved = [code_of(signal) for signal in self.save_as(name)]
        self.expect("the file has what was heard", saved == codes, f"{len(saved)} codes" if saved == codes else saved)

    def save_as(self, name: str) -> list[dict[str, str]]:
        self.choose("Save")
        self.comes("infrared.name")
        self.choose(name)
        self.comes("infrared.remote", name)
        self.ends()
        self.is_quiet("before a key is pressed")
        return self.signals_of(self.file(f"{name}.ir"))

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
        self.has_all("Bedroom TV", codes)

    def judge_code(self, what: str, play: Play | None, code: Code, lamp: str = "inside") -> None:
        """Its first frame, by the encoder of the emulator, which is not ours."""
        if play:
            ways = frames_of(code)
            frame = play._replace(pulses=play.pulses[: len(ways[0]) + 1])
            self.judge_play(f"{what}: {code}", frame, *ways, frequency=frequency_of(code), lamp=lamp)

    def send_while_held(self) -> None:
        """Each of these has a frame of its own and another way to say that it is held."""
        self.open("Held.ir")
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

    def learn_anything(self) -> None:
        """One button of each protocol and two that no protocol knows, by the name that the device gives them."""
        self.go_to("Learn", "Any remote")
        self.comes("infrared.learn")
        codes, words = [], self.words_of_libraries()
        for protocol in PROTOCOLS:
            pulses, code = captures_of(protocol)[0]
            code = Code.of(with_highest_bit(str(code)))
            codes.append(code)
            self.hear(pulses)
            now = self.comes("infrared.key.name")
            # It says which button that is, when a library has the same code.
            says = words.get(code, {f"{protocol} {code.command:02X}"})
            self.expect(f"it says that {code} was heard", now.rows[0].text in says, now.rows[0].text)
            self.press("ok")
            self.comes("infrared.learn")
        recordings = [ways[0] for ways, _ in map(said_by, self.recordings())]
        long, short = max(recordings, key=len), min(recordings, key=len)
        for pulses in (short, long):
            self.hear(pulses)
            self.comes("infrared.key.name")
            self.press("ok")
            self.comes("infrared.learn")
        self.hear(joined(long + [-100_000] + long + [-100_000] + long))
        self.is_told("one that is too long", "Just a quick tap")
        self.rest(2200)
        self.set("Hear as", "Known only")
        self.rest(500)
        self.hear(short)
        self.is_told("one that is not known", "Unknown. Try again")
        self.is_quiet("while it listens")
        self.press("back")
        self.comes("infrared.learned", f"{len(codes) + 2} buttons")
        saved = self.save_as("Remote")
        self.expect("the file has each message", [code_of(signal) for signal in saved[:-2]] == codes, f"{len(codes)} codes")
        for signal, pulses in zip(saved[-2:], (short, long), strict=True):
            lengths = [int(word) for word in signal["data"].split()]
            off = max((abs(one - abs(other)) for one, other in zip(lengths, pulses)), default=0)
            self.expect("and what no protocol knows as it was heard", len(lengths) == len(pulses) and off <= 1,
                        f"{len(lengths)} of {len(pulses)} lengths, off by {off} us")
        self.open("Remote.ir")
        for at, signal in enumerate(saved):
            if at:
                self.press("down")
            self.plays()
            start = self.report()
            self.press("ok")
            self.until(lambda now: now.over > start.over, "the end of the signal")
            ways, frequency = said_by(signal)
            play = self.one_play(signal["name"])
            # The key is down for longer than the shortest ones take, which go out again.
            if play and signal["type"] != "raw":
                play = play._replace(pulses=play.pulses[: len(ways[0]) + 1])
            self.judge_play(f"{signal['name']} goes out", play, *ways, frequency=frequency)
        self.choose("Details")
        self.comes("infrared.details")
        self.press("ok")
        self.choose("Edit a button")
        self.choose(f"Kaseikyo {codes[11].command:02X}")
        self.choose("Details")
        now = self.comes("infrared.key.details")
        code = codes[11]
        shown = {row.text: row.value for row in now.rows}
        self.expect("the details say what it is", shown.get("Protocol") == code.protocol, now)

    def words_of_libraries(self) -> dict[Code, set[str]]:
        """What the screen calls the button that each code is of."""
        import fe_ir

        words: dict[Code, set[str]] = {}
        for name, (_, buttons) in LIBRARIES.items():
            says = {wanted: row for row, wanted in buttons.items()}
            for signal in fe_ir.signals(str(self.libraries / f"{name}.ir")):
                if signal["type"] == "parsed" and (row := says.get(signal["name"])):
                    words.setdefault(code_of(signal), set()).add(row)
        return words

    def recordings(self) -> list[dict[str, str]]:
        """What the library for air conditioners has that is no message of a protocol."""
        import fe_ir

        return [signal for signal in fe_ir.signals(str(self.libraries / "ac.ir")) if signal["type"] == "raw"][:40]

    def set(self, row: str, value: str) -> None:
        """Presses OK on a choice until it says this."""
        for _ in range(4):
            if any(there.text == row and there.value == value for there in self.report().rows):
                return
            self.choose(row)
            self.rest(300)
        raise Stuck(f"{row} is never {value}: {self.report()}")

    def try_libraries(self) -> None:
        """Every signal of every library that is on the card, in the order of the file."""
        import fe_ir

        for name, (title, buttons) in LIBRARIES.items():
            signals = fe_ir.signals(str(self.libraries / f"{name}.ir"))
            for row, wanted in buttons.items():
                self.go_to("No remote", title)
                self.comes("infrared.universal.keys")
                self.plays()
                self.choose(row)
                while self.rest(1000).name == "infrared.trying":
                    pass
                now = self.comes("infrared.trying.none")
                all_of_it = [said_by(signal) for signal in signals if signal["name"] == wanted]
                plays = self.plays()
                faults = [f"number {at}: {fault}" for at, (play, (ways, frequency)) in enumerate(zip(plays, all_of_it), 1)
                          if (fault := wrong(play, ways, frequency))]
                self.expect(f"{title}, {row}: all {len(all_of_it)} go out", len(plays) == len(all_of_it) and not faults,
                            f"{len(plays)} did{', ' if faults else ''}{'; '.join(faults[:3])}")
        self.go_to("No remote", "Monitor")
        now = self.comes("infrared.problem")
        self.expect("a library that is not there is told", now.says("Library missing"), now)
        self.is_quiet("without a library")

    def stop_a_library(self) -> None:
        """OK when the TV answers, and the number that is told is the one that went out last."""
        self.go_to("No remote", "TV")
        self.comes("infrared.universal.keys")
        self.is_quiet("before OK")
        self.choose("Power")
        self.rest(3000)
        self.press("ok")
        now = self.comes("infrared.tried")
        self.ends()
        count = len(self.plays())
        # A person needs a moment for the key, so it is the one before that, and one more can begin until then.
        self.expect("the one that the TV heard is told", any(now.says(f"Power {count - back}") for back in (1, 2)),
                    f"{count} went out: {now}")
        self.press("back")

    def send(self, millis: int = 300) -> tuple[Report, Play | None]:
        """Holds OK for so long, and gives what is so meanwhile."""
        self.plays()
        with self.held("ok"):
            now = self.rest(millis)
        self.ends()
        return now, self.one_play(str(now))

    def send_from_the_header(self) -> None:
        """A module on pin 2, without and with the 5 V of the device, and one that it has to find."""
        code = HELD[0]
        for is_powered in (False, True):
            self.go_to("Settings")
            self.set("Send from", "Pin 2")
            self.set("5 V out", "on" if is_powered else "off")
            self.open("Held.ir")
            self.is_quiet("before OK")
            self.expect("and there are no 5 V", not self.report().has_power)
            now, play = self.send()
            self.judge_code("pin 2 says it", play, code, "module")
            self.expect(f"5 V are {'on' if is_powered else 'off'} meanwhile", now.has_power == is_powered)
            now = self.rest(200)
            self.expect("and off after it, with the pin at rest", not now.has_power and not now.restless, left_on(now))
        self.go_to("Settings")
        self.set("Send from", "Automatic")
        for is_there in (False, True):
            self.wire(MODULE, False if is_there else None)
            self.open("Held.ir")
            now, play = self.send()
            what = "a module that is there is found" if is_there else "without a module it is the light inside"
            self.judge_code(what, play, code, "module" if is_there else "inside")
            self.expect(f"5 V are {'on' if is_there else 'off'} meanwhile", now.has_power == is_there)
            self.expect("and off after it", not self.rest(200).has_power)
        self.wire(MODULE, None)
        self.go_to("Settings")
        self.set("Send from", "Inside")

    def what_goes_wrong(self) -> None:
        """While it sends and while it listens."""
        self.go_to("Settings")
        self.set("Send from", "Pin 2")
        self.set("5 V out", "on")
        for what, pin, how, millis, words in (
            ("Back", None, STOPPED, 0, ""),
            ("whoever drops the job", DROPS, DROPPED, 0, ""),
            ("a module that takes too much", TOO_MUCH, FAILED, 50, "The module asks for too much. Unplug it"),
            ("somebody else who takes the pin", WANTS_THE_PIN, FAILED, 0, "Pin 2 is in use"),
            ("a device that is too busy", BUSY, FAILED, 150, "The device was too busy"),
        ):
            self.open("Held.ir")
            # One of 45 ms.
            self.press("down", "down")
            self.plays()
            with self.held("ok"):
                self.rest(300)
                if pin:
                    self.wire(pin, True)
                else:
                    self.key("back", True)
                self.is_over_at_once(what, how, millis)
                if words:
                    self.is_told(what, words)
                plays = self.plays()
                self.expect("it was on the air until then", len(plays) == 1 and plays[0].lamp == "module", len(plays))
                self.rest(500)
                self.is_quiet("after that, with OK still down")
                if not pin:
                    self.key("back", False)
            if pin == WANTS_THE_PIN:
                # The other one has it still.
                self.open("Held.ir")
                self.is_quiet("before OK")
                self.press("ok")
                self.is_told("a pin that is in use", "Pin 2 is in use")
                self.is_quiet("without the pin")
            if pin:
                self.wire(pin, False)
            now = self.rest(200)
            self.expect("all is at rest, and there are no 5 V", not now.restless and not now.has_power, left_on(now))
        self.go_to("Settings")
        self.set("Send from", "Inside")

        self.go_to("Learn", "TV")
        self.comes("infrared.learn")
        self.wire(DROPS, True)
        self.is_over_at_once("whoever drops the job that listens", DROPPED)
        self.wire(DROPS, False)
        self.go_to("Learn", "TV")
        self.comes("infrared.learn")
        fast = [120, -120] * 2000
        self.give("ir", "rx", ",".join(str(abs(pulse)) for pulse in fast))
        self.rest(100)
        self.wire(BUSY, True)
        self.is_told("a signal that came while the device was busy", "Missed it. Again")
        self.wire(BUSY, False)
        self.touch_until(lambda: not self.look_at("ir", "rx"), "the end of a signal")
        self.rest(2500)
        now = self.hear(captures_of("NEC")[0][0])
        self.expect("and the next one is heard", now.done_rows == 1, now.title)
        self.press("back")
        self.comes("infrared.learned", "1 button")

    def pull_the_card(self) -> None:
        """While it listens and while it goes through a library. What was learned is still there when the card is back."""
        self.go_to("Learn", "TV")
        self.comes("infrared.learn")
        heard = [captures_of(protocol)[0] for protocol in ("NEC", "Kaseikyo")]
        self.hear(heard[0][0])
        self.card_is(False)
        now = self.hear(heard[1][0])
        self.expect("it still learns without the card", now.done_rows == 2, now.title)
        self.press("up")
        self.rest(SETTLE)
        start = self.report()
        self.press("ok")
        self.until(lambda now: now.over >= start.over + 2, "the end of the signal")
        self.judge_code("and still sends", self.one_play("still sends"), heard[1][1])
        self.press("back")
        self.comes("infrared.learned", "2 buttons")
        self.choose("Save")
        now = self.comes("sdcard.missing")
        self.expect("it says that there is no card", now.says("No SD card"), now)
        self.press("back")
        self.comes("infrared.learned", "2 buttons")
        self.card_is(True)
        self.has_all("Office TV", [code for _, code in heard])

        self.go_to("No remote", "TV")
        self.comes("infrared.universal.keys")
        self.choose("Power")
        self.rest(2000)
        self.card_is(False)
        now = self.ends()
        self.expect("without the card a library ends", now.ending == FAILED, now)
        self.plays()
        self.rest(1000)
        self.is_quiet("after that")
        self.card_is(True)

    def card_is(self, is_in: bool) -> None:
        answer = self.ask(f"qom-set /machine sd-card {'on' if is_in else 'off'}").strip()
        assert not answer, answer
        self.rest(1500)

    PARTS: dict[str, Callable[["Remote"], None]] = {
        "learn-a-panel": learn_a_panel,
        "try-and-send": try_and_send,
        "send-while-held": send_while_held,
        "learn-anything": learn_anything,
        "stop-a-library": stop_a_library,
        "try-libraries": try_libraries,
        "send-from-the-header": send_from_the_header,
        "what-goes-wrong": what_goes_wrong,
        "pull-the-card": pull_the_card,
    }

    def try_all(self, parts: list[str]) -> None:
        self.until(lambda report: report.name.startswith("home"), "the first screen")
        self.trace_starts = 0
        # Without a cable, so that the 5 V are those of the charger.
        assert not (answer := self.ask("qom-set /machine/charger usb off").strip()), answer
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


PROTOCOLS = ("NEC", "NECext", "NEC42", "NEC42ext", "Samsung32", "RC5", "RC5X", "RC6", "SIRC", "SIRC15", "SIRC20", "Kaseikyo",
             "RCA", "Pioneer")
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
    own = {"RC5": 36_000, "RC6": 36_000, "SIRC": 40_000, "Pioneer": 40_000}
    return next((frequency for name, frequency in own.items() if code.protocol.startswith(name)), 38_000)


def frames_of(code: Code) -> list[Pulses]:
    """What says it once, with the bit that some protocols turn over from one press to the next, and without."""
    import fe_ir

    ways = [fe_ir.frame(*code, toggle=toggle) for toggle in (0, 1)]
    frames = [without_ends([length if level else -length for level, length in way]) for way in ways]
    # It has a mark after the last bit of Pioneer. Momentum has none, as crates/golden shows.
    return [frame[:-2] for frame in frames] if code.protocol == "Pioneer" else frames


def wrong(play: Play, ways: Sequence[Pulses], frequency: int, lamp: str = "inside") -> str:
    """What is wrong with it, or nothing when it is one of these, in microseconds. The device rounds each edge to a wave of
    the carrier, and counts from the silence that it begins with, which has to be there."""
    wave = (BEATS * 1_000_000 + frequency // 2) // frequency
    played = play.pulses[: len(play.pulses) - (play.pulses[-1] < 0)]
    most = wave / BEATS / 2 + 0.1
    off = min(off_by(played, way) if way[0] < 0 else off_by(played[1:], way) / 2 for way in ways)
    if played[0] < 0 and play.wave == wave and off <= most and play.lamp == lamp:
        return ""
    return (f"{len(played)} pulses instead of {' or '.join(str(len(way)) for way in ways)}, {play.wave} beats for each wave "
            f"of {wave}, {play.lamp}, off by {off:.1f} us of {most:.1f}")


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

    if signal["type"] == "raw":
        return Code("raw", 0, 0)
    code = Code(signal["protocol"], number(signal["address"]), number(signal["command"]))
    return Code.of(with_highest_bit(str(code)))


def said_by(signal: dict[str, str]) -> tuple[list[Pulses], int]:
    """What goes out for a signal of a file, by the encoder of the emulator, and with which carrier."""
    import fe_ir

    if signal["type"] == "raw":
        lengths = [int(word) for word in signal["data"].split()]
        return [without_ends([-length if at % 2 else length for at, length in enumerate(lengths)])], int(signal["frequency"])
    protocol = signal["protocol"]
    address, command = (int.from_bytes(bytes.fromhex(signal[part]), "little") for part in ("address", "command"))
    *_, least, whole = fe_ir.SPECS[protocol]
    ways = []
    for frame in frames_of(Code(protocol, address, command)):
        # Pioneer has the same silence after each, and that is after the space of its last bit.
        pause = 26_500 if protocol == "Pioneer" else max(whole - sum(map(abs, frame)), 5000)
        ways.append(frame + [length for _ in range(least - 1) for length in (-pause, *frame)])
    return ways, frequency_of(Code(protocol, address, command))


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
            with Remote(given.firmware.resolve(), given.emulator.resolve(), card, given.card) as trial:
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
