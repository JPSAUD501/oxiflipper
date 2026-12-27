#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Puts the drivers of the header on trial in the emulator, with firmware/examples/header_console.rs.

    cargo firmware --example header_console
    run.py [--rounds N] target/thumbv7em-none-eabihf/release/examples/header_console EMULATOR

EMULATOR is a folder that scripts/emulator/setup.sh made. The other side of each pin is the emulator's: two
chips on I2C and one on SPI, a key and a reader of keys, a module that calls, and pins held from outside. What is expected
of them comes from there and not from the firmware.

It ends with 0 when all was as expected, 1 when something was not, and 4 when the emulator did not run it. --rounds says
how often each job is dropped halfway, each time a little later.
"""

import argparse
import re
import socket
import subprocess
import sys
import time
from collections.abc import Callable
from contextlib import suppress
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "emulator"))
from trial import NoEmulator, Trial

GPIOA, GPIOB, GPIOC = 0x4800_0000, 0x4800_0400, 0x4800_0800
"""Where the modes of their pins are. What the chip has for the first eight is 0x20 after that."""
RCC_CR, RCC_CFGR = 0x5800_0000, 0x5800_0008
EXTI_MASK = 0x5800_0880
"""The lines that can interrupt us, one bit for each."""

FAULTS = {1: "Parity", 2: "Frame", 4: "Noise", 8: "Missed"}
"""What the emulator calls the damage of a byte, and what we call it."""

PATIENCE = 20
"""How many seconds here an answer may take. The emulated chip is slower than the clock on the wall when we are busy."""


class Wire:
    """One of the serial ports, as whoever is plugged in there has it."""

    def __init__(self, port: int):
        self.socket = socket.create_connection(("127.0.0.1", port), timeout=PATIENCE)
        self.came = b""

    def say(self, data: bytes) -> None:
        self.socket.sendall(data)

    def hear(self, seconds: float) -> bool:
        self.socket.settimeout(max(seconds, 0.001))
        try:
            data = self.socket.recv(4096)
        except (TimeoutError, BlockingIOError):
            return False
        if not data:
            raise NoEmulator("the emulator closed a port")
        self.came += data
        return True

    def until(self, end: bytes, seconds: float = PATIENCE) -> bytes:
        limit = time.monotonic() + seconds
        while end not in self.came:
            left = limit - time.monotonic()
            if left <= 0:
                return b""
            self.hear(left)
        said, _, self.came = self.came.partition(end)
        return said + end

    def forget(self) -> None:
        while self.hear(0.1):
            pass
        self.came = b""


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class Console(Trial):
    """header_console.rs, with what is plugged into the header."""

    PLUGGED = ("--i2c", "lp5562@0x30", "--i2c", "bq27220@0x55", "--spi", "cc1101@PA4")

    def __init__(self, firmware: Path, emulator: Path):
        self.held, self.count = True, 0
        self.ports = free_port(), free_port()
        ports = [f"tcp:{port}" for port in self.ports]
        given = ("--unplugged", "--serial", ports[0], "--lpuart", ports[1], *self.PLUGGED)
        super().__init__(firmware, emulator, *given, counts=False)

    def plug_in(self) -> None:
        self.usart, self.lpuart = (self.connect(port) for port in self.ports)
        # It may be up before we are plugged in, and then what it said is gone.
        for _ in range(PATIENCE):
            self.usart.say(b"rest\n")
            if self.usart.until(b"rests\n", 2):
                return self.usart.forget()
        raise NoEmulator(f"it does not answer.\n{self.said.read_text(errors='replace')}")

    def connect(self, port: int) -> Wire:
        limit = time.monotonic() + PATIENCE * 2
        while time.monotonic() < limit and self.process.poll() is None:
            with suppress(OSError):
                return Wire(port)
            time.sleep(0.2)
        raise NoEmulator(self.said.read_text(errors="replace"))

    def ask(self, line: str) -> str:
        answer = super().ask(line)
        # It talks to one at a time, and `emu` is another one.
        self.monitor.close()
        self.monitor = None
        return answer

    def start(self, *what: str) -> subprocess.Popen:
        """One of the commands of `flipperemu`."""
        call = [sys.executable, str(self.emulator / "flipperemu"), "--device", self.device.name, *what]
        return subprocess.Popen(call, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

    def emu(self, *what: str) -> str:
        """What it says."""
        return self.start(*what).communicate(timeout=60)[0]

    def tell(self, line: str) -> str:
        """One line for the firmware, and the one that answers it."""
        self.usart.say(line.encode() + b"\n")
        return self.usart.until(b"\n").decode(errors="replace").strip()

    def register(self, address: int) -> int:
        return int(self.ask(f"xp /1wx {address:#x}").split()[-1], 16)

    def mode(self, port: int, place: int) -> int:
        """0 is an input, 1 an output, 2 what the chip has for it, and 3 analog."""
        return self.register(port) >> 2 * place & 3

    def wait(self, is_so: Callable[[], bool]) -> None:
        limit = time.monotonic() + PATIENCE
        while not is_so() and time.monotonic() < limit:
            time.sleep(0.05)

    def judge(self, what: str, got: str, expected: str) -> None:
        """`expected` is a pattern for all of what came."""
        is_good = re.fullmatch(expected, got, re.DOTALL) is not None
        self.held &= is_good
        self.count += 1
        print(f"  {'ok ' if is_good else 'BAD'} {what}: {got!r}" + ("" if is_good else f", not {expected!r}"), flush=True)

    def expect(self, line: str, expected: str) -> None:
        self.judge(line, self.tell(line), expected)

    def pin(self, name: str) -> str:
        """What the emulator says of a pin, in one line."""
        lines = self.emu("gpio").splitlines()
        return next((" ".join(line.split()) for line in lines if f" {name} " in line), "")

    def part(self, name: str) -> str:
        """What it says of a part of the chip."""
        lines = self.emu("gpio").splitlines()
        return next((" ".join(line.split()) for line in lines if re.search(rf"\(?{name}\)? ", line)), "")


def pins(trial: Console) -> None:
    print("Pins")
    for name, held, seen in [("PA7", "high", "High"), ("PA6", "low", "Low"), ("PC3", "high", "High")]:
        trial.emu("gpio", name, held)
        trial.expect(f"hear {name}", seen)
    trial.emu("gpio", "free")
    trial.expect("hear PB3 up", "High")
    trial.expect("hear PB3 down", "Low")
    trial.judge("the emulator sees the pull", trial.pin("PB3"), r".*input, pull-down.*low.*")
    trial.expect("drive PB3 high", "is High")
    trial.judge("the emulator sees it", trial.emu("gpio", "PB3").strip(), "high")
    trial.expect("open PA4 low", "is Low")
    trial.judge("the emulator sees it", trial.pin("PA4"), r".*output, open drain.*low.*")
    trial.expect("open PA4 high up", "is High")
    trial.judge("a pin that was let go", trial.pin("PB3"), ".* PB3 analog floating")
    trial.expect("twice PA7", "no: InUse")
    trial.expect("drive TX high", "no: InUse")

    # The pins of a debug probe, which are its own again as soon as nobody has them.
    probe = {"PA14": r".* PA14 .*pull-down.*", "PA13": r".* PA13 .*pull-up.*"}
    for name, theirs in probe.items():
        trial.judge(f"{name} is the probe's", trial.pin(name), theirs)
        trial.expect(f"drive {name} high", "is High")
        trial.judge("the emulator sees it", trial.pin(name), r".*output.*high.*")
        trial.emu("gpio", name, "low")
        trial.expect(f"hear {name}", "Low")
        trial.emu("gpio", "free")
        trial.expect(f"hear {name} up", "High")
        trial.expect("rest", "rests")
        trial.judge(f"{name} is the probe's again", trial.pin(name), theirs)
    for place in [13, 14]:
        trial.judge(f"PA{place} as after a reset", str(trial.mode(GPIOA, place)), "2")


def edges(trial: Console) -> None:
    print("Edges")
    for name in ["PA4", "PB2", "PC0", "PC1", "PA14"]:
        trial.emu("gpio", name, "low")
        trial.expect(f"watch {name}", "watching")
        for held in ["high", "low"]:
            trial.emu("gpio", name, held)
            trial.judge(f"{name} goes {held}", trial.usart.until(b"\n").decode().strip(), rf"{held} after \d+")
    # More than there is room for, and nobody reads. Two that come at once are one, so this goes on until the line closes.
    trial.expect("storm PA4 PC3", "watching")
    for _ in range(1_000):
        if not trial.register(EXTI_MASK) & 1 << 4:
            break
        trial.ask("qom-set /machine header PA4=1")
        trial.ask("qom-set /machine header PA4=0")
    trial.emu("gpio", "PC3", "high")
    trial.judge("more than 64 at once", trial.usart.until(b"\n").decode().strip(), "64 heard, and too late for more")
    trial.emu("gpio", "PA4", "high")
    trial.judge("the next one", trial.usart.until(b"\n").decode().strip(), "and it goes on")
    trial.expect("watch PA6", "no: Unable")
    trial.expect("watch PA7", "no: InUse")
    trial.expect("rest", "rests")
    trial.emu("gpio", "free")


def volts(trial: Console) -> None:
    print("Volts")
    for name in ["PA7", "PA6", "PA4", "PC3", "PC1", "PC0"]:
        trial.emu("gpio", name, "1.25V")
        # The emulator's own numbers for these two are in its README and in `gpio`.
        trial.expect(f"volts {name}", r"2(499|500) steps, 1250 mV")
        trial.expect(f"volts {name} wide", r"204[78] steps, 1250 mV")
    trial.emu("gpio", "PA4", "2.3V")
    trial.expect("volts PA4", "4095 steps, 2048 mV")
    trial.expect("volts PA4 wide", r"\d+ steps, 2300 mV")
    trial.emu("gpio", "free")
    trial.expect("volts PB3", "no: Unable")
    trial.expect("inside", r"compares with Some\((249\d|250\d)\) mV, Some\(\d+\) tenths of a degree, \d+ mV")
    trial.expect("rest", "rests")
    trial.judge("it is off", trial.part("ADC1"), r"ADC1 off \(nothing uses it now\).*")


def pulses(trial: Console) -> None:
    print("Pulses")
    for pin, hertz, percent, seen in [
        ("PA7", 1_000, 50, "1 kHz, high 50 %"),
        ("PA4", 1_000, 50, "1 kHz, high 50 %"),
        ("PA7", 38_000, 33, "38 kHz, high 3[23][.0-9]* %"),
        ("PA4", 38_000, 33, "38 kHz, high 3[23][.0-9]* %"),
        ("PA7", 1, 25, "1 Hz, high 25 %"),
        ("PA4", 1, 25, "1 Hz, high 25 %"),
        ("PA7", 1_000_000, 50, "1 MHz, high 50 %"),
        ("PA4", 1_000_000, 50, "1 MHz, high 50 %"),
        ("PA7", 4_000_000, 50, "4 MHz, high 50 %"),
        ("PA4", 4_000_000, 50, "4 MHz, high 50 %"),
        ("PA4", 4_000_000, 95, "4 MHz, high 93[.0-9]* %"),
        ("PA7", 32_000_000, 10, "32 MHz, high 50 %"),
        ("PA4", 32_000_000, 10, "32 MHz, high 50 %"),
    ]:
        trial.expect(f"pulses {pin} {hertz} {percent}", r"\d+ mHz")
        trial.judge("the emulator sees them", trial.pin(pin), rf".*{seen} of the time.*")
    trial.expect("pulses PA4 1000 100", "1000000 mHz")
    trial.judge("all of the time is a level", trial.emu("gpio", "PA4").strip(), "high")
    trial.expect("pulses PA7 1000 0", "1000000 mHz")
    trial.judge("and none of it", trial.emu("gpio", "PA7").strip(), "low")
    trial.expect("pulses PA6 1000 50", "no: Unable")
    trial.expect("pulses PA7 32000001 50", "no: Unable")
    trial.expect("rest", "rests")
    trial.judge("they are over", trial.pin("PA7"), r".*analog.*")


def clocks(trial: Console) -> None:
    print("A clock on TX")

    def seen() -> tuple[int, int]:
        """MCOPRE with MCOSEL, and MSIRANGE with MSIRDY and MSION, or nothing of these while it is off (RM0434)."""
        inside = trial.register(RCC_CR) & 0xF3
        return trial.register(RCC_CFGR) >> 24, inside if inside & 3 else 0

    trial.judge("nothing is on", str(seen()), re.escape("(0, 0)"))
    trial.expect("clock", "no: InUse")
    trial.expect("be-a-clock", "bye")
    for source, divider in [*((source, 0) for source in range(14)), (0, 1), (1, 1), (5, 2), (13, 3), (2, 4), (7, 0)]:
        trial.usart.say(f"{source} {divider}\n".encode())
        expected = divider << 4 | {0: 8, 1: 1}.get(source, 2), source - 2 << 4 | 3 if source > 1 else 0
        trial.wait(lambda: seen() == expected)
        trial.judge(f"clock {source} by {1 << divider}", str(seen()), re.escape(str(expected)))
    trial.judge("the pin is for that", f"{trial.mode(GPIOB, 6)} {trial.register(GPIOB + 0x20) >> 24 & 15}", "2 0")
    trial.usart.say(b"end\n")
    trial.judge("we are back", trial.usart.until(b"ready\n").decode(errors="replace")[-6:], "ready\n")
    trial.judge("nothing is on", str(seen()), re.escape("(0, 0)"))


def buses(trial: Console) -> None:
    print("I2C and SPI")
    trial.expect("scan", re.escape(f"found {(1 << 0x30) | (1 << 0x55):#x}, unclear 0x0"))
    # The currents of an LP5562 after a reset, and one of its registers that keeps what it is given.
    trial.expect("chip 0x30 5", "af af")
    trial.expect("chip 0x30 2 0xa5", "a5 00")
    trial.expect("chip 0x31 0", "no: Nack")
    trial.emu("gpio", "PC0", "low")
    trial.expect("scan", r"no: Low\(C0\)")
    trial.emu("gpio", "free")
    trial.emu("gpio", "PC1", "low")
    trial.expect("scan", r"no: Low\(C1\)")
    trial.emu("gpio", "free")
    trial.judge("a pin that was let go", trial.pin("PC1"), ".* PC1 analog floating")
    trial.expect("radio", "00 14")


def fault(trial: Console, kind: int, port: str = "lpuart1") -> None:
    trial.ask(f"qom-set /machine/soc/{port} next-fault {kind}")


def serial(trial: Console) -> None:
    print("Serial ports")
    wire = trial.lpuart
    every = bytes(range(256))
    for speed, form in [(115_200, "8N1"), (9_600, "8E1"), (230_400, "7O2"), (4_000_000, "8N1")]:
        trial.expect(f"echo {speed} {form}", r"open at \d+")
        trial.judge("the emulator sees it", trial.part("LPUART1"), rf".* {speed} baud, {form};.*\(by DMA\)")
        wire.forget()
        sent = bytes(byte & 0x7F for byte in every) if form[0] == "7" else every
        # More than the ring has, so that it goes round.
        wire.say(sent * 10)
        back = b""
        while len(back) < len(sent) * 10 and wire.hear(PATIENCE):
            back, wire.came = back + wire.came, b""
        trial.judge("what comes back is what went", str(back == sent * 10), "True")

    trial.expect("echo 115200 8N1", r"open at \d+")
    wire.forget()
    for kind, name in FAULTS.items():
        fault(trial, kind)
        wire.say(b"?")
        trial.judge(f"damage {kind}", trial.usart.until(b"\n").decode().strip(), rf"Wrong\({name}\)")
        wire.say(b"!")
        trial.judge("and it goes on", wire.until(b"!").decode(), r"\?!" if name == "Missed" else "!")

    # A good byte, a damaged one and a good one, all of them before anybody reads.
    for ask, port, side in [("order", "lpuart1", wire), ("order-here", "usart1", trial.usart)]:
        for kind, name in FAULTS.items():
            trial.expect(ask, "sleeps")
            side.say(b"A")
            time.sleep(0.2)
            fault(trial, kind, port)
            side.say(b"B")
            time.sleep(0.2)
            side.say(b"C")
            expected = rf"AB Wrong\({name}\) C Quiet" if name == "Missed" else rf"A Wrong\({name}\) C Quiet"
            trial.judge(f"{port}, damage {kind}", trial.usart.until(b"\n").decode().strip(), expected)

    # A reader that is away for a second.
    trial.expect("echo 1000000 8N1 1000", r"open at \d+")
    wire.forget()
    wire.say(every * 20)
    trial.judge("too late", trial.usart.until(b"\n").decode().strip(), r"Late\(\d+\)")

    trial.expect("echo 115200 8N1 0 PA4", r"open at \d+")
    trial.judge("the other side may talk", trial.emu("gpio", "PA4").strip(), "high")
    wire.forget()
    wire.say(b"ping")
    trial.judge("we did", wire.until(b"ping").decode(), "ping")
    trial.judge("and it may again", trial.emu("gpio", "PA4", "--wait", "high").strip(), ".*PA4 is high.*")
    trial.expect("rest", "rests")
    trial.judge("the port is off", trial.part("LPUART1"), r".* off \(nothing has opened it\)")
    trial.judge("and its pins are free", trial.pin("PC1"), r".*analog.*")


def one_wire(trial: Console) -> None:
    print("1-Wire")
    trial.expect("key", 'no: .*nobody is there.*')
    trial.emu("ibutton", "ds1990", "01A1B2C3D4E5F68F")
    # The emulated key times itself by the thread that it runs in, and loses a bit when this computer is busy, also while
    # every slot of the firmware is right to the third of a microsecond. So this asks for more than chance, and no more.
    good = sum(trial.tell("key") == "key 01a1b2c3d4e5f68f" for _ in range(20))
    trial.judge("key, 20 times", f"{good} right", r"([89]|1\d|20) right")
    trial.emu("ibutton", "none")
    trial.expect("be-a-key", "is a key")
    trial.judge("the emulator reads it", trial.emu("ibutton", "--reader").replace(" ", ""), r".*(?i:01A1B2C3D4E5F6(8F)?).*")
    trial.expect("rest", "rests")


def five_volts(trial: Console) -> None:
    print("5 V")
    trial.expect("five", "Off")
    trial.expect("five on", "FromBattery")
    trial.expect("five off", "Off")
    # Two jobs want them, and one of them ends.
    trial.expect("feed", "FromBattery")
    trial.expect("five", "Off")
    trial.expect("feed", "FromBattery")
    trial.expect("five on", "FromBattery")
    trial.expect("five off", "Off")
    trial.emu("usb", "plug")
    trial.expect("five on", "FromCable")
    trial.emu("usb", "unplug")
    # Nothing tells the firmware, which asks the charger every two seconds.
    time.sleep(2.5)
    trial.expect("five", "FromBattery")
    trial.expect("five off", "Off")


def module_calls(trial: Console, port: str) -> None:
    trial.expect("leave 5", "bye")
    said = trial.emu("expansion", "--port", port, "--baud", "230400", "--for", "1")
    trial.judge(f"a module on {port}", said, r".*the link held for .* each answered.* waits for a call again\n")
    trial.judge("we are back", trial.usart.until(b"ready\n").decode(errors="replace")[-6:], "ready\n")


def who_has_a_port(trial: Console) -> None:
    print("Who has a port")
    # Nobody asked for this one: it is so from the start, without a card.
    module_calls(trial, "usart")
    trial.expect("listen lpuart", "listens")
    module_calls(trial, "lpuart")
    trial.expect("leave 4", "bye")
    module = trial.start("expansion", "--port", "lpuart", "--for", "30")
    trial.judge("we are back", trial.usart.until(b"ready\n").decode()[-6:], "ready\n")
    trial.judge("and the module is still there", trial.part("LPUART1"), r".* 115200 baud, 8N1;.*\(by DMA\)")
    trial.expect("hear PC0 up", "High")
    trial.judge("somebody else has its pins now", trial.part("LPUART1"), r".* off \(nothing has opened it\)")
    trial.judge("the module hears nobody", module.communicate(timeout=60)[0][-90:], r".*nothing came from the Flipper.*")
    for place, pin in [("usart", r".*input, pull-up, interrupt when it falls.*"), ("nowhere", r".*analog.*")]:
        trial.expect(f"listen {place}", "listens")
        trial.expect("log on", "logs")
        trial.expect("leave 4", "bye")
        for what in ["a line of the log", "a line while nobody talks"]:
            said = trial.usart.until(what.encode() + b"\r\n").decode(errors="replace")
            trial.judge("the log goes out", said[-len(what) - 2 :], f"{what}\r\n")
        trial.wait(lambda pin=pin: re.fullmatch(pin, trial.pin("PB7")) is not None)
        trial.judge(f"while we listen {place}", trial.pin("PB7"), pin)
        trial.judge("we are back", trial.usart.until(b"ready\n", 30).decode(errors="replace")[-6:], "ready\n")
    trial.expect("log off", "logs")
    trial.expect("listen usart", "listens")


def ports(trial: Console) -> None:
    """The same drivers through what a job asks, on C1 and C0 while the console has the other two."""
    print("The ports of a job")
    wire = trial.lpuart
    trial.expect("port sizes", r"ear \d+, gps \d+, desk \d+, wires \d+")

    trial.expect("port ear 115200", "listens")
    trial.judge("C1 is still nobody's", trial.pin("PC1"), ".* PC1 analog floating")
    wire.forget()
    # One byte, because two can come in two pieces when this computer is busy.
    wire.say(b"1")
    trial.judge("it hears", trial.usart.until(b"\n").decode().strip(), "1")
    trial.judge("and drives nothing", trial.pin("PC1"), ".* PC1 analog floating")
    wire.say(b"two!")
    trial.judge("it answers", wire.until(b"!").decode(), "two!")
    trial.judge("and says so", trial.usart.until(b"\n").decode().strip(), "two!")
    trial.judge("C1 is for that now", str(trial.mode(GPIOC, 1)), "2")
    fault(trial, 1)
    wire.say(b"?")
    trial.judge("a damaged byte", trial.usart.until(b"\n").decode().strip(), "Parity")
    trial.expect("port module", "nobody, .*")
    trial.judge("the port is off", trial.part("LPUART1"), r".* off \(nothing has opened it\)")

    alphabet = bytes(ord("a") + place % 26 for place in range(200))
    for speed, before in [(115_200, ""), (1_200, ""), (9_600, "dropped"), (4_000_000, "")]:
        wire.forget()
        trial.expect(f"port send {speed} {before}".strip(), "sent")
        while wire.hear(0.5):
            pass
        came, wire.came = wire.came, b""
        trial.judge("all of it is out", str(came == (b"dropped " if before else b"") + alphabet), "True")

    released = r'\["free", "free"\]'
    trial.expect("port turns", rf'low high low {released} \["low", "high"\] free {released}')
    wire.forget()

    trial.expect("port lose", "listens")
    wire.say(b"1")
    trial.judge("another one asks", trial.usart.until(b"\n").decode().strip(), '1, taken by "UART"')
    trial.judge("and one takes over", wire.until(b"is done\n").decode(), "another job\nis done\n")
    time.sleep(1)
    wire.say(b"2")
    trial.judge("it hears again", trial.usart.until(b"\n").decode().strip(), '2, taken by "UART"')
    trial.expect("port lose-chip", r"back, Ok\(\(\)\) af")

    print("A module gives way to a job")
    trial.expect("listen lpuart", "listens")
    trial.expect("port module", "nobody, .*")
    module = trial.start("expansion", "--port", "lpuart", "--baud", "230400", "--for", "60")
    trial.wait(lambda: trial.tell("port module") == "there at 230400")
    trial.expect("port module", "there at 230400")
    trial.expect("port ear 115200 asks", 'no: taken by ""')
    trial.expect("port chip asks 0x30 5", 'no: taken by ""')
    trial.expect("port module", "there at 230400")
    trial.expect("port ear 115200 over", "listens")
    # Until it notices, it goes on, and the job hears that.
    module.communicate(timeout=90)
    trial.usart.forget()
    trial.expect("port module", r"nobody, Some\(LetGo\)")
    said = trial.emu("expansion", "--port", "lpuart", "--for", "1")
    trial.judge("it calls again", said, r".*the link held for .*")
    trial.wait(lambda: trial.tell("port module") == "nobody, Some(Quiet)")
    trial.expect("port module", r"nobody, Some\(Quiet\)")

    print("A GPS beside a radio")
    module = trial.start("expansion", "--port", "lpuart", "--for", "30")
    trial.wait(lambda: trial.tell("port module") == "there at 115200")
    trial.expect("port gps 19200", "listens")
    module.communicate(timeout=90)
    wire.forget()
    trial.judge("it has the port", trial.part("LPUART1"), r".* 19[12]\d\d baud, 8N1;.*\(by DMA\)")
    trial.judge("and drives nothing", trial.pin("PC1"), ".* PC1 analog floating")
    wire.say(b"$GPGGA,1\n")
    heard = r"{} by radio 14, FromBattery"
    trial.judge("it hears", trial.usart.until(b"\n").decode().strip(), heard.format(r"\$GPGGA,1"))
    trial.judge("another job wants its pins", wire.until(b"another job\n").decode(), "another job\n")
    wire.say(b"$GPGGA,2\n")
    trial.judge("and lets go of them", wire.until(b"is done\n").decode(), "is done\n")
    # It looks ten times in a second whether it may come back.
    time.sleep(1)
    wire.say(b"$GPGGA,3\n")
    trial.judge("and has them again", trial.usart.until(b"\n").decode().strip(), heard.format(r"\$GPGGA,3"))
    trial.expect("port module", r"nobody, Some\(LetGo\)")
    trial.wait(lambda: trial.part("LPUART1").endswith("off (nothing has opened it)"))
    trial.judge("nobody has it", trial.pin("PC0"), r".*input, pull-up, interrupt when it falls.*")
    trial.expect("listen usart", "listens")

    print("I2C")
    trial.expect("port scan", "found 0x30 0x55")
    trial.expect("port chip over 0x30 5", "af af, next false")
    trial.expect("port chip over 0x30 2 0x5a", "5a 00, next false")
    trial.expect("port dropped over 0x30 5", "af af, next false")
    trial.expect("port chip over 0x31 0", "no: Nobody")
    for name in ["PC0", "PC1"]:
        trial.emu("gpio", name, "low")
        trial.expect("port chip over 0x30 5", "no: LinesLow")
        trial.emu("gpio", "free")
    trial.expect("port chip over 0x30 5", "af af, next false")
    trial.judge("the pins are free", trial.pin("PC1"), ".* PC1 analog floating")


def halfway(trial: Console, rounds: int) -> None:
    """Drops what is going on, a little later each time, and asks whether the next one finds all at rest."""
    print(f"Dropped halfway, {rounds} times each")
    for job, after, expected in [
        ("volts-on", "volts PC3", r"0 steps, 0 mV"),
        ("scan-on", "chip 0x30 5", "af af"),
        ("radio-on", "radio", "00 14"),
        ("chatter", "hear PC1 up", "High"),
    ]:
        good, last = 0, ""
        trial.emu("gpio", "PC3", "low")
        for turn in range(rounds):
            if trial.tell(job) != "on":
                continue
            time.sleep(turn * 0.0007)
            last = trial.tell(after)
            good += re.fullmatch(expected, last) is not None
        trial.judge(f"{job}, then {after}", f"{good} times, the last {last}", rf"{rounds} times.*")
    trial.emu("gpio", "free")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("--rounds", type=int, default=50)
    given = parser.parse_args()

    try:
        with Console(given.firmware.absolute(), given.emulator.absolute()) as trial:
            trial.plug_in()
            for part in [pins, edges, volts, pulses, clocks, buses, serial, one_wire, five_volts, who_has_a_port, ports]:
                part(trial)
            halfway(trial, given.rounds)
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4
    print(f"{trial.count} asked, {'all as expected' if trial.held else 'and not all as expected'}")
    return 0 if trial.held else 1


if __name__ == "__main__":
    sys.exit(main())
