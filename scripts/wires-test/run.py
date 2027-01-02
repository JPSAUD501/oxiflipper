#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Gives the pins on top to apps from their packages in the emulator, with firmware/examples/wires_test.rs.

    cargo apps --example wires_test
    run.py target/thumbv7em-none-eabihf/release/examples/wires_test EMULATOR

EMULATOR is a folder that scripts/emulator/setup.sh made. It needs mkfs.vfat and mtools, for the card with what drives the
pins for an app. Two apps use each pin and bus against chips of the emulator, and are dropped halfway through each. Another
one asks for what no app may. What the pins do is what the emulator says of them.

It ends with 0 when all was as expected, 1 when something was not, and 4 when the emulator did not run it. The last parts
run it again with a clock that counts instructions, for what is exact to the microsecond, and say how long others waited
for a turn at most.
"""

import argparse
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "header-test"))
sys.path.insert(0, str(Path(__file__).parent.parent / "emulator"))
from run import FAULTS, PATIENCE, Console, fault
from trial import NoEmulator

PINS = ("PA7", "PA6", "PA4", "PB3", "PB2", "PC3", "PC1", "PB14")
"""Those that are at rest when nobody has them. The console has TX and RX, a module may call on C0, and the other two are
those of a debug probe."""
"""A made-up number whose last byte is right."""
LONGEST = 4_000
"""For how many microseconds one may keep others waiting here. The display wants a turn each 8 ms. Most of it is the screen of
the app, which is drawn once more when something takes a key, to see what that key does there."""


class Wires(Console):
    def plug_in(self) -> None:
        self.usart, self.lpuart = (self.connect(port) for port in self.ports)
        for _ in range(PATIENCE):
            self.usart.say(b"leave\n")
            if self.usart.until(b"\n", 2):
                self.usart.forget()
                self.free = self.tell("free")
                return
        raise NoEmulator(f"it does not answer.\n{self.said.read_text(errors='replace')}")

    def open(self, app: str = "wires") -> None:
        self.judge(app, self.tell(app), "open")

    def leave(self) -> None:
        self.judge("the app closes", self.tell("leave"), "left")
        self.rests()

    def rests(self) -> None:
        """Nothing is left of the app: not on the pins, and not in the arena."""
        busy = [line for line in map(self.pin, PINS) if "analog" not in line]
        self.judge("every pin rests, and the memory is free", f"{busy} {self.tell('free')}", re.escape(f"[] {self.free}"))

    def do(self, line: str, expected: str = "ok") -> None:
        self.judge(line, self.tell(f"do {line}"), expected)

    def hears(self, expected: str) -> None:
        """What the app hears, until it is so."""
        limit, got = time.monotonic() + PATIENCE / 2, ""
        while time.monotonic() < limit and not re.fullmatch(expected, got):
            got = self.tell("heard")
            time.sleep(0.1)
        self.judge("  it hears", got, expected)


def make_card(path: Path, pieces: Path | None) -> Path:
    calls = [
        ("truncate", "-s", "64M", path),
        ("mkfs.vfat", "-F", "32", "-s", "1", path),
        ("mmd", "-i", path, "::oxiflipper", "::oxiflipper/parts"),
    ]
    if pieces:
        calls.append(("mcopy", "-i", path, *pieces.glob("*.piece"), "::oxiflipper/parts"))
    for call in calls:
        subprocess.run(call, check=True, stdout=subprocess.DEVNULL)
    return path


def brought(trial: Wires) -> None:
    print("What drives the pins comes from the card")
    trial.open()
    trial.expect("leaves 24000", "ok")
    trial.do("drive A7 high", re.escape("no: Missing(Memory)"))
    trial.expect("frees", "ok")
    trial.do("drive A7 high")
    trial.judge("the emulator sees it", trial.pin("PA7"), r".*output.*high.*")
    trial.leave()


def missing(trial: Wires) -> None:
    print("It is not on the card")
    trial.open()
    for _ in range(2):
        trial.do("drive A7 high", re.escape("no: Missing(Driver)"))
    trial.leave()


def may(trial: Wires) -> None:
    print("What it takes")
    trial.open("wires without")
    for line in ["watch A4 up", "i2c 100000", "drive A7 high", "on"]:
        trial.do(line, re.escape("no: NotAllowed(Right(Pins))"))
    trial.leave()
    trial.open()
    for line in ["drive A7 high", "spi 1000000 8", "serial open second 9600 8N1", "on"]:
        trial.expect(f"try {line}", re.escape("no: NotAllowed(Key)"))
    trial.expect("try serial listen second 9600 8N1", "ok")
    trial.expect("try write second no", re.escape("no: NotAllowed(Key)"))
    trial.expect("try watch A4 up", "ok")
    trial.do("drive A7 high")
    trial.expect("try drive A6 low", "ok")
    trial.do("spi 1000000 8", re.escape("no: InUse(App(Pins))"))
    trial.do("stop pins")
    trial.do("spi 1000000 8")
    trial.do("serial open second 9600 8N1")
    trial.do("drive B2 high")
    trial.do("watch C3 down")
    trial.expect("lock", "ok")
    trial.judge("the lock lets go of what a key began", trial.pin("PB2") + trial.pin("PA7"), r".*analog.*analog.*")
    trial.hears(r"Ended\(Pins, Stopped\) Ended\(Spi, Stopped\) Ended\(Serial, Stopped\)")
    for line in ["drive A7 high", "watch A4 up", "level C3"]:
        trial.do(line, re.escape("no: NotAllowed(Locked)"))
    trial.expect("unlock", "ok")
    trial.expect("try drive B2 high", re.escape("no: NotAllowed(Key)"))
    trial.expect("try level C3", "Low ok")
    trial.leave()


def pins(trial: Wires) -> None:
    print("Pins")
    trial.open()
    trial.do("watch A4 down")
    for level in ["high", "low"]:
        trial.emu("gpio", "PA4", level)
    trial.hears("A4:High A4:Low")
    trial.do("level A4", "Low ok")
    trial.do("watch A7 up")
    trial.emu("gpio", "PA7", "low")
    trial.hears("A7:Low")
    trial.do("stop pins")
    trial.emu("gpio", "free")

    trial.emu("gpio", "PC3", "1.5V")
    trial.do("volts C3", "1500 mV ok")
    trial.emu("gpio", "free")
    trial.do("volts B3", "no: NotPossible")

    trial.do("drive A7 high")
    trial.judge("the emulator sees it", trial.pin("PA7"), r".*output.*high.*")
    trial.do("volts A7", r"(2500|3300) mV ok")
    trial.do("drive A6 low")
    trial.do("oppose A7 A6")
    for level, other in [("low", "high"), ("high", "low")]:
        trial.do(f"set A7 {level}")
        trial.judge("the other one is what it is not", trial.pin("PA6"), rf".*{other}.*")
    trial.do("drive A4 high open up")
    trial.judge("the emulator sees it", trial.pin("PA4"), r".*open drain.*high.*")
    trial.do("release A6")
    trial.judge("only that one rests", trial.pin("PA6") + trial.pin("PA7"), r".*analog.*output.*")
    trial.do("sound A7", "no: NotPossible")

    trial.do("wave A7 38000 330000", r"3[78]\d\d\d Hz ok")
    trial.judge("the emulator sees it", trial.pin("PA7"), r".*38 kHz, high 3[23].*")
    trial.do("wave A7 1000 500000", "1000 Hz ok")
    trial.judge("the emulator sees it", trial.pin("PA7"), r".*1 kHz, high 50 %.*")
    trial.do("set A7 high")
    trial.judge("it is a level again", trial.pin("PA7"), r".*output.*high.*")
    trial.do("drive A4 low")
    trial.do("wave A4 1000 500000", "1000 Hz ok")
    trial.do("wave B2 1000 500000", "no: NotPossible")
    trial.do("stop pins")

    # The other side holds the pin that is read.
    trial.do("drive A7 low")
    trial.do("drive A6 low")
    for level, word in [("high", "ffffffff"), ("low", "00000000")]:
        trial.emu("gpio", "PA4", level)
        trial.do("shift A7 100000 w A6 8 5a r A4 32", f"{word} ok")
    trial.judge("the clock rests high", trial.pin("PA7"), r".*output.*high.*")
    trial.do("shift A7 1000 w A6 32 1 r A6 1", r"0000000[01] ok")
    trial.do("shift A7 1 w A6 32 1", "no: NotPossible")
    trial.emu("gpio", "free")
    trial.leave()


def rows(trial: Wires) -> None:
    print("Rows of pulses and of bits")
    trial.open("rows")
    # These two have no line for their edges. A timer looks at them so often that this computer cannot follow by its clock.
    trial.do("listen A6 none 20000")
    for level in ["high", "low", "high"]:
        trial.emu("gpio", "PA6", level)
    trial.hears(r"(A6:([-+]\d+)+ |A6:silence |A4:\w+ )+A6:silence")
    trial.do("ask B3 1000 5000")
    trial.hears(r"(A\S+ )*B3:silence")
    trial.do("stop pins")
    trial.emu("gpio", "free")

    for line in ["drive A7 high", "drive A6 low", "oppose A7 A6", "pulses A7 3 1000 2000 1000 500"]:
        trial.do(line)
    trial.hears("A7:over")
    trial.judge("it stays as the last one left it", trial.pin("PA7") + trial.pin("PA6"), r".*PA7.*low.*PA6.*high.*")
    trial.do("many A7 once")
    trial.hears("A7:over")
    trial.do("pulses A7 held 200 300")
    trial.judge("it goes on", trial.tell("heard"), "")
    trial.expect("up", "ok")
    trial.hears("A7:over")
    trial.do("drive B2 high")
    trial.do("pulses A7 stopped 200 300")
    trial.do("bits B2 300 170", re.escape("no: InUse(App(Pins))"))
    trial.do("set A7 low")
    trial.do("bits B2 300 170")
    trial.hears("B2:over")
    # The shortest that there are.
    trial.do("pulses A7 1000 1 1")
    trial.hears("A7:over")
    trial.expect("taken 20000 2 pulses A7 stopped 100 100", "ok, and it was given")
    trial.hears(re.escape("Lost(Pins, InUse(Other))"))
    trial.expect("other-ends", "ok")
    trial.leave()


def buses(trial: Wires) -> None:
    print("I2C and SPI")
    trial.open()
    trial.expect("try i2c 100000", "ok")
    # The currents of an LP5562 after a reset, and one of its registers that keeps what it is given.
    trial.do("talk 30 w05 r2", "afaf ok")
    trial.do("talk 30 w02 wa5")
    trial.do("talk 30 w02 r1", "a5 ok")
    trial.do("talk 30 w02 r1 w05 r1 r1 w02 r1", "a5 af af a5 ok|a5 af .. a5 ok")
    trial.do("talk 30 w")
    trial.do("talk 31 w", re.escape("no: Missing(Chip)"))
    trial.do("talk 30 w0 w1 w2 w3 w4 w5 w6 w7 w8", "what.|no: NotPossible")
    trial.do("watch C0 none", re.escape("no: InUse(App(I2c))"))
    trial.do("stop i2c")
    trial.emu("gpio", "PC0", "low")
    trial.do("i2c 100000", "no: Damaged")
    trial.emu("gpio", "free")

    trial.do("overhear")
    levels = {"PC0": 1, "PC1": 1}
    trial.emu("gpio", "PC0", "high")
    trial.emu("gpio", "PC1", "high")

    def put(pin: str, level: int) -> None:
        if levels[pin] != level:
            trial.ask(f"qom-set /machine header {pin}={level}")
            levels[pin] = level
            # An emulator that is busy looks at a pin late, and by then the next change may be there.
            time.sleep(0.005)

    put("PC1", 0)
    for bit in [1, 0, 1, 0, 0, 0, 0, 1, 0]:
        put("PC0", 0)
        put("PC1", bit)
        put("PC0", 1)
    put("PC0", 0)
    put("PC1", 0)
    put("PC0", 1)
    put("PC1", 1)
    trial.hears(r"Start Byte \{ byte: 161, is_taken: true \} Stop")
    trial.emu("gpio", "free")
    trial.do("stop i2c")

    trial.do("spi 1000000 8")
    trial.do("swap f000f100", "..00..14 ok")
    trial.do("exchange f1 1", "14 ok")
    trial.do("long", "600 of 600 ok")
    trial.judge("the chip is not chosen any more", trial.pin("PA4"), r".*output.*high.*")
    trial.do("spi 1000000 16 A4")
    trial.do("swap 00f000f1", "00..14.. ok")
    trial.do("swap 00", "no: NotPossible")
    trial.do("follow 1000000 8", "no: NotPossible")
    trial.leave()


def serial(trial: Wires) -> None:
    print("Serial ports")
    wire = trial.lpuart
    trial.open()
    trial.do("serial open second 115200 8N1 A4")
    trial.judge("the emulator sees it", trial.part("LPUART1"), r".* 115200 baud, 8N1;.*")
    trial.judge("the other side may talk", trial.pin("PA4"), r".*low.*")
    wire.forget()
    trial.do("write second ping", "4 ok")
    trial.judge("it says that", wire.until(b"ping").decode(), "ping")
    trial.hears("1:sent")
    trial.judge("the other side may talk again", trial.pin("PA4"), r".*low.*")
    trial.do("level A4", "no: NotPossible")
    wire.say(b"pong")
    trial.hears("(1:[0-9a-f]+ )*(1:pause ?)+")
    trial.do("write second 1000", r"\d+ ok")
    trial.hears("1:sent")
    came = b""
    while wire.hear(1):
        came, wire.came = came + wire.came, b""
    trial.judge("all that it took is out", str(200 < len(came) and came == (bytes(range(256)) * 4)[: len(came)]), "True")
    for kind, name in FAULTS.items():
        trial.do("level A4", "no: NotPossible")
        fault(trial, kind)
        wire.say(b"?")
        trial.hears(rf".*(1:{name}|Broken\(Serial, 1\)).*" if name == "Missed" else rf".*1:{name}.*")
    trial.do("serial open second 9600 7E2")
    trial.judge("the emulator sees it", trial.part("LPUART1"), r".* 9600 baud, 7E2;.*")
    trial.do("serial talk second 4000000 8N1")
    trial.do("watch C0 down")
    trial.do("close second")
    trial.do("write second no", re.escape("no: NotAllowed(Key)"))
    trial.do("serial open main 9600 8N1", re.escape("no: InUse(Other)"))
    trial.leave()


def power(trial: Wires) -> None:
    print("5 V")
    trial.open()
    trial.expect("try is-on", "false ok")
    trial.do("on")
    trial.do("is-on", "true ok")
    trial.do("restart 1500")
    trial.do("is-on", "false ok")
    time.sleep(3)
    trial.do("is-on", "true ok")
    trial.expect("lock", "ok")
    trial.expect("unlock", "ok")
    trial.do("is-on", "true ok")
    trial.do("stop power")
    trial.do("is-on", "false ok")
    trial.do("on")
    trial.leave()
    trial.open()
    trial.do("is-on", "false ok")
    trial.leave()


def others(trial: Wires) -> None:
    print("Somebody else needs a pin more")
    trial.open()
    lost = r"{}, and it was given"
    # What drives the pins is there from then on.
    trial.do("watch A4 none")
    trial.do("stop pins")
    for line, pin, part in [
        ("drive A7 high", 2, "Pins"),
        ("spi 1000000 8", 4, "Spi"),
        ("i2c 100000", 16, "I2c"),
        ("serial open second 9600 8N1", 15, "Serial"),
    ]:
        trial.expect(f"taken 20000 {pin} {line}", lost.format("ok"))
        trial.hears(rf".*Lost\({part}, InUse\(Other\)\)")
        trial.do(line, re.escape("no: InUse(Other)"))
        trial.expect("other-ends", "ok")
    # In the middle of what the app waits for.
    trial.do("drive A7 low")
    trial.expect("taken 5000 2 shift A7 1000 w A7 32 0 w A7 32 0", lost.format(re.escape("no: InUse(Other)")))
    trial.expect("other-ends", "ok")
    trial.do("spi 250000 8")
    trial.expect("taken 100 4 long", r"\d+ of 600 (no: InUse\(Other\)|no: NotAllowed\(Key\)|ok), and it was given")
    trial.expect("other-ends", "ok")
    trial.leave()

    module = trial.start("expansion", "--port", "lpuart", "--for", "12")
    trial.wait(lambda: "off" not in trial.part("LPUART1"))
    time.sleep(2)
    trial.open()
    trial.do("i2c 100000", re.escape("no: InUse(Module)"))
    trial.tell("leave")
    module.communicate(timeout=60)
    trial.wait(lambda: "off" in trial.part("LPUART1"))
    trial.rests()


def halfway(trial: Wires) -> None:
    print("Dropped halfway")
    jobs = [
        (["drive A7 low"], "shift A7 20000 w A7 32 5 w A7 32 5 w A7 32 5"),
        (["drive A7 low", "drive A6 high", "oppose A7 A6"], "many A7 stopped"),
        (["drive B2 low"], "bits B2 1000 85"),
        (["i2c 10000"], "talk 30 w05 r200"),
        (["spi 250000 8"], "long"),
        (["serial open second 9600 8N1 A4"], "write second 1000"),
        (["listen A4 up 1000"], "ask B3 50000 1000"),
        ([], "wave A7 1000 500000"),
        ([], "on"),
    ]
    for before, last in jobs:
        app = "rows" if last.startswith(("many", "bits")) else "wires"
        for wait in [0, 200, 1_000, 5_000]:
            trial.judge(app, trial.tell(app), "open")
            for line in before:
                trial.tell(f"do {line}")
            trial.judge(f"{last}, for {wait} us", trial.tell(f"half {wait} {last}"), "left")
            trial.rests()


def greedy(trial: Wires) -> None:
    print("One that asks for what no app may")
    no_key = re.escape("NotAllowed(Key) ")
    trial.open("greedy")
    trial.expect("try begun by nobody", f"({no_key}){{13}}NotAllowed\\(Key\\)")
    trial.do("another part", f"ok {no_key}{no_key}{no_key}" + re.escape("NotAllowed(Key)"))
    trial.do("too much", "ok (NotPossible ?){17}")
    trial.do("endless pieces", re.escape("ok NotPossible after 16 Missing(Memory) and then"))
    trial.do("half a row", "ok ok ok ok")
    trial.do("half a transfer", re.escape("InUse(App(Pins)) NotAllowed(Key)"))
    trial.leave()

    trial.open("greedy")
    trial.do("half a transfer", "ok ok")
    # The app has nothing to say for itself then, so the firmware does not wait for the rest.
    trial.judge("the chip is not chosen any more", trial.pin("PA4"), r".*high.*")
    trial.leave()

    for line, expected in [
        ("shortest bits", "ok NotPossible"),
        ("ask forever", "Hung"),
        ("no such request", "Nonsense"),
        ("no such pin", "Nonsense"),
        ("a row that is longer than the message", "Nonsense"),
        ("more than the request", "Nonsense"),
        ("nothing", "Nonsense"),
    ]:
        trial.open("greedy")
        trial.do(line, expected)
        trial.leave()
    # What the firmware does for an app takes nothing from the time that the app has. So one that is always busy with that
    # goes on until it is closed.
    for line in ["shift forever", "ask forever", "endless pieces"]:
        trial.open("greedy")
        trial.expect(f"half 300000 {line}", "left")
        trial.rests()


def longest(trial: Wires) -> None:
    print("How long others waited for a turn")
    wires = [
        ([], "volts C3"),
        (["drive A7 low"], "shift A7 100000 w A7 32 5 w A7 32 5 w A7 32 5 w A7 32 5 w A7 32 5 w A7 32 5"),
        (["drive A7 low"], "shift A7 1000000 w A7 32 5 r A7 32 w A7 32 5 r A7 32 w A7 32 5 r A7 32"),
        ([], "stop pins"),
        (["i2c 100000"], "talk 30 w05 r2"),
        (["spi 1000000 8"], "swap f000f100"),
        ([], "long"),
        (["serial open second 115200 8N1"], "write second 1000"),
        ([], "on"),
    ]
    for app, jobs in [
        ("rows", [(["drive A7 low"], "many A7 once"), ([], "bits A7 1000 85")]),
        ("wires", wires),
    ]:
        trial.open(app)
        for before, last in jobs:
            for line in before:
                trial.tell(f"do {line}")
            trial.tell("late")
            trial.tell(f"do {last}")
            # What it began goes on by itself.
            trial.tell("heard")
            late = int(trial.tell("late"))
            trial.judge(f"{last}: {late} us, at most {LONGEST}", str(late <= LONGEST), "True")
        trial.tell("leave")
    for line in ["shortest pulses", "shortest bits", "endless pieces", "shift forever", "ask forever"]:
        trial.tell("greedy")
        trial.tell("late")
        trial.tell(f"half 100000 {line}")
        late = int(trial.tell("late"))
        trial.judge(f"{line}: {late} us, at most {LONGEST}", str(late <= LONGEST), "True")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    parts = [brought, may, pins, buses, serial, power, others, halfway, greedy]
    held, count = True, 0
    firmware = given.firmware.absolute()
    scratch = tempfile.TemporaryDirectory(prefix="wires-test-")
    whole = make_card(Path(scratch.name) / "whole.img", firmware.with_name(firmware.name + ".pieces"))
    empty = make_card(Path(scratch.name) / "empty.img", None)
    try:
        for parts, counts, card in [(parts, False, whole), ([rows, longest], True, whole), ([missing], False, empty)]:
            with Wires(firmware, given.emulator.absolute(), counts, card) as trial:
                trial.plug_in()
                for part in parts:
                    part(trial)
                    if why := trial.fault():
                        trial.judge("the chip goes on", why, "")
                held, count = held and trial.held, count + trial.count
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4
    print(f"{count} asked, {'all as expected' if held else 'and not all as expected'}")
    return 0 if held else 1


if __name__ == "__main__":
    sys.exit(main())
