#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/signals_test.rs in the emulator, plays the other side of each radio, and says how far each
signal was off.

    cargo firmware --example signals_test
    run.py target/thumbv7em-none-eabihf/release/examples/signals_test EMULATOR [PART...]

EMULATOR is a folder where scripts/emulator/setup.sh built one. It needs our patches: they let DMA take the time of an
edge, and tell what the timers do.

What goes in are the captures that Momentum's own tests have, from crates/golden, and what comes out of the decoders has
to be what Momentum says. What goes out is put together from what DMA wrote to the timers, by the manual of the chip, so
it is exact to the beat. It ends with 0 when all was right, 1 when it was not, and 4 when the emulator did not run.
"""

import argparse
import os
import re
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
from trial import PATIENCE, NoEmulator, Trial  # noqa: E402

MARK = b"oxi signal test2"
WORDS = ("trial", "done", "millis", "pictures", "longest", "blocks", "keys", "heard_length", "said_length")
HEARD = SAID = 8192
SILENCE, LOST = 0, -(1 << 31)
BEATS = 64
"""Of the clock, in a microsecond."""
AHEAD = 40, 50
"""How many milliseconds of a signal whoever sends has at least while it asks for more, and how many it wants at most."""
A_READER = 200
"""How many milliseconds pass until the example surely knows that a reader came or went."""

NOT_AS_UPSTREAM = {
    # It ends 525 us after its last mark, which is one bit too many for NEC. In the air that space goes on, and what is left
    # is a NEC code to the bit.
    "Pioneer at 105 percent": ["NEC 0x12 0x35"],
    # Only 6.6 ms are between these codes, and Momentum wants 9 to hear that one ends, so it hears only the last.
    "SIRC20 0x1FFF 0x7F, held": ["SIRC20 0x1FFF 0x7F"] * 3,
    # The same with two remotes that leave 25.4 ms, where Momentum wants 26.
    "audio 421 Play": ["Pioneer 0xA2 0x17"] * 2,
    "audio 578 Vol_up": ["Pioneer 0xA5 0xA"] * 3,
}

HELD = 150
"""For how many milliseconds a key is down that the trial cannot do without. The example looks at its keys between two
pictures, and the longest page takes 60, so it would hide a touch."""

Pulses = list[int]
"""Lengths, which are negative while the pin is low or the light is off."""


def joined(pulses: Pulses) -> Pulses:
    row: Pulses = []
    for pulse in pulses:
        if row and (row[-1] > 0) == (pulse > 0):
            row[-1] += pulse
        elif pulse:
            row.append(pulse)
    return row


def without_ends(pulses: Pulses) -> Pulses:
    """From the first high pulse to the last one. Nobody can tell how long the lows around them are."""
    row = joined(pulses)
    first = 0 if row and row[0] > 0 else 1
    return row[first : len(row) - (row[-1] < 0)] if len(row) > first else []


def at_silences(pulses: Pulses) -> list[Pulses]:
    pieces: list[Pulses] = [[]]
    for pulse in pulses:
        if pulse < -400_000:
            pieces.append([])
        else:
            pieces[-1].append(pulse)
    return [piece for piece in pieces if piece]


def debounced(pulses: Pulses) -> Pulses:
    row: Pulses = []
    for pulse in pulses:
        if row and (abs(pulse) < 30 or (row[-1] > 0) == (pulse > 0)):
            row[-1] += abs(pulse) if row[-1] > 0 else -abs(pulse)
        else:
            row.append(pulse)
    return row


def golden(name: str) -> Iterator[tuple[str, list[tuple[str, str]]]]:
    text = (ROOT / f"crates/golden/recorded/{name}.golden").read_text()
    for part in re.split(r"^\[", text, flags=re.M)[1:]:
        head, *lines = part.splitlines()
        yield head[:-1], [tuple(line.split(": ", 1)) for line in lines if ": " in line]


def unpack(text: str) -> Pulses:
    """As crates/golden/src/pulses.rs has it."""
    lengths, _, order = text.partition(" / ")
    numbers = [int(word) for word in lengths.split()]
    if not order:
        return numbers
    order = re.sub(r"\((\w+)\)(\d+)( |$)", lambda found: found[1] * int(found[2]), order)
    digits = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
    return [numbers[digits.index(digit)] for digit in order]


def made(count: int, shortest: int, span: int) -> Pulses:
    """The pulses of `Pulses` in the example."""
    random, row = 0x1234_5678, []
    for at in range(count):
        random ^= random << 13 & 0xFFFF_FFFF
        random ^= random >> 17
        random ^= random << 5 & 0xFFFF_FFFF
        length = (shortest + (random >> 8) % span) * (100 if random % 16 == 0 else 1)
        row.append(length if at % 2 == 0 else -length)
    return row


def write(byte: int, one: Pulses, zero: Pulses) -> Pulses:
    return [part for bit in range(8) for part in (one if byte >> bit & 1 else zero)]


class Reader(NamedTuple):
    """Somebody who asks a key of 1-Wire for its number and its memory, in microseconds."""

    words: str
    before: Pulses
    reset: int
    rest: int
    one: Pulses
    zero: Pulses
    look: int
    """After the start of a bit."""
    presence: int
    """When it looks whether a key is there."""

    def question(self, count: int) -> tuple[Pulses, list[int]]:
        """What it does to the wire to read so many bytes, and where in there each bit begins that the key says."""
        line = [*self.before, -self.reset, self.rest]
        bits = []
        # Its number, and then its memory from the start on.
        for command, bytes_ in (([0x33], 8), ([0xF0, 0, 0], count - 8)):
            for byte in command if bytes_ else []:
                line += write(byte, self.one, self.zero)
            for _ in range(8 * bytes_):
                bits.append(len(line))
                line += self.one
        return line, bits


# The shortest and the longest that a reader may take: a reset, a one, a zero, and the start of a bit it reads. Then one at
# overdrive speed, with the times of upstream's own, which looks at a bit 2 us after it pulled the wire.
READERS = (
    Reader("a fast reader", [100], 480, 480, [-1, 60], [-60, 1], 15, 68),
    Reader("a slow one", [100], 960, 480, [-15, 55], [-120, 10], 15, 68),
    Reader("one at overdrive speed", [100, -480, 480, *write(0x3C, [-6, 64], [-60, 10])], 70, 49, [-1, 8], [-8, 3], 2, 9),
)


class Stuck(Exception):
    """The program crashed, or does not go on."""


class Report:
    def __init__(self, memory: bytes):
        """`memory` is what comes after the mark."""
        self.words = dict(zip(WORDS, struct.unpack_from(f"<{len(WORDS)}I", memory), strict=True))
        at = 4 * len(WORDS)
        self.heard_ring = struct.unpack_from(f"<{HEARD}i", memory, at)
        self.said_ring = memory[at + 4 * HEARD : at + 4 * HEARD + SAID]

    def __getattr__(self, name: str) -> int:
        return self.words[name]

    def heard(self, since: int) -> list[int]:
        assert self.heard_length - since <= HEARD, "more was heard than there is room for"
        return [self.heard_ring[at % HEARD] for at in range(since, self.heard_length)]

    def said(self, since: int) -> str:
        assert self.said_length - since <= SAID, "more was said than there is room for"
        return bytes(self.said_ring[at % SAID] for at in range(since, self.said_length)).decode()


class Turn:
    """What a timer does from one time that it goes around to the next, in beats of the clock or in ticks from outside."""

    def __init__(self, line: str):
        timer, self.what, at, *registers = line.split()
        self.timer, self.at = int(timer), int(at)
        words = [int(word, 16) for word in registers]
        self.cr1, self.ccmr1, self.ccmr2, self.ccer, self.psc, self.arr, self.rcr, self.rep, *compare, self.bdtr = words
        self.compare = compare

    @property
    def is_on(self) -> bool:
        return bool(self.cr1 & 1)

    @property
    def wave(self) -> int:
        return (self.arr + 1) * (self.psc + 1)

    @property
    def length(self) -> int:
        return self.wave * (self.rep + 1)

    def carrier(self, channel: int) -> int:
        """All of it on or off, by the mode of the channel: PWM 2 or forced off."""
        mode = (self.ccmr2 if channel == 3 else self.ccmr1) >> 4 & 7
        assert mode in (0b111, 0b100), f"a mode that nobody asked for: {mode}"
        return self.length if mode == 0b111 else -self.length

    def level(self, channel: int, is_low_at_rest: bool) -> Pulses:
        rest = min(self.compare[channel - 1], self.arr + 1) * (self.psc + 1)
        sign = -1 if is_low_at_rest else 1
        return [sign * rest, -sign * (self.wave - rest)]


class Signals(Trial):
    MARK, REPORT = MARK, Report

    def __init__(self, firmware: Path, emulator: Path, **given: object):
        # A cable has 5 V of its own, so nobody would see them go off.
        super().__init__(firmware, emulator, "--unplugged", **given)
        self.right = True
        self.trace = Path(os.environ["OXIFLIPPER_TIMER_TRACE"])

    def report(self) -> Report:
        return self.until(lambda _: True, "the start")

    def until(self, is_so: Callable[[Report], bool], what: str) -> Report:
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end:
            memory = self.after(self.MARK)
            if memory and is_so(report := self.REPORT(memory)):
                return report
            time.sleep(0.01)
        self.check()
        last = self.REPORT(self.after(self.MARK))
        raise Stuck(f"{what} did not come, by {last.words}, after {last.said(max(0, last.said_length - 200))!r}")

    def check(self) -> None:
        if fault := self.fault():
            raise Stuck(f"the program stopped: {fault}")

    def touch(self, key: str, held: int | None = None) -> None:
        held = held or (HELD if key in ("ok", "right", "back") else 30)
        self.ask(f"sendkey {({'ok': 'ret', 'back': 'backspace'}).get(key, key)} {held}")

    def touch_until(self, is_so: Callable[[], bool], what: str, *keys: str) -> None:
        """Goes on with keys that no trial wants."""
        end = time.monotonic() + PATIENCE
        while True:
            start = self.report().millis
            for key in keys:
                self.touch(key)
            # The emulator keeps the touches that it had no time for, and the next OK would wait behind all of them. One
            # takes as long after it as it was held.
            self.until(lambda report: is_so() or report.millis >= start + 60 * len(keys), "time")
            if is_so():
                return
            self.check()
            if time.monotonic() > end:
                raise Stuck(f"{what} did not come to an end")

    def pass_time(self, millis: int) -> Report:
        """With some keys that no trial wants."""
        start = self.report().millis
        for key in ("up", "left"):
            self.touch(key)
        return self.until(lambda report: report.millis >= start + millis, "time")

    def leave(self) -> None:
        before = self.report()
        self.touch("right")
        after = self.until(lambda report: report.trial == before.trial + 1, "the next trial")
        said = [line for line in after.said(before.said_length).splitlines() if "at rest" in line]
        self.tell("all is at rest after it", not said, "; ".join(said))
        self.pass_time(50)

    def ok(self) -> tuple[Report, str]:
        """Has the example send, or whatever else it does with OK, and gives what it said."""
        before = self.report()
        now, said = self.step()
        self.tell_load(before, now)
        return now, said

    def step(self, key: str = "ok") -> tuple[Report, str]:
        """The same with any key, and with no word about the load."""
        before = self.report()
        self.trace_starts = self.trace.stat().st_size
        self.touch(key)
        self.touch_until(lambda: self.report().done > before.done, f"what {key} began", "up", "left", "down")
        now = self.report()
        return now, now.said(before.said_length)

    def turns(self, timer: int) -> list[Turn]:
        with self.trace.open() as file:
            file.seek(self.trace_starts)
            lines = file.read().splitlines()
        return [turn for turn in map(Turn, lines) if turn.timer == timer]

    def tell(self, what: str, is_right: bool, more: str = "") -> None:
        self.right &= is_right
        print(f"  {'ok ' if is_right else 'BAD'} {what}{f': {more}' if more else ''}", flush=True)

    def tell_load(self, before: Report, now: Report) -> None:
        counts = {name: now.words[name] - before.words[name] for name in ("millis", "pictures", "blocks", "keys")}
        self.tell(
            "with the display, the bus of the card and the keys at work",
            all(counts.values()),
            f"{counts['pictures']} pictures, {counts['blocks']} blocks and {counts['keys']} keys in {counts['millis']} ms",
        )

    def give(self, part: str, name: str, value: str) -> None:
        file = Path(self.scratch.name) / "signal"
        file.write_text(value)
        answer = self.ask(f"qom-set /machine/{part} {name} file:{file}")
        assert not answer, f"{part} {name}: {answer}"

    def look_at(self, part: str, name: str) -> str:
        return self.ask(f"qom-get /machine/{part} {name}").strip().strip('"')

    # ----------------------------------------------------------------- hearing

    def forget(self) -> None:
        """Has the example start with a decoder that knows nothing. One that goes on knows a key that is held."""
        before = self.report()
        self.touch("ok")
        self.until(lambda report: report.done > before.done, "a new decoder")

    def play_in(self, part: str, pulses: Pulses, millis: int) -> tuple[list[int], str]:
        before = self.report()
        self.give(part, "rx", ",".join(map(str, pulses)))
        self.touch_until(lambda: not self.look_at(part, "rx"), "the signal", "up")
        after = self.pass_time(millis)
        return after.heard(before.heard_length), after.said(before.said_length)

    def compare(self, heard: list[int], wanted: Pulses) -> int | None:
        """How far one pulse is off at most, in microseconds, or none when they are not the same pulses."""
        if LOST in heard:
            return None
        heard = without_ends([pulse for pulse in heard if pulse != SILENCE])
        if len(heard) != len(wanted):
            return None
        return max((abs(one - other) for one, other in zip(heard, wanted, strict=True)), default=0)

    def hear_infrared(self) -> None:
        start = self.report()
        wrong, most, messages, count, pulses_in = [], 0, 0, 0, 0
        for name, fields in golden("infrared/decode"):
            pulses = without_ends(unpack(dict(fields)["pulses"]))
            wanted = [with_highest_bit(value) for key, value in fields if key == "message"]
            wanted = NOT_AS_UPSTREAM.get(name, wanted)
            found = ""
            self.forget()
            # The emulator takes no more than 4096 at once, and one capture has more.
            for piece in at_silences(pulses) if len(pulses) > 4096 else [pulses]:
                heard, said = self.play_in("ir", [abs(pulse) for pulse in piece], 400)
                off = self.compare(heard, piece)
                if off is None:
                    wrong.append(name)
                most = max(most, off or 0)
                found += said
            if found.splitlines() != wanted:
                wrong.append(f"{name} ({found!r}, and not {wanted})")
            count, messages, pulses_in = count + 1, messages + len(wanted), pulses_in + len(pulses)
        self.tell(f"{count} captures of Momentum, {pulses_in} pulses, give its {messages} messages", not wrong,
                  ", ".join(wrong))
        self.tell("no pulse is off by more than a tick of 1 us", most <= 1, f"{most}")
        # The second one comes faster than the decoders take it, and has as many pulses as there is room for.
        for number, shortest, span in ((3000, 5, 5), (1000, 2, 1)):
            pulses = without_ends(made(number, shortest, span))
            heard, _ = self.play_in("ir", [abs(pulse) for pulse in pulses], 400)
            off = self.compare(heard, pulses)
            self.tell(f"{number} pulses from {shortest} us", off is not None and off <= 1, f"off by {off} us")
        self.tell_load(start, self.report())

    def hear_too_late(self) -> None:
        pulses = without_ends(made(4000, 100, 200))
        heard, _ = self.play_in("ir", [abs(pulse) for pulse in pulses], 400)
        self.tell("it says once that pulses are gone", heard.count(LOST) == 1)
        cut = heard.index(LOST) if LOST in heard else 0
        before, after = without_ends(heard[:cut]), without_ends([pulse for pulse in heard[cut + 1 :] if pulse])
        self.tell("what came before is whole", before == without_ends(pulses[: len(heard[:cut])])[: len(before)]
                  and cut > 0, f"{len(before)} pulses")
        self.tell("and so is what comes after", 0 < len(after) and after == pulses[-len(after) :], f"{len(after)} pulses")
        # This time the signal is over before anyone comes back.
        self.forget()
        heard, _ = self.play_in("ir", [abs(pulse) for pulse in without_ends(made(2000, 100, 50))], 3000)
        self.tell("a signal that was lost to its end is over with a silence", heard[-2:] == [LOST, SILENCE])
        pulses = without_ends(made(50, 100, 200))
        heard, _ = self.play_in("ir", [abs(pulse) for pulse in pulses], 400)
        self.tell("and the next one is heard from its first pulse", heard[: len(pulses)] == pulses, f"{len(heard)} heard")

    def hear_subghz(self) -> None:
        start = self.report()
        wrong, silent, off_ones, count, pulses_in = [], [], [], 0, 0
        for name, fields in golden("subghz/captures"):
            fields = dict(fields)
            pulses = joined(unpack(fields["pulses"]))
            # A low that a code begins or ends with is as long as the capture says only between two highs.
            pulses = [100] * (pulses[0] < 0) + pulses + [100] * (pulses[-1] < 0)
            self.forget()
            heard, said = self.play_in("subghz", pulses, 400)
            if self.compare(heard, without_ends(debounced(pulses))) not in (0, 1):
                off_ones.append(name)
            wanted = fields["file"].strip('"').encode().decode("unicode_escape")
            # Who made a remote is looked for later, with the keys on the card.
            wanted = wanted.replace("Manufacture: Unknown\n", "")
            codes = [code for code in said.split("\n\n") if code]
            if not codes:
                silent.append(wanted.partition("\n")[0].removeprefix("Protocol: "))
            elif any(code != wanted.strip() for code in codes):
                wrong.append(f"{name} ({said!r}, and not {wanted!r})")
            count, pulses_in = count + 1, pulses_in + len(pulses)
        self.tell(f"{count} captures of Momentum, {pulses_in} pulses, are heard as they were", not off_ones,
                  ", ".join(off_ones))
        self.tell(f"{count - len(silent)} of them give the code that it finds", not wrong and len(silent) < count, ", ".join(wrong))
        if silent:
            print(f"      nothing is heard of these, which is right for a protocol that nobody wrote yet: "
                  f"{', '.join(sorted(set(silent)))}")
        pulses = without_ends(made(3000, 30, 5))
        heard, _ = self.play_in("subghz", pulses, 400)
        off = self.compare(heard, pulses)
        self.tell("3000 pulses from 30 us", off is not None and off <= 1, f"off by {off} us")
        self.tell_load(start, self.report())

    def hear_cards(self, demodulation: str) -> None:
        self.trace_starts = self.trace.stat().st_size
        self.touch("ok")
        # The keys that were pressed before it go first, so it has no time of its own.
        self.touch_until(lambda: self.look_at("rfid", "field") != "off", "the start of the field", "up", "left")
        start = self.pass_time(100)
        hertz, duty = (125_000, 0.5) if demodulation == "ASK" else (62_500, 0.25)
        field, wave = self.look_at("rfid", "field"), self.played(1)[-1]
        assert wave.carrier(1) > 0, "the field is not on"
        on = 1 - wave.compare[0] / (wave.arr + 1)
        # The emulator names both by the 125 kHz that the antenna rings at.
        self.tell(f"a field of {hertz} Hz, on for {duty:.0%} of a wave",
                  field == f"125000 {demodulation.lower()}" and wave.wave * hertz == BEATS * 1_000_000
                  and abs(on - duty) < 0.005, f"{wave.wave} beats for each wave, on for {on:.1%}")
        wrong, unread, others, count, most = [], [], [], 0, 0
        for name, fields in golden("lfrfid/decode"):
            wanted = {value for key, value in fields if key == "heard"}
            fields = dict(fields)
            if fields["demodulation"] != demodulation:
                continue
            round_ = whole_round(fields["pulses"])
            count += 1
            before = self.report()
            self.lay("psk:" if demodulation == "PSK" else "", round_)
            self.forget()
            # A card that says it once is not believed yet.
            now = self.pass_time(10 * sum(map(abs, round_)) // 1000 + 150)
            said = set(now.said(before.said_length).splitlines())
            if {line.replace("_", " ") for line in wanted} != said:
                # What comes of a clock that is far off depends on where in the round the first pulse was.
                (others if " at " in name else unread).append(f"{name} ({said or 'nothing'}, and not {wanted or 'nothing'})")
            # The first pulse after the card came in is only a part of one.
            heard = [pulse for pulse in now.heard(max(0, now.heard_length - HEARD)) if pulse][-2 * len(round_) - 1 : -1]
            off = off_round(heard, round_)
            most = max(most, off or 0)
            if off is None:
                wrong.append(name)
        self.tell(f"{count} cards are heard as they are, twice around", not wrong, ", ".join(wrong))
        self.tell("and those with the clock of the field are the cards that Momentum makes of them", not unread, ", ".join(unread))
        if others:
            print(f"      with a clock that is off, these are not: {', '.join(others)}")
        self.tell("no pulse is off by more than a tick of 1 us", most <= 1, f"{most}")
        self.tell_load(start, self.report())
        self.ask("qom-set /machine/rfid tag none")

    def lay(self, kind: str, round_: Pulses) -> None:
        """A card on the back of the device."""
        self.give("rfid", "tag", kind + ",".join(map(str, round_)))

    def lay_chip(self, chip: str, words: str) -> None:
        answer = self.ask(f"qom-set /machine/rfid {chip} {words.replace(' ', ',')}")
        assert not answer.strip(), answer

    def hear_talking_keys(self) -> None:
        for name, wanted, sent in talking_keys():
            before = self.report()
            round_ = joined(sent)
            self.give("ibutton", "key", "type wave\nwave " + ",".join(f"{pulse:+d}" for pulse in round_) + "\n")
            now = self.pass_time(400)
            heard = [pulse for pulse in now.heard(max(0, now.heard_length - HEARD)) if pulse][-2 * len(round_) - 1 : -1]
            off = off_round(heard, round_)
            self.tell(f"{name}, twice around", off is not None and off <= 1, f"off by {off} us")
            said = re.sub(r"[][, ]+", " ", now.said(before.said_length)).strip()
            self.tell("the decoder knows it", said == wanted, said)
        self.ask("qom-set /machine/ibutton key none")

    def key(self, kind: str, *data: str) -> str:
        script = str(self.emulator / "scripts/fe_ibutton.py")
        text = subprocess.run([sys.executable, script, kind, *data], capture_output=True, text=True, check=True).stdout
        self.give("ibutton", "key", text)
        return text

    # ------------------------------------------------------------------ 1-Wire

    def ask_a_key(self) -> None:
        for name, fields in golden("ibutton/files"):
            fields = dict(fields)
            if fields.get("saved") != "the same" or fields.get("manufacturer") != "Dallas" or name.startswith("the "):
                continue
            text = fields["file"].strip('"').encode().decode("unicode_escape")
            file = Path(self.scratch.name) / "key.ibtn"
            file.write_text(text)
            self.key(str(file))
            rom = re.search(r"^Rom Data: (.*)$", text, re.M)[1]
            memory = bytes.fromhex(found[1]) if (found := re.search(r"^(?:Sram|Eeprom) Data: (.*)$", text, re.M)) else b""
            self.reads(name, rom, memory, 2)
        memory = bytes(at * at >> 3 & 0xFF for at in range(8192))
        text = self.key("ds1996", *"0C 12 34 56 78 9A BC".split())
        lines = [line for line in text.splitlines() if not line.startswith("mem ")]
        lines += [f"mem {memory[at : at + 32].hex(' ')}" for at in range(0, len(memory), 32)]
        self.give("ibutton", "key", "\n".join(lines) + "\n")
        self.reads("a DS1996", "0C 12 34 56 78 9A BC 05", memory, 1)
        for blank, wanted in (("rw1990.1", "Rw1990_1"), ("rw1990.2", "Rw1990_2"), ("tm2004", "Tm2004"), ("tm01x", "Tm01x")):
            self.key(blank)
            _, said = self.ok()
            _, _, written, after, _ = said.splitlines()
            self.tell(f"a {blank} takes a number, beside the longest page", written == f"Some(As({wanted}))", written)
            self.tell("and has it", after.startswith("[01, 12, 34, 56, 78, 9A, BC, 3D]"), after)
        self.ask("qom-set /machine/ibutton key none")
        _, said = self.ok()
        self.tell("nobody there", said.startswith("Nothing"), said.splitlines()[0])

    def reads(self, name: str, rom: str, memory: bytes, times: int) -> None:
        """The other side reads it so many times, the second one beside the longest page."""
        wanted = f"[{rom.replace(' ', ', ')}] {sum(at * byte for at, byte in enumerate(memory, 1)) & 0xFFFF_FFFF} "
        _, said = self.ok()
        first, fed, *second, unfed = said.splitlines()
        self.tell(f"{name} and its {len(memory)} bytes", first.startswith(wanted), first)
        self.tell("it had 5 V, and has none after", fed == "5 V: FromBattery" and unfed.startswith("5 V: Off"), unfed)
        self.tell("the same beside the longest page", len(second) == times - 1 and all(
            line.startswith(wanted) for line in second), *second)

    def be_a_key(self) -> None:
        number = bytes.fromhex("0C 12 34 56 78 9A BC 05") + bytes(at * 7 & 0xFF for at in range(32))
        self.ok()
        for reader in READERS:
            start = self.report()
            pulls = self.ask_as(reader, len(number), lambda is_over: self.touch_until(is_over, "the reader", "up"))
            self.tell_load(start, self.pass_time(400))
            self.judge_answer(reader, pulls, number)

    def play_line(self, line: Pulses, wait: Callable[[Callable[[], bool]], None]) -> list[tuple[float, float]]:
        """Does this to the wire, and gives from when to when the device pulled it, in microseconds."""
        self.give("ibutton", "line", ",".join(map(str, line)))
        wait(lambda: self.look_at("ibutton", "line") != "busy")
        moves = [int(part.split()[0]) / 1000 for part in self.look_at("ibutton", "line").split(",") if part]
        return list(zip(moves[::2], moves[1::2]))

    def ask_as(self, reader: Reader, count: int, wait: Callable[[Callable[[], bool]], None]) -> list[tuple[float, float]]:
        return self.play_line(reader.question(count)[0], wait)

    def judge_answer(self, reader: Reader, pulls: list[tuple[float, float]], number: bytes) -> None:
        words, before, reset, rest, *_, look, presence = reader
        line, bits = reader.question(len(number))
        at_reset = sum(map(abs, before)) + reset
        here = [pull for pull in pulls if at_reset <= pull[0] < at_reset + rest]
        self.tell(f"{words} is told that it is there",
                  len(here) == 1 and here[0][0] <= at_reset + presence < here[0][1],
                  ", ".join(f"after {low - at_reset:.1f} us, for {high - low:.1f} us" for low, high in here))
        read, latest, shortest = [], 0.0, 1e9
        for first in bits:
            at, low, high = sum(map(abs, line[:first])), line[first], line[first + 1]
            mine = [pull for pull in pulls if at <= pull[0] < at + abs(low) + high]
            read.append(0 if any(pull[0] <= at + look < pull[1] for pull in mine) else 1)
            for pull in mine:
                latest, shortest = max(latest, pull[0] - at), min(shortest, pull[1] - at)
        wanted = [byte >> bit & 1 for byte in number for bit in range(8)]
        self.tell(f"{words} reads its number{f' and {len(number) - 8} bytes' if len(number) > 8 else ''}", read == wanted,
                  f"it pulls {latest:.1f} us after the reader at the latest, and until {shortest:.1f} us at least")

    # ----------------------------------------------------------------- sending

    def find_a_reader(self) -> None:
        _, said = self.ok()
        self.tell("the field of a reader", said.strip() == "true", said.strip())
        self.ask("qom-set /machine/rfid reader off")
        _, said = self.ok()
        self.tell("none", said.strip() == "false", said.strip())
        self.ask("qom-set /machine/rfid reader on")

    def judge(self, name: str, played: Pulses, wanted: Pulses, limit: int, unit: str, is_low_at_rest: bool = True) -> None:
        """Both in beats or ticks. The edges count from the start of the signal, so errors do not hide in a sum."""
        wanted, played = joined(wanted), joined(played)
        if is_low_at_rest:
            # One tick of rest in front of a signal is the price of a pin that nothing moves by accident.
            played = without_ends(played)
            wanted = without_ends(wanted)
        else:
            # Nobody can tell the rest from a pulse that is high, so that tick is one, and so is what comes at the end.
            wanted = wanted[: len(wanted) - (wanted[-1] > 0)]
            played = played[played[0] > 0 > wanted[0] :][: len(wanted)]
        if len(played) != len(wanted):
            self.tell(name, False, f"{len(played)} pulses, and not {len(wanted)}")
            return
        here = there = worst = 0
        for one, other in zip(played, wanted, strict=True):
            if (one > 0) != (other > 0):
                self.tell(name, False, "the levels are not the same")
                return
            here, there = here + abs(one), there + abs(other)
            worst = max(worst, abs(here - there))
        self.tell(name, worst <= limit, f"{len(wanted)} pulses, the furthest edge is off by {worst} {unit} of {limit}")

    def judge_time(self, turns: list[Turn], beats: float) -> None:
        """The emulator went around when the registers say. It rounds each time to a nanosecond."""
        off = max((abs((after.at - turn.at) - turn.length * beats) for turn, after in zip(turns, turns[1:])), default=0)
        self.tell("the timer goes around when it should", off <= 2, f"{off:.1f} ns off, which is what the emulator rounds")

    def played(self, timer: int) -> list[Turn]:
        """The turns while the timer ran. The one that it starts with was put there by hand before."""
        turns, now, is_on = [], None, False
        for turn in self.turns(timer):
            if turn.what == "u":
                now = turn
                if turn.is_on:
                    turns.append(turn)
            elif turn.is_on and not is_on and now:
                now.at = turn.at
                turns.append(now)
            is_on = turn.is_on
        return turns

    def judge_asking(self, said: str, at_hand: int = 0) -> bool:
        """Whether it says that all of it went out. The last low and high may both not count yet for whoever asks, which are
        `at_hand` milliseconds at most."""
        is_out, ahead, _ = said.split()
        self.tell("nobody was asked for more before that was due", int(ahead) <= (AHEAD[1] + at_hand) * 1000,
                  f"{int(ahead) / 1000:.1f} ms ahead at most")
        return is_out == "true"

    def send_infrared(self) -> None:
        for frequency, period in ((10_000, 6400), (38_000, 1684), (56_000, 1143), (1_000_000, 64)):
            _, said = self.ok()
            turns = self.played(1)
            self.tell(f"at {frequency} Hz", self.judge_asking(said) and all(turn.wave == period for turn in turns),
                      f"{period} beats for each wave")
            self.judge_time(turns[:-1], 1000 / BEATS)
            wanted = [pulse * BEATS for pulse in made(1000, 100, 900)]
            self.judge("the light", [turn.carrier(3) for turn in turns], wanted, period // 2, "beats")
        _, said = self.ok()
        self.tell("a module on A7", self.judge_asking(said))
        self.judge("its light", [turn.carrier(1) for turn in self.played(1)],
                   [pulse * BEATS for pulse in made(100, 100, 900)], 842, "beats")
        _, said = self.ok()
        self.tell("a carrier that there is not is not sent", said.startswith("false") and not self.played(1), said.strip())
        _, said = self.ok()
        self.tell("no module is there, and that is known", said.strip() == "true")

    def learn_and_send(self) -> None:
        """One job with the receiver and the light, while the display has the most to do."""
        for page in ("a long page", "the longest page"):
            wrong, names, captures = [], set(), []
            for name, fields in golden("infrared/decode"):
                pulses = without_ends(unpack(dict(fields)["pulses"]))
                wanted = [with_highest_bit(value) for key, value in fields if key == "message"]
                protocol = wanted[0].split()[0] if wanted else ""
                # One for each protocol, so that none is taken for a key that is held.
                if wanted and protocol not in names and name not in NOT_AS_UPSTREAM and len(pulses) <= 4096:
                    names.add(protocol)
                    captures.append((name, pulses, wanted))
            before = self.report()
            for name, pulses, wanted in captures:
                heard, said = self.play_in("ir", [abs(pulse) for pulse in pulses], 400)
                if self.compare(heard, pulses) not in (0, 1) or said.splitlines() != wanted:
                    wrong.append(f"{name} ({said!r}, and not {wanted})")
            now = self.report()
            self.tell_load(before, now)
            waits = now.longest / 1000
            self.tell(f"{page}, which keeps the others waiting for {waits:.1f} ms: {len(captures)} remotes are learned",
                      not wrong, ", ".join(wrong))
            _, said = self.ok()
            self.tell("while it listens, nothing is sent", "still uses" not in said)
            said = said.splitlines()[-1]
            is_out, waits = self.judge_asking(said), int(said.split()[2]) / 1000
            if waits < AHEAD[0]:
                self.tell(f"a signal is sent, although others wait for {waits:.1f} ms", is_out)
                self.judge("the light", [turn.carrier(3) for turn in self.played(1)],
                           [pulse * BEATS for pulse in made(1000, 100, 900)], 842, "beats")
            else:
                self.tell(f"no signal is sent whole, as {waits:.1f} ms are more than the {AHEAD[0]} ms that are ahead,"
                          " and that is known", not is_out)

    def send_subghz(self) -> None:
        for shortest, span in ((100, 900), (30, 20)):
            _, said = self.ok()
            turns = self.played(2)
            self.tell("it was sent", said.strip() == "true", said.strip())
            self.judge_time(turns[:-1], 1000 / BEATS)
            self.judge(f"pulses from {shortest} us", [part for turn in turns for part in turn.level(2, True)],
                       [pulse * BEATS for pulse in made(2000, shortest, span)], 0, "beats")

    def write_a_card(self) -> None:
        blanks = {name: dict(fields) for name, fields in golden("lfrfid/blanks")}
        t5577 = [8 * int(cycles) for cycles in blanks["a new T5577"]["field_cycles"].split()]
        # The word that says how the card sends goes last here, and first there, so this is put together from single words.
        words = {name: unpack(dict(fields)["field"]) for name, fields in golden("lfrfid_tools/em4305")}
        em4305 = joined([pulse for word in ("5 200455FF", "6 0501232A", "4 0001805F") for pulse in words[word]])
        # After the last gap the field stays on, for as long as whoever writes wants to read.
        for name, wanted in (("the gaps of the field", made(400, 56, 400)), ("a new T5577", t5577[:-1]),
                             ("a new EM4305", em4305[:-1])):
            _, said = self.ok()
            self.tell("it was written", self.judge_asking(said), said.strip())
            # The field was on before, and stops for the few beats in which the signal begins.
            turns = self.played(1)
            self.tell("the field is one of 125 kHz, on for half of each wave",
                      all((turn.wave, turn.compare[0]) == (512, 256) for turn in turns))
            first = next(at for at, turn in enumerate(turns) if turn.carrier(1) < 0)
            on = 0
            while on < wanted[0] * BEATS - 256:
                first -= 1
                on += turns[first].carrier(1)
            self.judge(name, [turn.carrier(1) for turn in turns[first:]], [pulse * BEATS for pulse in wanted], 256, "beats",
                       is_low_at_rest=False)

    def be_a_card(self) -> None:
        for shortest, span in ((256, 256), (32, 9), (8, 1)):
            _, said = self.ok()
            self.tell("it was sent", self.judge_asking(said, 200 * (shortest + span) // 1000), said.strip())
            turns = self.played(2)
            played = [part * 8 for turn in turns for part in turn.level(3, True)]
            self.judge(f"pulses from {shortest} us, in waves of the field", played, made(4000, shortest, span), 4, "us")

    def be_a_key_that_talks(self) -> None:
        sent = {name: pulses * 50 for name, _, pulses in talking_keys()}
        gap = 125
        metakom = [-gap, *sent["Metakom 12355678"]]
        metakom[-1] += gap
        for page in ("no page", "a long page"):
            for name, wanted in (("pulses", made(2000, 38, 200)), ("Cyfral 1234", sent["Cyfral 1234"]),
                                 ("Metakom 12355678", metakom)):
                _, said = self.ok()
                is_out, waits = said.split()
                self.tell(f"{name} beside {page}, which keeps the others waiting for {int(waits) / 1000:.1f} ms",
                          is_out == "true", said.strip())
                turns = self.played(1)
                self.judge_time(turns[:-1], 1000 / BEATS)
                played = [part for turn in turns for part in turn.level(2, False)]
                self.judge("the contact", played, [pulse * BEATS for pulse in wanted], 0, "beats", is_low_at_rest=False)

    def stop_halfway(self) -> None:
        parts = ("infrared", "Sub-GHz", "writing a card", "being a card", "a key that talks", "a key of 1-Wire",
                 "asking a key of 1-Wire", "a source that is late")
        for part in parts:
            _, said = self.ok()
            *fed, stopped = said.splitlines()
            self.tell(f"{part}: it stops, and all is at rest", stopped == "true", said.strip())
            if fed:
                self.tell("the 5 V stay on for the person who turned them on, and only until that one turns them off",
                          fed[0] == "5 V: FromBattery" and fed[1].startswith("5 V: Off"), " and ".join(fed))

    def copy_a_card(self) -> None:
        """One card of each protocol, from the hand of the person to the reader."""
        cards = card_of_each()
        self.ask("qom-set /machine/rfid reader off")
        wrong, sizes, most = [], set(), 0
        start = self.report()
        for name, fields in cards.values():
            why = lambda what, name=name: wrong.append(f"{name}: {what}")  # noqa: E731
            self.lay("psk:" if fields["demodulation"] == "PSK" else "", whole_round(fields["pulses"]))
            _, said = self.step()
            if said.strip() != fields["heard"].replace("_", " "):
                why(f"it reads {said.strip()!r}")

            self.ask("qom-set /machine/rfid t5577 blank")
            _, said = self.step()
            chip, _, size = said.strip().rpartition(" ")
            sizes.add(f"{size} to write")
            blocks = self.look_at("rfid", "t5577").split()
            wanted = fields["t5577"].split()
            if chip != "T5577" or not begins_with(blocks, wanted):
                why(f"it writes {chip!r}, and the blank has {' '.join(blocks)}")

            before = self.report()
            self.trace_starts = self.trace.stat().st_size
            self.touch("ok")
            self.pass_time(1000)
            self.ask("qom-set /machine/rfid reader on")
            self.until(lambda report: "came" in report.said(before.said_length), "the reader")
            first, round_ = as_sent(fields)
            self.pass_time(4 * sum(map(abs, round_)) // 1000 + 2 * AHEAD[1])
            self.ask("qom-set /machine/rfid reader off")
            self.until(lambda report: "went" in report.said(before.said_length), "the end of the reader")
            loads = without_ends([part * 8 for turn in self.played(2) for part in turn.level(3, True)])
            _, end = self.step()
            sizes.add(f"{end.split()[-1]} to be a card")
            said = self.report().said(before.said_length)
            told = re.fullmatch(r"a reader came\na reader went, and (\d+) us had waited for it\nwas a card \d+\n", said)
            if told:
                # A job has 32 pulses in its hands that nobody took yet.
                most = max(most, int(told[1]) - sum(sorted(map(abs, first))[-32:]))
            else:
                why(f"it says {said!r}")
            if not begins_as(loads, first):
                why("it begins as another card for a reader")
            # The last one stopped where the reader went.
            if round_ and off_round(loads[-2 * len(round_) - 4 : -4], round_) != 0:
                why("it is another card for a reader")
            _, said = self.step("back")
            if said.strip() != "stopped":
                why(f"after Back it says {said!r}")
        self.tell(f"a card of each of the {len(cards)} protocols is read, is on the blank as Momentum writes it, is read again, "
                  "and is what a reader gets", not wrong, "; ".join(wrong))
        self.tell("while there is no reader it has no more ahead than with one", 0 < most <= AHEAD[1] * 1000,
                  f"{most / 1000:.1f} ms")
        print(f"      a picture kept the others waiting for {self.report().longest / 1000:.1f} ms at most")
        print(f"      the futures of a job have these bytes: {', '.join(sorted(sizes))}")
        self.tell_load(start, self.report())
        # Each step again, with Back in the middle of it.
        self.ask("qom-set /machine/rfid tag none")
        round_ = whole_round(cards["EM4100"][1]["pulses"])
        for steps in range(3):
            if steps:
                self.lay("", round_)
                self.step()
                self.ask("qom-set /machine/rfid tag none")
            if steps == 2:
                self.ask("qom-set /machine/rfid t5577 blank")
                self.step()
            self.touch("ok")
            if steps == 2:
                self.pass_time(100)
            else:
                # It goes on and off, and a blank is written soon.
                self.until(lambda _: self.look_at("rfid", "field") != "off", "the field")
            _, said = self.step("back")
            is_off = self.look_at("rfid", "field") == "off"
            self.tell(f"Back while it {('looks for a card', 'writes a blank', 'is a card')[steps]}",
                      said.strip() == "stopped" and is_off, said.strip())
        self.ask("qom-set /machine/rfid tag none")
        self.ask("qom-set /machine/rfid reader on")

    def copy_with_the_jobs(self) -> None:
        """The same as the area of the menu does it, onto each chip that can be that card, and with a reader that comes twice."""
        cards = card_of_each()
        self.ask("qom-set /machine/rfid reader off")
        wrong, count = [], 0
        start = self.report()
        for name, fields in cards.values():
            for chip in ("t5577", "em4305"):
                if chip not in fields:
                    continue
                count += 1
                why = lambda what, name=name, chip=chip: wrong.append(f"{name} on {chip}: {what}")  # noqa: E731
                self.lay("psk:" if fields["demodulation"] == "PSK" else "", whole_round(fields["pulses"]))
                _, said = self.step()
                if said.strip() != fields["heard"].replace("_", " "):
                    why(f"it reads {said.strip()!r}")
                self.ask(f"qom-set /machine/rfid {chip} blank")
                _, said = self.step()
                words = self.look_at("rfid", chip).split()
                if said.strip() != f"Copied {chip.upper()}":
                    why(f"it says {said.strip()!r}")
                if chip == "t5577":
                    is_right = begins_with(words, fields[chip].split())
                else:
                    wanted = dict(word.split("=") for word in fields[chip].split())
                    there = {at: words[int(at)] for at in wanted}
                    # Upstream leaves out the first bit of this one, and no reader takes what it writes.
                    is_right = there == wanted or name.startswith("Gallagher") and sent(there)[1:] == sent(wanted)[:-1]
                if not is_right:
                    why(f"the blank has {' '.join(words)}")
                if chip == "t5577":
                    self.be_with_the_jobs(fields, why)
                _, said = self.step("back")
                if said.strip() != "stopped":
                    why(f"after Back it says {said!r}")
        self.tell(f"{len(cards)} cards are read, are on {count} blanks as Momentum writes them, and are read again there",
                  not wrong, "; ".join(wrong))
        self.tell_load(start, self.report())
        self.ask("qom-set /machine/rfid tag none")
        self.ask("qom-set /machine/rfid reader on")

    def be_with_the_jobs(self, fields: dict[str, str], why: Callable[[str], None]) -> None:
        before = self.report()
        self.trace_starts = self.trace.stat().st_size
        self.touch("ok")
        self.pass_time(500)
        first, round_ = as_sent(fields)
        for times in (1, 2):
            for word, state in (("came", "on"), ("went", "off")):
                self.ask(f"qom-set /machine/rfid reader {state}")
                # It began with none, which it says too.
                count = times + (word == "went")
                self.until(lambda now, word=word, count=count: now.said(before.said_length).count(word) >= count,
                           f"it {word}")
                self.pass_time(3 * sum(map(abs, round_)) // 1000 + AHEAD[1] if state == "on" else 300)
        loads = without_ends([part * 8 for turn in self.played(2) for part in turn.level(3, True)])
        if not begins_as(loads, first):
            why("it begins as another card for a reader")
        if round_ and off_round(loads[len(round_) : -4], round_) != 0:
            why("a reader that comes again hears another card")
        _, said = self.step()
        if said.strip() != "asked 2 times":
            why(f"it says {said!r}")

    def lock_with_the_jobs(self) -> None:
        """What the area asks a chip without changing it, edge by edge, and what it makes of the answers."""
        cards = {name: dict(fields) for name, fields in golden("lfrfid/cards")}
        fields = cards["EM4100 5800856402"]
        self.ask("qom-set /machine/rfid reader off")
        # The read of block 0: a one, a zero, and the block (DS70005357B, 4.11), with the times of a write.
        block = [400, -30, 56, -18, *[24, -18] * 5]
        ask_t5577 = [8 * cycles for cycles in block]

        self.lay_chip("t5577", fields["t5577"])
        for what, wanted in (
            ("the card of a T5577", "EM4100 5800856402"),
            ("it gets another one", "Copied T5577"),
            ("and a password", "Copied T5577 locked"),
            ("which is found", "Copied {password} true"),
            ("it is open, and is asked no more than that", "Same 00000000 true"),
        ):
            before = self.look_at("rfid", "t5577")
            _, said = self.step()
            words = self.look_at("rfid", "t5577").split()
            if what == "and a password":
                password = words[7]
                self.tell("the chip waits for a password", int(words[0], 16) & 0x10 != 0, " ".join(words))
            if "{" in wanted:
                wanted = wanted.format(password=password)
            self.tell(what, said.strip() == wanted, said.strip())
        self.tell("nothing changes on it", before.split() == words, " ".join(words))
        self.judge_question("a T5577 is asked for its first block", ask_t5577, is_alone=True)

        self.step("back")
        # Word 4 wants a login before each write (EM4305, version 6.0, the word of the configuration).
        words = dict(word.split("=") for word in fields["em4305"].split())
        locked = int(words["4"], 16) | 1 << 20
        self.lay_chip("em4305", f"0 0 11223344 0 {locked:X} {words['5']} {words['6']}")
        _, said = self.step()
        self.tell("the card of an EM4305 that wants its password", said.strip() == "EM4100 5800856402", said.strip())
        before = self.look_at("rfid", "em4305")
        _, said = self.step()
        self.tell("it takes no other one", said.strip() == "NoChange", said.strip())
        self.tell("and nothing changes on it", before == self.look_at("rfid", "em4305"))
        # A zero, 100 and its parity, and then the place 4 from its lowest bit, with two zeros and a parity.
        self.judge_question("an EM4305 is asked for its word 4", [8000, *for_em4305("0" "1001" "0010" "00" "1")])
        _, said = self.step("back")
        self.tell("Back", said.strip() == "stopped", said.strip())
        self.ask("qom-set /machine/rfid tag none")
        self.ask("qom-set /machine/rfid reader on")

    def judge_question(self, name: str, wanted: Pulses, is_alone: bool = False) -> None:
        """Whether these gaps are in what the field did, each edge counted from the first gap."""
        field = joined([turn.carrier(1) for turn in self.played(1)])
        gaps = [pulse * BEATS for pulse in wanted]
        best = None
        for at in range(1, len(field) - len(gaps) + 2):
            if field[at - 1] < gaps[0] or field[at] > 0:
                continue
            here = there = off = 0
            for one, other in zip(field[at:], gaps[1:]):
                here, there = here + abs(one), there + abs(other)
                off = max(off, abs(here - there))
            best = off if best is None else min(best, off)
        lows = len([1 for pulse in field if pulse < 0])
        wanted_lows = len([1 for pulse in gaps if pulse < 0])
        self.tell(name, best is not None and best <= 256 and (not is_alone or lows == wanted_lows),
                  f"{wanted_lows} gaps of {lows}, the furthest edge is off by {best} beats of 256")

    PARTS = {
        "hear-infrared": hear_infrared,
        "hear-too-late": hear_too_late,
        "hear-subghz": hear_subghz,
        "hear-ask": lambda self: self.hear_cards("ASK"),
        "hear-psk": lambda self: self.hear_cards("PSK"),
        "hear-keys": hear_talking_keys,
        "ask-a-key": ask_a_key,
        "be-a-key": be_a_key,
        "find-a-reader": find_a_reader,
        "send-infrared": send_infrared,
        "send-subghz": send_subghz,
        "write-a-card": write_a_card,
        "be-a-card": be_a_card,
        "be-a-key-that-talks": be_a_key_that_talks,
        "stop-halfway": stop_halfway,
        "learn-and-send": learn_and_send,
        "copy-a-card": copy_a_card,
        "copy-with-the-jobs": copy_with_the_jobs,
        "lock-with-the-jobs": lock_with_the_jobs,
    }

    def try_all(self, parts: list[str]) -> None:
        self.until(lambda report: report.pictures > 2, "the first pictures")
        for number, (name, part) in enumerate(self.PARTS.items(), 1):
            if not parts or name in parts:
                print(f"{name}", flush=True)
                part(self)
                self.leave()
            else:
                self.touch("right")
                self.until(lambda report, number=number: report.trial == number + 1, "the next trial")
        self.check()


def talking_keys() -> Iterator[tuple[str, str, Pulses]]:
    """The keys that say their number by themselves: which one, what a decoder makes of it, and the pulses of one round."""
    parts = {name: dict(fields) for name, fields in golden("ibutton/signals")}
    for name, fields in parts.items():
        heard = parts.get(f"{name}, as it is sent", {}).get("heard")
        if "sent" in fields and heard and heard != "nothing":
            kind, number = heard.split()
            pulses = unpack(fields["sent"])
            # Of a Metakom it has the start of the next round too, and the gap before the first one, which is in its end.
            round_ = pulses[1 : 1 + 2 * 35] if kind == "Metakom" else pulses
            yield name, f"{kind} {bytes.fromhex(number).hex(' ').upper()}", round_


def with_highest_bit(message: str) -> str:
    """Every command of RC5X has its highest bit. Upstream does not say so."""
    name, address, command, *repeat = message.split()
    if name == "RC5X":
        command = f"0x{int(command, 16) | 0x40:X}"
    return " ".join([name, address, command, *repeat])


def whole_round(text: str) -> Pulses:
    """Of a card, which goes from its end to its start."""
    round_ = joined(unpack(text))
    if (round_[0] > 0) == (round_[-1] > 0):
        round_[0] += round_.pop()
    return round_


def card_of_each() -> dict[str, tuple[str, dict[str, str]]]:
    """One card of each protocol by its name: what it is by itself, and how it is heard."""
    known = {name: dict(fields) for name, fields in golden("lfrfid/cards")}
    cards: dict[str, tuple[str, dict[str, str]]] = {}
    for name, fields in golden("lfrfid/decode"):
        if name in known:
            cards.setdefault(name.split()[0], (name, known[name] | dict(fields)))
    return cards


def as_sent(fields: dict[str, str]) -> tuple[Pulses, Pulses]:
    """How a card begins for a reader, and its round. Some have rounds that are not all the same, as a bit of theirs is no
    whole number of waves."""
    round_ = [8 * pulse for pulse in whole_round(fields["round"])] if "round" in fields else []
    return [8 * pulse for pulse in without_ends(unpack(fields.get("round") or fields["first_round"]))], round_


def begins_as(loads: Pulses, first: Pulses) -> bool:
    """Looks at the ones that were there before the reader."""
    count = len([1 for at in range(len(first)) if sum(map(abs, first[: at + 1])) < 1000 * (AHEAD[0] - 5)])
    # Of a round, the first pulse is one with the end of the last, and some of ours begin a pair before that.
    return any(loads[skip + 1 : skip + count - 1] == first[1 : count - 1] for skip in (0, 2))


def begins_with(blocks: list[str], wanted: list[str]) -> bool:
    return [int(block, 16) for block in blocks[: len(wanted)]] == [int(block, 16) for block in wanted]


def sent(words: dict[str, str]) -> str:
    """The bits of the card of an EM4305, the first one first."""
    return "".join(f"{int(word, 16):032b}"[::-1] for at, word in sorted(words.items()) if at != "4")


def for_em4305(bits: str) -> Pulses:
    """From the gap that opens a command: a zero is a gap, and a one is 32 more waves of the field, as in what Momentum
    sends."""
    row, on = [-440], 144
    for bit in bits:
        if bit == "1":
            on += 256
        else:
            row += [on, -184]
            on = 144
    return row


def off_round(heard: Pulses, round_: Pulses) -> int | None:
    """How far the pulses are off at most from a signal that goes round and round, wherever it began."""
    if len(heard) < 2 * len(round_):
        return None
    best = None
    for start in range(len(round_)):
        if (heard[0] > 0) != (round_[start] > 0):
            continue
        off = 0
        for at, pulse in enumerate(heard):
            off = max(off, abs(pulse - round_[(start + at) % len(round_)]))
            if off > 1:
                break
        else:
            best = off if best is None else min(best, off)
    return best


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("parts", nargs="*", metavar="PART", choices=[[], *Signals.PARTS], help=", ".join(Signals.PARTS))
    given = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="signals-test-") as folder:
        os.environ["OXIFLIPPER_TIMER_TRACE"] = str(Path(folder) / "trace")
        try:
            with Signals(given.firmware.resolve(), given.emulator.resolve()) as trial:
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
