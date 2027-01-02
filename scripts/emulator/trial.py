# SPDX-License-Identifier: GPL-3.0-only
"""Runs a program that tests a part of the firmware by itself, and reads what it found out of its memory."""

import argparse
import json
import os
import re
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable, Iterator
from contextlib import suppress
from pathlib import Path
from typing import NoReturn

from built import complaint

RAM, RAM_SIZE = 0x2000_0000, 192 * 1024
# What firmware/examples/trial/report.rs has in the memory.
MARK, PICTURES = b"oxi trial report", b"oxi trial images"
STATE, CHECK = struct.Struct("<III"), struct.Struct("<56sII")
ONLY_SAID = 0xFFFF_FFFF
"""What is wanted of a number that is neither right nor wrong."""
MORE_FLASH = 0x0810_0000
"""Right after the flash of the chip. Only the emulator has it, and there only when it is told what is in it."""
PATIENCE = 60
"""For how many seconds here a program may find nothing new."""


class NoEmulator(Exception):
    pass


def more_flash(elf: bytes) -> bytes | None:
    """The code that has no room in the flash of the chip, as firmware/build.rs puts it with OXIFLIPPER_LARGE_EXAMPLE,
    and for every program that is made with --quick."""
    if not elf.startswith(b"\x7fELF"):
        return None
    (start,), (size, count) = struct.unpack_from("<I", elf, 28), struct.unpack_from("<HH", elf, 42)
    for at in range(start, start + size * count, size):
        kind, offset, _, address, length = struct.unpack_from("<5I", elf, at)
        if (kind, address) == (1, MORE_FLASH):
            return elf[offset : offset + length]
    return None


def true_fault(ask: Callable[[str], str]) -> str:
    """The last fault that the emulator noted, or nothing. A short call is none, though some come as one:
    docs/architecture/short-calls.md."""
    said = json.loads(ask("qom-get /machine/soc/armv7m/nvic last-fault"))  # A text, empty when there was none.
    if not said:
        return said
    fault = json.loads(said)
    at, usage = int(fault["pc"], 16), 6
    # It notes what is no instruction before the core says why. An `svc` that may not come says nothing at all, and the core
    # is behind it.
    none = [*range(0xDE01, 0xDEFE), *range(0xB700, 0xB900)]
    begin, numbers = (at, none) if fault["exception"] == usage else (at - 2, range(0xDF01, 0xE000))
    if int(fault["cfsr"], 16) not in (0, 1 << 16):
        return said
    instruction = re.search(r": 0x(\w+)", ask(f"xp /1hx {begin:#x}"))
    return "" if instruction and int(instruction[1], 16) in numbers else said


def end_when_stopped() -> None:
    """Has whoever stops this script end it as an error does, so that no emulator is left behind."""

    def stop(number: int, _: object) -> NoReturn:
        signal.signal(number, signal.SIG_IGN)  # `timeout` sends it twice, and the second would cut the end short.
        sys.exit(128 + number)

    for number in (signal.SIGTERM, signal.SIGHUP):
        if signal.getsignal(number) == signal.SIG_DFL:  # `nohup` asks to outlive the terminal.
            signal.signal(number, stop)


class Trial:
    """A program that runs, for as long as this is open. `emulator` is a folder that scripts/emulator/setup.sh made, and
    `given` are options of its `run`. `flash` is what the chip had before, from `off`, `card` is the image of an SD card, and
    keeps what is written to it, `keys` are the ones in slots of the chip, in the place of what the factory puts there or in
    one that it leaves empty, and `parts` are options of QEMU.

    It counts instructions, 16 ns for each, so what a program finds does not depend on how busy this computer is. One that
    talks to somebody out here needs the time of the wall instead: then `counts` is off."""

    def __init__(
        self,
        firmware: Path,
        emulator: Path,
        *given: str,
        counts: bool = True,
        flash: bytes | None = None,
        card: Path | None = None,
        keys: dict[int, bytes] | None = None,
        parts: tuple[str, ...] = (),
    ):
        if why := complaint(emulator):
            raise NoEmulator(why)
        end_when_stopped()
        sys.path.insert(0, str(emulator / "scripts"))
        # Short, because the path of a socket has at most 107 bytes.
        self.name = f"trial-{os.getpid()}"
        self.emulator = emulator
        self.device = emulator / "devices" / self.name
        shutil.rmtree(self.device, ignore_errors=True)
        if flash is not None or card:
            self.device.mkdir(parents=True)
        if card:
            (self.device / "sd.img").symlink_to(card.absolute())
        if flash is not None:
            (self.device / "flash.img").write_bytes(flash)
        if keys:
            self._fill_slots(keys)
        self.scratch = tempfile.TemporaryDirectory(prefix="trial-")
        self.said = Path(self.scratch.name) / "said"
        self.monitor = None
        call = self.launcher("run", "--firmware", str(firmware), "--headless", "--audio", "none", *given)
        if not card:
            call.append("--no-sd")
        if more := more_flash(firmware.read_bytes()):
            (place := Path(self.scratch.name) / "more").write_bytes(more)
            parts = "-global", f"stm32wb55-soc.more-memory={place}", *parts
        if counts:
            parts = "-icount", "shift=4,sleep=off", *parts
        if parts:
            call += ["--", *parts]
        with self.said.open("wb") as output:
            self.process = subprocess.Popen(
                call, stdin=subprocess.DEVNULL, stdout=output, stderr=output, start_new_session=True
            )

    def _fill_slots(self, keys: dict[int, bytes]) -> None:
        from fe_enclave import factory_store, write_store

        self.device.mkdir(parents=True, exist_ok=True)
        write_store(self.device / "enclave.keys", factory_store() | {slot: ("simple", key) for slot, key in keys.items()})

    def launcher(self, *call: str) -> list[str]:
        return [sys.executable, str(self.emulator / "flipperemu"), "--device", self.name, *call]

    def __enter__(self) -> "Trial":
        return self

    def off(self) -> bytes:
        """At once, as when the battery comes out. It gives what is in the flash then."""
        if self.monitor:
            self.monitor.close()
        # An emulator that hangs does not end when it is asked to.
        with suppress(ProcessLookupError):
            os.killpg(self.process.pid, signal.SIGKILL)
        self.process.wait()
        flash = self.device / "flash.img"
        return flash.read_bytes() if flash.exists() else b""

    def __exit__(self, *_) -> None:
        self.off()
        shutil.rmtree(self.device, ignore_errors=True)
        self.scratch.cleanup()

    def after(self, mark: bytes) -> bytes | None:
        """What is in memory behind this mark, or nothing while it is not there."""
        found = self.find(mark)
        return found and found[1]

    def find(self, mark: bytes) -> tuple[int, bytes] | None:
        """The same, with its address before it."""
        memory = Path(self.scratch.name) / "ram"
        if self._try(f'pmemsave {RAM} {RAM_SIZE} "{memory}"') is None:
            return None
        ram = memory.read_bytes()
        # Linux writes a file that is replaced to the disk at once, and the emulator would stand still for as long.
        memory.unlink()
        at = ram.find(mark)
        end = at + len(mark)
        return (RAM + end, ram[end:]) if at >= 0 else None

    def write(self, pieces: list[tuple[int, bytes]]) -> None:
        """Puts these into the memory, one after the other, while the chip stands still."""
        path = Path(self.scratch.name) / "gdb"
        short = [(at + start, data[start : start + 256]) for at, data in pieces for start in range(0, len(data), 256)]
        self.ask(f'gdbserver "unix:{path},server=on,wait=off"')
        with socket.socket(socket.AF_UNIX) as debugger:
            debugger.settimeout(PATIENCE)
            debugger.connect(str(path))
            for text in [f"M{at:x},{len(data):x}:{data.hex()}" for at, data in short] + ["D"]:
                debugger.sendall(f"${text}#{sum(text.encode()) % 256:02x}".encode())
                answer = b""
                while not re.search(rb"\$.*#..", answer):
                    answer += debugger.recv(4096)
                if b"$OK#" not in answer:
                    raise NoEmulator(f"the debugger of the emulator said {answer}")
                debugger.sendall(b"+")
        self.ask("gdbserver none")
        self.ask("cont")

    def found(self, what: str) -> bool:
        """Whether a program with firmware/examples/trial/report.rs has said this already."""
        memory = self.after(MARK)
        return memory is not None and what.encode() in [
            CHECK.unpack_from(memory, STATE.size + at * CHECK.size)[0].rstrip(bytes(1))
            for at in range(STATE.unpack_from(memory)[1])
        ]

    def fault(self) -> str:
        """What stopped the chip, or nothing. A panic is one too."""
        return true_fault(self.ask)

    def give(self, part: str, name: str, value: str) -> None:
        """Sets what a part of the board has around it, such as `subghz` and what is on its air."""
        # The monitor takes one line of no more than 1023 letters, and a property that can be longer is read from a file.
        if len(value) > 500 or "\n" in value:
            file = Path(self.scratch.name) / "given"
            file.write_text(value)
            value = f"file:{file}"
        answer = self.ask(f'qom-set /machine/{part} {name} {value}')
        if answer:
            raise NoEmulator(f"{part} {name}: {answer}")

    def look_at(self, part: str, name: str) -> str:
        return json.loads(self.ask(f"qom-get /machine/{part} {name}"))

    def card(self, is_in: bool) -> None:
        """Puts the card in or pulls it out."""
        if answer := self.ask(f"qom-set /machine sd-card {'on' if is_in else 'off'}").strip():
            raise NoEmulator(answer)

    def press(self, key: str = "ret") -> None:
        self.ask(f"sendkey {key} 60")

    def ask(self, line: str) -> str:
        """The emulator itself."""
        until = time.monotonic() + PATIENCE
        while time.monotonic() < until:
            answer = self._try(line)
            if answer is not None:
                return answer
            time.sleep(0.2)
        raise NoEmulator(f"{self.emulator} did not answer.")

    def _try(self, line: str) -> str | None:
        """Nothing when it is not there yet, or when this computer was so busy that the answer came too late."""
        from fe_monitor import Monitor

        if self.process.poll() is not None:
            raise NoEmulator(f"{self.emulator} did not run it.\n{self.said.read_text(errors='replace')}")
        try:
            self.monitor = self.monitor or Monitor(str(self.device / "monitor.sock"))
            return self.monitor.cmd(line)
        except OSError:
            # A late answer would be taken for that of the next question.
            if self.monitor:
                self.monitor.close()
            self.monitor = None
            return None


def picture(strips: bytes) -> bytes:
    """Each byte of a strip has eight dots, one above the other."""
    dots = [[strips[y // 8 * 128 + x] >> y % 8 & 1 for x in range(128)] for y in range(64)]
    return b"P1 128 64\n" + b"\n".join(bytes(b"01"[dot] for dot in row) for row in dots) + b"\n"


def tell(what: str, got: object, wanted: object) -> bool:
    print(f"  ok  {what}: {got}" if got == wanted else f"  BAD {what}: {got}, and not {wanted}", flush=True)
    return got == wanted


def rest(_: Trial) -> None:
    time.sleep(0.2)


def follow(
    trial: Trial,
    play: Iterator[tuple[str, object, object] | None] = iter(()),
    meanwhile: Callable[[Trial], None] = rest,
) -> tuple[int, int]:
    """Says each thing that the program finds, until its end. It gives what a script ends with, and how many pictures the
    program kept."""
    shown, moved, is_right = 0, time.monotonic(), True
    while time.monotonic() < moved + PATIENCE:
        meanwhile(trial)
        if known := next(play, None):
            is_right &= tell(*known)
        memory = trial.after(MARK)
        if memory is None:
            continue
        is_over, count, pictures = STATE.unpack_from(memory)
        for at in range(shown, count):
            what, got, wanted = CHECK.unpack_from(memory, STATE.size + at * CHECK.size)
            name = what.rstrip(bytes(1)).decode()
            if wanted == ONLY_SAID:
                print(f"      {name}: {got}", flush=True)
            else:
                is_right &= tell(name, got, wanted)
        if count > shown:
            shown, moved = count, time.monotonic()
        if is_over:
            for known in play:
                is_right &= tell(*known) if known else True
                if time.monotonic() > moved + PATIENCE:
                    print("The other side did not get to its end.", file=sys.stderr)
                    return 1, pictures
            return 0 if is_right else 1, pictures
    print("It did not get to its end.", trial.fault(), file=sys.stderr)
    return 1 if shown else 4, 0


def judge(
    description: str,
    others: Callable[[Trial], Iterator[tuple[str, object, object] | None]] | None = None,
    begin: Callable[[Trial], object] = lambda _: None,
    card: Path | None = None,
    keys: dict[int, bytes] | None = None,
    make_card: Callable[[Path, Path], Path] | None = None,
    meanwhile: Callable[[Trial], None] = rest,
) -> int:
    """Runs the program that the arguments name, and says each thing that it finds. What it needs from outside once comes
    from `begin`.

    `others` plays who else is there, such as a card in the field. It goes on a little each time that the program is looked
    at. It yields nothing where it has to wait, and what it looked at, what it got and what it wanted where it knows.
    `make_card` makes the image of the SD card from the folder that the arguments then name too, in another one.
    `meanwhile` is between two looks at the program."""
    parser = argparse.ArgumentParser(description=description, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    if make_card:
        parser.add_argument("files", type=Path)
    parser.add_argument("--pictures", type=Path)
    given = parser.parse_args()

    scratch = tempfile.TemporaryDirectory(prefix="trial-card-")
    if make_card:
        card = make_card(given.files, Path(scratch.name))
    try:
        with Trial(given.firmware.absolute(), given.emulator.absolute(), card=card, keys=keys) as trial:
            begin(trial)
            code, count = follow(trial, others(trial) if others else iter(()), meanwhile)
            pictures = trial.after(PICTURES) if given.pictures and count else b""
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4

    if given.pictures:
        given.pictures.mkdir(parents=True, exist_ok=True)
        for at in range(count):
            (given.pictures / f"{at}.pbm").write_bytes(picture(pictures[at * 1024 :][:1024]))
    return code
