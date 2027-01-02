#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Puts the jobs of the pins on trial in the emulator, over the drivers of the header, with firmware/examples/pins_test.rs.

    OXIFLIPPER_NO_STORE=1 CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo firmware --example pins_test
    run.py target/thumbv7em-none-eabihf/release/examples/pins_test [STEP...]

It presses the keys that a person presses, and reads the sentences that the person reads. The other side of each pin is the
emulator's: chips on I2C, a key, a module that calls, what is on the serial ports, a cable, and pins held
from outside. What the pins do is what the emulator says of them. Too much current on 5 V and a reader of doors are two
things that it does not have, so there the example says what the charger would, and pulls the wires of the reader itself.

It ends with 0 when all was as expected, 1 when something was not, and 4 when the emulator did not run it. The emulator is
the one of scripts/emulator/setup.sh, or the one that OXIFLIPPER_EMULATOR names.
"""

import argparse
import importlib.util
import re
import struct
import sys
import time
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(SCRIPTS / "header-test"), str(SCRIPTS / "emulator")]
from run import PATIENCE  # noqa: E402
from trial import NoEmulator  # noqa: E402

spec = importlib.util.spec_from_file_location("bridge", SCRIPTS / "bridge-test/run.py")
bridge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bridge)

KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "ok": "ret", "back": "backspace"}
MARK = b"oxi pins test 1\0"
HEAD = struct.Struct("<III4II")
PAGES = {"screen": 2048, "answer": 256, "gave": 2560}
"""How much each page has room for, in the order of the memory. A length of four bytes is before each."""
SIZE = HEAD.size + sum(4 + room for room in PAGES.values())


def message(*fields: tuple[int, int | bytes | str]) -> bytes:
    """A protobuf message with these numbers and values."""

    def number(value: int) -> bytes:
        low, high = value & 127, value >> 7
        return bytes([low | 128]) + number(high) if high else bytes([low])

    said = b""
    for place, value in fields:
        if isinstance(value, int):
            said += number(place << 3) + number(value)
        else:
            value = value.encode() if isinstance(value, str) else value
            said += number(place << 3 | 2) + number(len(value)) + value
    return said


class Bench(bridge.Bench):
    CHIPS = ("--i2c", "lp5562@0x30", "--i2c", "bq27220@0x55")

    def __init__(self, firmware: Path):
        self.at = None
        super().__init__(firmware)

    def plug_in(self) -> None:
        self.usart, self.lpuart = (self.connect(port) for port in self.ports)
        limit = time.monotonic() + PATIENCE * 2
        while time.monotonic() < limit:
            if (found := self.find(MARK)) and struct.unpack_from("<2I", found[1], 8)[0] > 0:
                self.at = found[0]
                return
            time.sleep(0.2)
        raise NoEmulator(f"it does not start: {self.fault()}\n{self.said.read_text(errors='replace')}")

    def report(self) -> dict[str, object]:
        """What is there now, and not while it is written."""
        file = Path(self.scratch.name) / "report"
        while True:
            self.ask(f'pmemsave {self.at} {SIZE} "{file}"')
            memory = file.read_bytes()
            file.unlink()
            _, done, version, *sizes, self.stack_left = HEAD.unpack_from(memory)
            if version % 2 == 0:
                break
        report, at = {"done": done, "sizes": sizes}, HEAD.size
        for name, room in PAGES.items():
            length = int.from_bytes(memory[at : at + 4], "little")
            report[name] = memory[at + 4 :][:length].decode(errors="replace")
            at += 4 + room
        return report

    def tell(self, line: str) -> str:
        """What no key can do."""
        number = self.report()["done"] + 1
        self.write([(self.at + SIZE, line.encode() + b"\0"), (self.at, number.to_bytes(4, "little"))])
        self.wait(lambda: self.report()["done"] == number)
        report = self.report()
        return report["answer"] if report["done"] == number else "it does not answer"

    def press(self, *keys: str, ms: int = 60) -> None:
        for key in keys:
            self.ask(f"sendkey {KEYS[key]} {ms}")
            time.sleep(0.15 + ms / 1000)

    def screen(self) -> str:
        return self.report()["screen"]

    def shows(self, what: str, expected: str) -> str:
        """Waits until the screen says this somewhere."""
        self.wait(lambda: re.search(expected, self.screen()) is not None)
        screen = self.screen()
        found = re.search(expected, screen)
        self.judge(what, found[0] if found else screen, expected if found else f".*{expected}.*")
        return screen

    def agent(self, line: str) -> str:
        """What the person is not asked for, and which waits ten seconds after a key that stopped something."""
        limit = time.monotonic() + PATIENCE
        while (answer := self.tell(line)) == "Err(StoppedByPerson)" and time.monotonic() < limit:
            time.sleep(0.5)
        return answer

    def program(self, what: str, operation: int, *fields: tuple[int, int | bytes | str]) -> None:
        self.judge(what, self.agent(f"ask {message((operation, message(*fields))).hex()}"), r"Ok\(\(\)\)")

    def gives(self, what: str, expected: str) -> None:
        self.wait(lambda: self.report()["gave"] != "")
        self.judge(what, self.report()["gave"], expected)

    def open(self, name: str) -> None:
        """The screen with this name, and nothing of the one before it."""
        limit = time.monotonic() + PATIENCE
        # The screens of the steps before are still below, and only so many fit.
        while (answer := self.agent(f"open {name}")) == "Err(TooManyOpen)" and time.monotonic() < limit:
            self.press("back")
        self.judge(f"{name} opens", answer, r"Ok\(\(\)\)")
        time.sleep(0.5)

    def rests(self, what: str, *pins: str) -> None:
        for name in pins:
            self.wait(lambda name=name: "analog" in self.pin(name))
            self.judge(f"{what}, {name} rests", self.pin(name), ".*analog.*")


def control(trial: Bench) -> None:
    print("One pin")
    trial.open("pins.pin")
    trial.judge("nothing before a key", trial.pin("PA7"), ".*analog.*")
    trial.press("ok", ms=900)
    trial.rests("OK that came up", "PA7")
    time.sleep(1)
    trial.press("up")
    trial.judge("Up keeps it high", trial.pin("PA7"), ".*output high")
    trial.expect("other 2", '"GPIO" has it')
    trial.press("back")
    trial.rests("Back", "PA7")

    trial.press("up")
    trial.expect("other 2 over", "ok")
    trial.shows("somebody else took it", "In use")
    trial.rests("then", "PA7")
    trial.shows("the question", "Use here")
    trial.expect("others", "waits False, has True, cable None|waits false, has true, cable None")
    trial.expect("leave", "ok")
    trial.press("back")

    print("Reading it")
    trial.emu("gpio", "PA7", "low")
    trial.press("down", "down", "down", "ok")
    trial.shows("it reads", "Level: Low")
    for level in ("high", "low", "high"):
        trial.emu("gpio", "PA7", level)
    trial.shows("each change counts", "Changes: 3")
    trial.shows("the level", "Level: High")
    trial.shows("the end of the scale", r"Voltage: 2\.5\+\s?V")
    trial.emu("gpio", "PA7", "1.25V")
    trial.shows("its volts", r"Voltage: 1\.2[45]\s?V")
    trial.emu("gpio", "free")
    trial.press("back")
    trial.rests("Back", "PA7")

    print("A wave")
    trial.press("down", "ok")
    time.sleep(1)
    trial.judge("nothing before OK", trial.pin("PA7"), ".*analog.*")
    trial.press("ok")
    trial.wait(lambda: "PWM" in trial.pin("PA7"))
    trial.judge("on the pin", trial.pin("PA7"), ".*TIM1: 1 kHz, high 50 % .*")
    trial.press("down", "down", "right")
    trial.wait(lambda: "55 %" in trial.pin("PA7"))
    trial.judge("another pulse", trial.pin("PA7"), ".*TIM1: 1 kHz, high 55 % .*")
    trial.press("back")
    trial.rests("Back", "PA7")


def asked(trial: Bench) -> None:
    print("What a program asks for")
    # Long enough for three orders to the emulator, each of which takes up to half a second on a busy computer.
    trial.program("B2 for a while", 243, (1, 6), (3, 4000))
    for level in ("high", "low", "high"):
        trial.emu("gpio", "PB2", level)
    trial.gives("each stay is there", r"Ok\(\(\)\) .*changes: 3.*us: \d+.*us: \d+.*us: \d+.*")
    trial.emu("gpio", "free")
    trial.program("two pins for a while", 241, (1, "2 5"), (2, "3"), (6, 3000))
    trial.wait(lambda: "output low" in trial.pin("PA6"))
    said = [" ".join(trial.pin(name).split()[2:]) for name in ("PA7", "PB3", "PA6")]
    trial.judge("the pins", ", ".join(said), "output high, output high, output low")
    trial.gives("and its end", r"Ok\(\(\)\).*shorted: 0.*")
    trial.rests("after it", "PA7", "PB3", "PA6")


def chips(trial: Bench) -> None:
    print("Chips on I2C")
    trial.open("pins.chips")
    trial.shows("the driver of LEDs", "30")
    trial.shows("and the gauge", "55")
    trial.press("back")
    trial.rests("Back", "PC1", "PC0")
    trial.program("a register is written", 247, (1, 0x30), (2, 2), (3, 1), (4, bytes([7, 8, 9])))
    trial.gives("all of it", r"Ok\(\(\)\).*written: 3.*")
    trial.program("and read", 246, (1, 0x30), (2, 2), (3, 1), (4, 3))
    trial.gives("the same", r"Ok\(\(\)\).*data: \[7, 8, 9\].*")
    trial.program("one that is not there", 246, (1, 0x20), (3, 1), (4, 8))
    trial.gives("no answer", r"Err\(NotFound\).*")


def monitor(trial: Bench) -> None:
    print("The serial monitor")
    trial.open("pins.monitor")
    trial.shows("it waits", "13 RX")
    trial.usart.forget()
    trial.usart.say(b"hello\r\n")
    trial.shows("what came", "hello")
    trial.expect("other 13 over", "ok")
    trial.shows("somebody else took it", "In use")
    trial.expect("leave", "ok")
    trial.press("back", "back")
    trial.usart.hear(0.5)
    trial.judge("it sent nothing", trial.usart.came.decode(), "")
    trial.program("a program talks", 251, (1, b"AT\r\n"), (3, 9600), (5, 3000), (6, 300))
    trial.judge("on the pin", trial.usart.until(b"\n").decode(), "AT\r\n")
    trial.usart.say(b"OK\r\n")
    trial.gives("and hears", r"Ok\(\(\)\).*written: 4.*data: \[79, 75, 13, 10\].*")


def door(trial: Bench) -> None:
    print("A reader of doors")
    trial.open("pins.door")
    # Where the wires go, until there are 5 V, which a cable gives too.
    trial.shows("it waits", "2 D1|Show it a card")
    trial.expect("card 216611E 26", "ok")
    trial.shows("a card", "216611E")
    trial.expect("card 216611E 26 without 7", "ok")
    trial.shows("a lost bit", "Part of the card is missing|25 bits")
    trial.expect("card 216611E 26", "ok")
    trial.shows("the card again", "216611E")
    trial.expect("card 216611E 26 both 7", "ok")
    trial.shows("both wires at once", "Two at once")
    trial.expect("other 4 over", "ok")
    trial.shows("somebody else took it", "In use")
    trial.expect("leave", "ok")
    trial.press("back", "back")


def five_volts(trial: Bench) -> None:
    print("5 V")
    trial.open("pins")
    trial.shows("off before a key", "5 V output: off")
    trial.press("down", "down", "down", "ok")
    trial.shows("on", "5 V output: on")
    trial.expect("short", "ok")
    trial.shows("too much is drawn", "What is plugged in asks for too much")
    # What opened by itself is not closed by a key that was on its way.
    time.sleep(1)
    trial.press("back")
    trial.shows("and off", "5 V output: off")
    trial.press("ok")
    trial.shows("on again", "5 V output: on")
    trial.press("ok")
    trial.shows("the person turns it off", "5 V output: off")


def adapter(trial: Bench) -> None:
    # Without a computer at the other end: the one of bridge-test talks to an adapter that is alone.
    print("The adapter")
    trial.emu("usb", "plug")
    trial.open("pins.serial")
    trial.shows("stopped", "On 13, 14: off")
    trial.rests("nothing before OK", "PB6")
    trial.press("ok")
    trial.shows("on", "On 13, 14: on")
    trial.press("back")
    trial.emu("usb", "unplug")


def depth(trial: Bench) -> None:
    print("How large")
    sizes = trial.report()["sizes"]
    print(f"      a job of the pins takes {sizes[0]} bytes, one of what is wired {sizes[1]}, one of a serial port "
          f"{sizes[2]}, and 5 V {sizes[3]}")
    print(f"      {trial.stack_left} bytes of the stack were never used")
    trial.judge("faults", trial.fault(), "")


STEPS = [control, asked, chips, monitor, adapter, five_volts, door, depth]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("steps", nargs="*", metavar="STEP", help=", ".join(step.__name__ for step in STEPS))
    given = parser.parse_args()
    try:
        with Bench(given.firmware.absolute()) as trial:
            trial.plug_in()
            for step in STEPS:
                if not given.steps or step.__name__ in given.steps:
                    step(trial)
            print(f"{trial.count} questions, " + ("all as expected" if trial.held else "and not all as expected"))
            return 0 if trial.held else 1
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4


if __name__ == "__main__":
    sys.exit(main())
