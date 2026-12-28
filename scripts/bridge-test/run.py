#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Puts the adapter from serial to USB on trial in the emulator, with firmware/examples/bridge_test.rs.

    cargo firmware --example bridge_test
    run.py target/thumbv7em-none-eabihf/release/examples/bridge_test

This is both the computer at the cable and the device on TX and RX. The other pins are what the emulator says of them. A
short circuit is the one thing that it does not have, so there the example says what the charger would.

It ends with 0 when all was as expected, 1 when something was not, and 4 when the emulator did not run it. The emulator is
the one of scripts/emulator/setup.sh, or the one that OXIFLIPPER_EMULATOR names.
"""

import argparse
import os
import re
import struct
import sys
import time
from contextlib import suppress
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(SCRIPTS / "header-test"), str(SCRIPTS / "emulator")]
sys.path.append(str(SCRIPTS / "usb-test"))
from computer import EMULATOR, Computer, Refused  # noqa: E402
from run import PATIENCE, Console, free_port  # noqa: E402
from trial import NoEmulator  # noqa: E402

from fe_header import read_record  # noqa: E402

FRAME = 16_800
"""The slowest picture that a screen has, in microseconds."""
SPEEDS = [115_200, 230_400, 460_800, 921_600, 1_500_000]
SAID = re.compile(r"(\w+(?:\(\d+\))?) to (\d+) from (\d+) lost (\d+) as (\d+) and (\d+)")
"""What the job heard last of the computer, and how many bytes it knows of."""
SLOP = 30
"""How many milliseconds a request may need from this script to the Flipper."""
RTS, DTR, TURNS = "PA7", "PA6", "PA4"
READS = 64
"""How many packets a computer asks for before it has the first, so that the Flipper does not wait for this script."""


class Program:
    """At the computer, with one serial port of the Flipper open."""

    def __init__(self, trial: "Bench", computer: Computer, port: int = 0):
        self.trial, self.computer, self.port = trial, computer, port
        self.out, self.back = port * 3 + 1, port * 3 + 2
        self.reads = list[int]()

    def wants(self, speed: int, form: str = "8N1") -> None:
        bits, parity, stop = int(form[0]), "NOEMS".index(form[1]), {"1": 0, "2": 2}[form[2]]
        self.computer.tell(0x21, 0x20, 0, self.port * 2, struct.pack("<IBBB", speed, stop, parity, bits))

    def raises(self, dtr: bool, rts: bool) -> None:
        self.computer.tell(0x21, 0x22, dtr | rts << 1, self.port * 2)

    def say(self, data: bytes) -> int:
        return self.computer.line.submit(self.out, False, data=data)

    def hear(self, count: int, seconds: float) -> bytes:
        """What came, and it stops when no more comes for so long by the clock of the Flipper."""
        came, limit = b"", self.trial.now() + seconds
        self.computer.line.sock.settimeout(min(seconds, 0.5))
        while len(came) < count:
            while len(self.reads) < READS:
                self.reads.append(self.computer.start_read(self.back))
            try:
                came += self.computer.wait(self.reads[0])
                self.reads.pop(0)
                limit = None
            except TimeoutError:
                now = self.trial.now()
                limit = limit or now + seconds
                if now >= limit:
                    break
        self.computer.line.sock.settimeout(PATIENCE)
        return came


class Bench(Console):
    CHIPS = ()
    """What is on I2C and on SPI."""

    def __init__(self, firmware: Path):
        self.usb = free_port()
        self.PLUGGED = (*self.CHIPS, "--usbip", str(self.usb))
        self.record = 0
        super().__init__(firmware, EMULATOR)

    def plug_in(self) -> None:
        self.usart, self.lpuart = (self.connect(port) for port in self.ports)
        for _ in range(PATIENCE):
            self.lpuart.say(b"rest\n")
            if self.lpuart.until(b"ok\n", 2):
                self.lpuart.forget()
                self.emu("usb", "plug")
                return
        raise NoEmulator(f"it does not answer.\n{self.said.read_text(errors='replace')}")

    def tell(self, line: str) -> str:
        self.lpuart.say(line.encode() + b"\n")
        return self.lpuart.until(b"\n").decode(errors="replace").strip()

    def now(self) -> float:
        """Seconds by the clock of the Flipper, which is slower than the one on the wall when this computer is busy."""
        return int(self.tell("now")) / 1e6

    def computer(self) -> Computer:
        computer = Computer(self.usb, patience=60)
        computer.configure()
        return computer

    def change(self, line: str) -> Computer:
        """Says something that makes the device another one, and gives the computer that sees that one."""
        with self.computer() as computer:
            self.expect(line, "ok")
            gone(computer)
        return self.computer()

    def soon(self, line: str, expected: str) -> None:
        limit, got = time.monotonic() + PATIENCE, ""
        while time.monotonic() < limit and not re.fullmatch(expected, got):
            got = self.tell(line)
            time.sleep(0.1)
        self.judge(line, got, expected)

    def news(self, computer: str, to: int = 0, back: int = 0) -> None:
        """What the job knows by now, when nothing is lost."""
        self.soon("news", rf"{computer} to {to} from {back} lost 0 as 0 and 0")

    def counts(self) -> tuple[int, int, int, int]:
        """To the pins and from them, and what is lost of each. The job hears of all of it, 50 ms later at most."""
        limit = time.monotonic() + PATIENCE
        while time.monotonic() < limit:
            time.sleep(0.3)
            if said := SAID.fullmatch(self.tell("news")):
                to, back, lost, lost_to, lost_back = (int(number) for number in said.groups()[1:])
                if lost == lost_to + lost_back:
                    return to, back, lost_to, lost_back
        raise AssertionError("it does not say all that is lost")

    def has(self, speed: int, form: str = "8N1") -> None:
        """Waits until the port talks like this. What comes in while it changes is lost, as on any adapter."""

        def is_so() -> bool:
            port = re.fullmatch(rf".* (\d+) baud, {form};.*", self.part("USART1"))
            return port is not None and abs(int(port[1]) / speed - 1) < 0.01

        self.wait(is_so)
        self.judge(f"the port has {speed} baud, {form}", "yes" if is_so() else self.part("USART1"), "yes")

    def is_same(self, what: str, got: bytes, wanted: bytes) -> None:
        at = next((at for at, pair in enumerate(zip(got, wanted)) if pair[0] != pair[1]), min(len(got), len(wanted)))
        said = "all" if got == wanted else f"{len(got)} of {len(wanted)}, and another one at {at}"
        self.judge(what, said, "all")

    def recorded(self, act, *pins: str) -> list[tuple[float, str, str]]:
        """The changes of these pins while something is done, in milliseconds from the first one."""
        self.record += 1
        file = Path(self.scratch.name) / f"{self.record}.vcd"
        self.emu("gpio", "record", str(file))
        act()
        time.sleep(0.2)
        self.emu("gpio", "record", "stop")
        _, changes = read_record(file)
        changes = [(ns / 1e6, pin, str(level)) for ns, pin, level, _ in changes if pin in pins]
        return [(ms - changes[0][0], pin, level) for ms, pin, level in changes]


def gone(computer: Computer) -> None:
    limit = time.monotonic() + PATIENCE
    with suppress(OSError, Refused):
        while time.monotonic() < limit:
            computer.descriptor(1, length=18)
            time.sleep(0.02)
    computer.line.close()


def some(count: int) -> bytes:
    return os.urandom(count)


def cross(trial: Bench, program: Program, count: int, seconds: float = 3) -> tuple[bytes, bytes, bytes, bytes]:
    """So many bytes each way at the same time: what was sent and what came, to the pins and from them."""
    down, up = some(count), some(count)
    trial.usart.came = b""
    trial.usart.say(up)
    program.say(down)
    came = program.hear(count, seconds)
    limit = trial.now() + seconds
    while len(trial.usart.came) < count and trial.now() < limit:
        if trial.usart.hear(0.5):
            limit = trial.now() + seconds
    return down, trial.usart.came, up, came


def moves(trial: Bench, program: Program, count: int, what: str) -> None:
    down, pinned, up, came = cross(trial, program, count)
    trial.is_same(f"{what}, to the pins", pinned, down)
    trial.is_same(f"{what}, to the computer", came, up)


def both_ways(trial: Bench) -> None:
    print("Both ways")
    with trial.change("begin") as computer:
        trial.news("Closed")
        program = Program(trial, computer)
        program.raises(True, True)
        trial.news(r"Open\(115200\)")
        moves(trial, program, 23_000, "two seconds")
        trial.news(r"Open\(115200\)", 23_000, 23_000)
        trial.judge("one port takes, of the arena", trial.tell("took"), r"\d+")

        print("Another speed")
        first, second = b"a" * 700, b"b" * 700
        trial.usart.forget()
        program.say(first)
        program.wants(57_600)
        program.say(second)
        trial.usart.until(second, 5)
        trial.has(57_600)
        trial.news(r"Open\(57600\)", 24_400, 23_000)
        program.wants(9_600, "7E2")
        trial.has(9_600, "7E2")
        program.wants(19_200, "8M1")
        time.sleep(0.5)
        trial.judge("what the chip cannot do changes nothing", trial.part("USART1"), ".*7E2.*")
        program.wants(115_200)
        trial.has(115_200)
        moves(trial, program, 2_000, "and back")
        trial.expect("begin 38400", "ok")
        trial.has(38_400)
        program.wants(9_600)
        moves(trial, program, 500, "the speed that the person chose")
        trial.has(38_400)
        program.wants(115_200)


def lines(trial: Bench) -> None:
    print("RTS and DTR")

    def loader(program: Program) -> list[float]:
        # What esptool does to start the loader of a board, and then the board starts over with it.
        said = list[float]()
        for dtr, rts, rests in [(False, True, 0.1), (True, False, 0.05), (False, False, 0)]:
            said.append(time.monotonic() * 1000)
            program.raises(dtr, rts)
            time.sleep(rests)
        return said

    def names(changes: list[tuple[float, str, str]]) -> str:
        return ", ".join(f"{'RTS' if pin == RTS else 'DTR'} {level}" for _, pin, level in changes)

    with trial.computer() as computer:
        program = Program(trial, computer)
        for begins, screen, wanted in [
            ("begin lines", 0, "RTS low, RTS high, DTR low, DTR high"),
            ("begin lines", FRAME, "RTS low, RTS high, DTR low, DTR high"),
            ("begin lines inverts", 0, "RTS high, RTS low, DTR high, DTR low"),
        ]:
            program.raises(False, False)
            trial.expect(begins, "ok")
            trial.expect(f"screen {screen}", "ok")
            time.sleep(0.5)
            said = list[float]()
            changes = trial.recorded(lambda: said.extend(loader(program)), RTS, DTR)
            trial.judge("the order", names(changes), wanted)
            # A Flipper in a busy computer is slower than the clock on the wall, and never faster. The most that each can
            # come later than it was said is one frame.
            if len(changes) == 4:
                at = [ms for ms, *_ in changes]
                first, last, between = at[1], at[3] - at[2], at[2] - at[1]
                low, high = said[1] - said[0], said[2] - said[1]
                late = SLOP + screen / 1000
                is_good = 0 < first < low + late and 0 < last < high + late and between < 1
                spans = f"{first:.0f} and {last:.0f} ms of {low:.0f} and {high:.0f}, with {between * 1000:.0f} us between"
                trial.judge("the time", spans if is_good else f"BAD {spans}", r"\d.*")
        trial.expect("screen 0", "ok")


def turns(trial: Bench) -> None:
    print("RS-485")
    with trial.computer() as computer:
        program = Program(trial, computer)
        program.wants(9_600)
        for how, wanted in [("high", "high, low"), ("low", "low, high")]:
            trial.expect(f"begin {how}", "ok")
            trial.has(9_600)
            trial.usart.forget()
            data = some(200)
            changes = trial.recorded(lambda: (program.say(data), trial.usart.until(data, 3)), TURNS)
            trial.judge("one message has the wire once", ", ".join(level for *_, level in changes), wanted)
            if len(changes) == 2:
                wide = changes[1][0]
                trial.judge("for at least as long as it takes", f"{wide:.1f} ms" if wide > 208 else f"BAD {wide}", r"\d.*")
        trial.judge("RTS rests when nobody wants it", trial.pin(RTS), ".*analog.*")
        program.wants(115_200)
        trial.has(115_200)
        moves(trial, program, 2_000, "all of it")
        trial.expect("begin", "ok")
        trial.wait(lambda: "analog" in trial.pin(TURNS))
        trial.judge("and so does pin 4", trial.pin(TURNS), ".*analog.*")


def beside(trial: Bench) -> None:
    print("Beside the command line")
    with trial.change("begin second") as computer:
        trial.judge("interfaces", str(computer.descriptor(2)[4]), "4")
        shell, program = Program(trial, computer), Program(trial, computer, 1)
        shell.raises(True, True)
        shell.say(b"hello")
        trial.is_same("it answers", shell.hear(5, 3), b"hello")
        program.raises(True, True)
        moves(trial, program, 5_000, "the other port")
        trial.judge("two ports take, of the arena", trial.tell("took"), r"\d+")

        trial.expect("lock", "ok")
        shell.say(b"locked")
        trial.is_same("it says nothing while it is locked", shell.hear(6, 1.5), b"")
        moves(trial, program, 5_000, "the other port goes on")
        trial.expect("unlock", "ok")
        time.sleep(0.2)
        shell.say(b"again")
        trial.is_same("what came meanwhile is gone", shell.hear(5, 3), b"again")
        trial.news(r"Open\(115200\)", 10_000, 10_000)


def pulled(trial: Bench) -> None:
    print("A cable that is pulled")
    with trial.change("begin lines") as computer:
        program = Program(trial, computer)
        program.raises(True, True)
        program.wants(9_600)
        trial.news(r"Open\(9600\)")
        trial.judge("a line is there", trial.pin(RTS), ".*output.*low.*")
        trial.expect("power", "FromCable")
        trial.usart.forget()
        program.say(some(5_000))
        time.sleep(1)
        trial.emu("usb", "unplug")
        trial.soon("news", "Unplugged .*")
    trial.judge("the pins rest", trial.pin(RTS), ".*analog.*")
    trial.usart.hear(1)
    # What was on its way counts as lost, although some of it came.
    came, (sent, _, lost, _) = len(trial.usart.came), trial.counts()
    is_good = 0 < lost and sent <= came <= sent + lost
    trial.judge("what came", f"{came}, and {sent} were sent and {lost} lost", r"\d.*" if is_good else "another number")

    print("A short circuit")
    trial.expect("power", "On|FromBattery")
    trial.expect("short", r"Failed\(TooMuchCurrent\)")
    trial.emu("usb", "plug")
    with trial.computer() as computer:
        program = Program(trial, computer)
        program.raises(True, True)
        program.wants(115_200)
        trial.soon("news", r"Open\(115200\) .*")
        trial.has(115_200)
        moves(trial, program, 2_000, "the adapter works with another cable")
        trial.judge("and counted on", str(trial.counts()), re.escape(str((sent + 2_000, 2_000, lost, 0))))


def ignored(trial: Bench) -> None:
    print("A computer that takes nothing")
    with trial.computer() as computer:
        program = Program(trial, computer)
        _, before, _, _ = trial.counts()
        # The reads that wait take the first ones.
        program.hear(1, 0.2)
        up = some(10_000)
        trial.usart.say(up)
        back = lost = 0
        limit = trial.now() + PATIENCE
        while back - before + lost < len(up) and trial.now() < limit:
            _, back, _, lost = trial.counts()
        trial.judge("what was sent is taken or lost", str(back - before + lost), "10000")
        trial.judge("lost", str(lost), r"\d{4}")
        came = program.hear(back - before, 1)
        trial.is_same("what the computer has", came, up[: back - before])
        moves(trial, program, 2_000, "and again")


def others(trial: Bench) -> None:
    print("Somebody else")
    trial.expect("pins 13", '"USB-UART" has the pins')
    trial.judge("cable", trial.tell("cable"), r'Job\("USB-UART"\)')
    with trial.computer() as computer:
        trial.expect("pins 13 over", "ok")
        trial.soon("news", "Unplugged .*")
        gone(computer)
    with trial.computer() as computer:
        trial.expect("begin", '"other" has the pins')
        shell = Program(trial, computer)
        shell.raises(True, True)
        shell.say(b"hello")
        trial.is_same("the command line is back", shell.hear(5, 3), b"hello")
        trial.expect("gives", "ok")
        trial.expect("begin", '"computer.py" has the cable')
        trial.expect("begin over", "ok")
        gone(computer)
    trial.soon("news", "Closed .*")
    with trial.computer() as computer:
        trial.expect("cable over", "ok")
        trial.soon("news", ".*Unplugged .*")
        gone(computer)
    trial.judge("the pins rest", trial.pin("PB6"), ".*analog.*")
    trial.expect("begin", '"other" has the cable')
    trial.expect("begin over", "ok")
    trial.soon("news", "Closed .*")
    trial.expect("cable over", "ok")
    trial.soon("news", "Unplugged .*")
    with trial.computer() as computer:
        trial.expect("gives", "ok")
        gone(computer)
    trial.soon("news", "Closed .*")
    with trial.computer() as computer:
        program = Program(trial, computer)
        program.raises(True, True)
        moves(trial, program, 2_000, "it has both again by itself")


def fastest(trial: Bench) -> None:
    print("How fast")
    with trial.computer() as computer:
        program = Program(trial, computer)
        for screen in (0, FRAME):
            trial.expect(f"screen {screen}", "ok")
            for speed in SPEEDS:
                trial.expect("begin", "ok")
                program.wants(speed)
                program.raises(True, True)
                trial.has(speed)
                count, start = speed // 5, trial.now()
                down, pinned, up, came = cross(trial, program, count, 1.5)
                real = count * 10 / 1e6 / (trial.now() - start)
                *_, lost_to, lost_back = trial.counts()
                how = f"{speed} baud beside a screen of {screen / 1000} ms"
                if speed == SPEEDS[0]:
                    trial.is_same(f"{how}, to the pins", pinned, down)
                    trial.is_same(f"{how}, to the computer", came, up)
                print(f"      {how}: {lost_to} and {lost_back} of {count} lost, at {real:.2f} Mbit/s", flush=True)
        trial.expect("screen 0", "ok")


def ends(trial: Bench) -> None:
    print("The end")
    with trial.computer() as computer:
        trial.expect("rest", "ok")
        trial.wait(lambda: "analog" in trial.pin("PB6"))
        trial.judge("the pins rest", trial.pin("PB6"), ".*analog.*")
        trial.expect("pins 13", "ok")
        gone(computer)
    with trial.computer() as computer:
        shell = Program(trial, computer)
        shell.raises(True, True)
        shell.say(b"hello")
        trial.is_same("the command line is back", shell.hear(5, 3), b"hello")
    trial.judge("faults", trial.fault(), "")


STEPS = [both_ways, lines, turns, beside, pulled, ignored, others, fastest, ends]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    given = parser.parse_args()
    try:
        with Bench(given.firmware.absolute()) as trial:
            trial.plug_in()
            for step in STEPS:
                step(trial)
            print(f"{trial.count} questions, " + ("all as expected" if trial.held else "and not all as expected"))
            return 0 if trial.held else 1
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4


if __name__ == "__main__":
    sys.exit(main())
