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
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
from contextlib import suppress
from pathlib import Path

PATIENCE = 20
"""How many seconds here an answer may take. The emulated chip is slower than the clock on the wall when we are busy."""


class NoEmulator(Exception):
    pass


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


class Trial:
    def __init__(self, firmware: Path, emulator: Path, scratch: Path):
        self.emulator, self.held, self.count = emulator, True, 0
        # Short, because the path of a socket has at most 107 bytes.
        self.name = f"header-{os.getpid()}"
        self.device = emulator / "devices" / self.name
        shutil.rmtree(self.device, ignore_errors=True)
        ports = free_port(), free_port()
        self.said = scratch / "said"
        call = [*self.call("run"), "--firmware", str(firmware), "--headless", "--audio", "none", "--no-sd"]
        call += ["--unplugged", "--serial", f"tcp:{ports[0]}", "--lpuart", f"tcp:{ports[1]}"]
        call += ["--i2c", "lp5562@0x30", "--i2c", "bq27220@0x55", "--spi", "cc1101@PA4"]
        with self.said.open("wb") as output:
            self.process = subprocess.Popen(
                call, stdin=subprocess.DEVNULL, stdout=output, stderr=output, start_new_session=True
            )
        self.usart, self.lpuart = (self.connect(port) for port in ports)

    def call(self, *what: str) -> list[str]:
        return [sys.executable, str(self.emulator / "flipperemu"), "--device", self.name, *what]

    def connect(self, port: int) -> Wire:
        limit = time.monotonic() + PATIENCE * 2
        while time.monotonic() < limit and self.process.poll() is None:
            with suppress(OSError):
                return Wire(port)
            time.sleep(0.2)
        raise NoEmulator(self.said.read_text(errors="replace"))

    def close(self) -> None:
        # An emulator that hangs does not end when it is asked to.
        with suppress(ProcessLookupError):
            os.killpg(self.process.pid, signal.SIGKILL)
        self.process.wait()
        shutil.rmtree(self.device, ignore_errors=True)

    def emu(self, *what: str) -> str:
        done = subprocess.run(self.call(*what), capture_output=True, text=True, timeout=60)
        return done.stdout + done.stderr

    def monitor(self, command: str) -> str:
        sys.path.insert(0, str(self.emulator / "scripts"))
        from fe_monitor import Monitor

        monitor = Monitor(str(self.device / "monitor.sock"))
        try:
            return monitor.cmd(command)
        finally:
            monitor.close()

    def awake(self) -> None:
        """It may be up before we are plugged in, and then what it said is gone."""
        for _ in range(PATIENCE):
            self.usart.say(b"rest\n")
            if self.usart.until(b"rests\n", 2):
                return self.usart.forget()
        raise NoEmulator(f"it does not answer.\n{self.said.read_text(errors='replace')}")

    def ask(self, line: str) -> str:
        """One line, and the one that answers it."""
        self.usart.say(line.encode() + b"\n")
        return self.usart.until(b"\n").decode(errors="replace").strip()

    def judge(self, what: str, got: str, expected: str) -> None:
        """`expected` is a pattern for all of what came."""
        is_good = re.fullmatch(expected, got, re.DOTALL) is not None
        self.held &= is_good
        self.count += 1
        print(f"  {'ok ' if is_good else 'BAD'} {what}: {got!r}" + ("" if is_good else f", not {expected!r}"), flush=True)

    def expect(self, line: str, expected: str) -> None:
        self.judge(line, self.ask(line), expected)

    def pin(self, name: str) -> str:
        """What the emulator says of a pin, in one line."""
        lines = self.emu("gpio").splitlines()
        return next((" ".join(line.split()) for line in lines if f" {name} " in line), "")

    def part(self, name: str) -> str:
        """What it says of a part of the chip."""
        lines = self.emu("gpio").splitlines()
        return next((" ".join(line.split()) for line in lines if re.search(rf"\(?{name}\)? ", line)), "")


def pins(trial: Trial) -> None:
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
    trial.expect("drive SWC high", "no: InUse")


def edges(trial: Trial) -> None:
    print("Edges")
    for name in ["PA4", "PB2", "PC0", "PC1"]:
        trial.emu("gpio", name, "low")
        trial.expect(f"watch {name}", "watching")
        for held in ["high", "low"]:
            trial.emu("gpio", name, held)
            trial.judge(f"{name} goes {held}", trial.usart.until(b"\n").decode().strip(), rf"{held} after \d+")
    # More than there is room for, and nobody reads.
    trial.expect("storm PA4 8", "watching")
    for _ in range(40):
        trial.monitor("qom-set /machine header PA4=1")
        trial.monitor("qom-set /machine header PA4=0")
    trial.judge("80 at once", trial.usart.until(b"\n").decode().strip(), "64 heard, and too late for more")
    trial.emu("gpio", "PA4", "high")
    trial.judge("the next one", trial.usart.until(b"\n").decode().strip(), "and it goes on")
    trial.expect("watch PA6", "no: Unable")
    trial.expect("watch PA7", "no: InUse")
    trial.expect("rest", "rests")
    trial.emu("gpio", "free")


def volts(trial: Trial) -> None:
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


def pulses(trial: Trial) -> None:
    print("Pulses")
    for pin, hertz, percent, seen in [
        ("PA7", 1_000, 50, "1 kHz, high 50 %"),
        ("PA4", 1_000, 50, "1 kHz, high 50 %"),
        ("PA7", 38_000, 33, "38 kHz, high 3[23][.0-9]* %"),
        ("PA4", 38_000, 33, "38 kHz, high 3[23][.0-9]* %"),
        ("PA7", 1, 25, "1 Hz, high 25 %"),
        ("PA4", 1, 25, "1 Hz, high 25 %"),
    ]:
        trial.expect(f"pulses {pin} {hertz} {percent}", r"\d+ mHz")
        trial.judge("the emulator sees them", trial.pin(pin), rf".*{seen} of the time.*")
    trial.expect("pulses PA4 1000 100", "1000000 mHz")
    trial.judge("all of the time is a level", trial.emu("gpio", "PA4").strip(), "high")
    trial.expect("pulses PA7 1000 0", "1000000 mHz")
    trial.judge("and none of it", trial.emu("gpio", "PA7").strip(), "low")
    trial.expect("pulses PA6 1000 50", "no: Unable")
    trial.expect("rest", "rests")
    trial.judge("they are over", trial.pin("PA7"), r".*analog.*")


def buses(trial: Trial) -> None:
    print("I2C and SPI")
    trial.expect("scan", re.escape(f"found {(1 << 0x30) | (1 << 0x55):#x}"))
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


def fault(trial: Trial, kind: int) -> None:
    trial.monitor(f"qom-set /machine/soc/lpuart1 next-fault {kind}")


def serial(trial: Trial) -> None:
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
    for kind, name in [(1, "Parity"), (2, "Frame"), (4, "Noise"), (8, "Missed")]:
        fault(trial, kind)
        wire.say(b"!")
        trial.judge(f"damage {kind}", trial.usart.until(b"\n").decode().strip(), rf"Wrong\({name}\)")
        trial.judge("and its byte comes too", wire.until(b"!").decode(), "!")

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


def one_wire(trial: Trial) -> None:
    print("1-Wire")
    trial.expect("key", 'no: .*nobody is there.*')
    trial.emu("ibutton", "ds1990", "01A1B2C3D4E5F68F")
    trial.expect("key", "key 01a1b2c3d4e5f68f")
    trial.emu("ibutton", "none")
    trial.expect("be-a-key", "is a key")
    trial.judge("the emulator reads it", trial.emu("ibutton", "--reader").replace(" ", ""), r".*(?i:01A1B2C3D4E5F6(8F)?).*")
    trial.expect("rest", "rests")


def five_volts(trial: Trial) -> None:
    print("5 V")
    trial.expect("five", "Off")
    trial.expect("five on", "FromBattery")
    trial.expect("five off", "Off")
    trial.emu("usb", "plug")
    trial.expect("five on", "FromCable")
    trial.emu("usb", "unplug")
    time.sleep(1)
    trial.expect("five", "FromBattery")
    trial.expect("five off", "Off")


def who_has_a_port(trial: Trial) -> None:
    print("Who has a port")
    trial.expect("listen lpuart", "listens")
    trial.expect("leave 4", "bye")
    said = trial.emu("expansion", "--port", "lpuart", "--baud", "230400", "--for", "1")
    trial.judge("a module on C1 and C0", said, r".*the link held for .* each answered.* waits for a call again\n")
    trial.judge("we are back", trial.usart.until(b"ready\n").decode()[-6:], "ready\n")
    trial.expect("listen usart", "listens")
    trial.expect("log on", "logs")
    trial.expect("leave 4", "bye")
    trial.judge("the log goes out", trial.usart.until(b"log\r\n").decode(errors="replace")[-19:], "a line of the log\r\n")
    trial.judge("while a module may call", trial.pin("PB7"), r".*input, pull-up, interrupt when it falls.*")
    trial.judge("we are back", trial.usart.until(b"ready\n", 30).decode(errors="replace")[-6:], "ready\n")
    trial.expect("log off", "logs")


def halfway(trial: Trial, rounds: int) -> None:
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
            if trial.ask(job) != "on":
                continue
            time.sleep(turn * 0.0007)
            last = trial.ask(after)
            good += re.fullmatch(expected, last) is not None
        trial.judge(f"{job}, then {after}", f"{good} times, the last {last}", rf"{rounds} times.*")
    trial.emu("gpio", "free")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    parser.add_argument("--rounds", type=int, default=50)
    given = parser.parse_args()

    with tempfile.TemporaryDirectory(prefix="header-test-") as scratch:
        trial = None
        try:
            trial = Trial(given.firmware.absolute(), given.emulator.absolute(), Path(scratch))
            trial.awake()
            for part in [pins, edges, volts, pulses, buses, serial, one_wire, five_volts, who_has_a_port]:
                part(trial)
            halfway(trial, given.rounds)
        except NoEmulator as failure:
            print(failure, file=sys.stderr)
            return 4
        finally:
            if trial:
                trial.close()
        print(f"{trial.count} asked, {'all as expected' if trial.held else 'and not all as expected'}")
        return 0 if trial.held else 1


if __name__ == "__main__":
    sys.exit(main())
