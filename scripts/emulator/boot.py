#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Boots a firmware in the emulator, presses its keys, and says whether it held.

    boot.py FIRMWARE [STEP...] [-- OPTIONS OF THE EMULATOR]

FIRMWARE is an .elf, a .dfu, or an update package (.tgz). Once it shows something, the steps run in order:

    press:KEY[:MS]   up, down, left, right, ok or back, held for MS milliseconds (100)
    wait:SECONDS     an hour at most, as for a key
    expect:FILE      wait until the screen is this one: a picture from docs/screens, or text as `show` prints it, where
                     a `?` stands for dots that may be anything. It is read before the start, so it has to be there
    shot:FILE        the screen as a picture like those in docs/screens (.png), or as text (.txt)
    show             the screen as text, printed. Without steps, this is the only one
    set:PART:WHAT:VALUE
                     what is outside of the firmware: gauge:soc:9 is a battery with 9 %, and charger:usb:true a cable. The
                     emulator's README has all of them
    log              what the firmware logged, printed. It is told after a crash too: ours starts again then, and says
                     there what went wrong
                     It takes an .elf, and defmt-print in the PATH (cargo install --locked defmt-print). Ours only logs
                     when it was built for a probe: cargo firmware --locked --features probe

After a crash of ours it prints the call of `cargo crash` that says in which function and line that was.

It ends with 0 when the firmware held and every screen was as expected, 1 when the firmware crashed, 2 when the call was
wrong, 3 when a screen was not as expected or never came, 4 when the emulator did not run, stopped or hung, and 5 when
this script is what broke. Only a crash of the firmware ends with 1.

scripts/emulator/setup.sh gets the emulator. See docs/architecture/emulator.md.
"""

import argparse
import json
import os
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time
import traceback
import zlib
from collections.abc import Callable
from contextlib import suppress
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
from pathlib import Path

from built import complaint
from trial import end_when_stopped, more_flash

CACHE = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
EMULATOR = Path(os.environ.get("OXIFLIPPER_EMULATOR") or CACHE / "oxiflipper/emulator").absolute()
KEYS = ("up", "down", "left", "right", "ok", "back")
WIDTH, HEIGHT = 128, 64
RAM, RAM_SIZE = 0x2000_0000, 192 * 1024
CPU = "/machine/soc/armv7m/nvic"
CRASH = b"oxi crash 1\0"
"""How the record of a crash of ours starts, in crates/services/src/record.rs. It stays there after the start that told it."""

# How crates/simulator/src/sheet.rs draws a screen: squares of 4 pixels, and 3 dots of light around them.
SCALE, EDGE = 4, 3
PALETTE = bytes.fromhex("ff8c29 1b120c fff6ec")

CRASHED, WRONG_CALL, OTHER_SCREEN, NO_EMULATOR, BROKEN = 1, 2, 3, 4, 5


def record(ram: bytes) -> int | None:
    """Where the record of a crash of ours is. A firmware on its way through the memory, such as one in an update that is
    checked, has the same words in its code, but not the sum of what follows them."""
    at = -1
    while (at := ram.find(CRASH, at + 1)) >= 0:
        if at + 96 * 4 > len(ram):
            return None
        _, total, *body = struct.unpack_from("<93I", ram, at + len(CRASH))
        found = 0x811C_9DC5
        for word in body:
            found = (found ^ word) * 0x0100_0193 & 0xFFFF_FFFF
            found = (found << 5 | found >> 27) & 0xFFFF_FFFF
        if found == total:
            return at
    return None


def crashed_at(ram: bytes, at: int) -> tuple[str, list[str]]:
    """Where that crash was, as the device shows it, and who called whom. Both are for `cargo crash`."""
    words = struct.unpack_from("<96I", ram, at)
    place = ram[at + 4 * 51 : at + 4 * 51 + words[45]].decode(errors="replace")
    return place, [f"{word:08x}" for word in words[28:44] if word]


class Failure(Exception):
    def __init__(self, code: int, message: str):
        super().__init__(message)
        self.code = code


sys.path.insert(0, str(EMULATOR / "scripts"))
try:
    (EMULATOR / "build/qemu/qemu-system-arm").stat()
    import fe_screen
    from fe_monitor import Monitor

    # The launcher knows how Momentum says that it crashed. Its file has no suffix, so a plain import does not find it.
    loader = SourceFileLoader("flipperemu", str(EMULATOR / "flipperemu"))
    flipperemu = module_from_spec(spec_from_loader(loader.name, loader))
    loader.exec_module(flipperemu)
except Exception as error:  # Whatever breaks here is theirs, and must not end with 1.
    print(f"There is no whole emulator in {EMULATOR}: run scripts/emulator/setup.sh ({error})", file=sys.stderr)
    sys.exit(NO_EMULATOR)

if why := complaint(EMULATOR):
    print(why, file=sys.stderr)
    sys.exit(NO_EMULATOR)


class Line(Monitor):
    """What we say to the emulator. All of it goes through `cmd`: `press` and `screenshot` call it too."""

    def cmd(self, line: str) -> str:
        try:
            return super().cmd(line)
        except OSError as error:
            why = "The emulator hangs, or is gone, as it is when the firmware turns the power off."
            raise Failure(NO_EMULATOR, f"{why}\n{error}") from None


Dots = bytes
"""Row by row, 1 for a dark dot."""


def write_png(dots: Dots, path: Path) -> None:
    across, down = WIDTH + 2 * EDGE, HEIGHT + 2 * EDGE
    rows = bytearray()
    for y in range(down):
        inside = EDGE <= y < EDGE + HEIGHT
        row = dots[(y - EDGE) * WIDTH : (y - EDGE + 1) * WIDTH] if inside else bytes(WIDTH)
        pixels = b"".join(bytes([dot]) * SCALE for dot in bytes(EDGE) + row + bytes(EDGE))
        rows += (b"\0" + pixels) * SCALE

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", across * SCALE, down * SCALE, 8, 3, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"PLTE", PALETTE)
        + chunk(b"IDAT", zlib.compress(bytes(rows)))
        + chunk(b"IEND", b"")
    )


def read_png(data: bytes) -> Dots:
    """A picture that `cargo screens` or `shot` made, held in landscape or in portrait."""
    at, chunks = 8, dict[bytes, bytes]()
    while at < len(data):
        (length,), kind = struct.unpack_from(">I", data, at), data[at + 4 : at + 8]
        chunks[kind] = chunks.get(kind, b"") + data[at + 8 : at + 8 + length]
        at += length + 12
    across, down, depth, color, *_ = struct.unpack(">IIBBBBB", chunks[b"IHDR"])
    landscape, portrait = [((a + 2 * EDGE) * SCALE, (b + 2 * EDGE) * SCALE) for a, b in ((WIDTH, HEIGHT), (HEIGHT, WIDTH))]
    if (across, down) not in (landscape, portrait) or (depth, color) != (8, 3):
        raise ValueError("another size or other colors")

    raw, rows = zlib.decompress(chunks[b"IDAT"]), [bytes(across)]
    for y in range(down):
        how, *line = raw[y * (across + 1) : (y + 1) * (across + 1)]
        above = rows[-1]
        for x, value in enumerate(line):
            left, up, corner = (line[x - 1], above[x], above[x - 1]) if x else (0, above[x], 0)
            nearest = min((left, up, corner), key=lambda near: abs(left + up - corner - near))
            line[x] = value + (0, left, up, (left + up) // 2, nearest)[how] & 0xFF
        rows.append(bytes(line))

    def dark(x: int, y: int) -> int:
        return int(rows[1 + (EDGE + y) * SCALE][(EDGE + x) * SCALE] == 1)

    if (across, down) == landscape:
        return bytes(dark(x, y) for y in range(HEIGHT) for x in range(WIDTH))
    return bytes(dark(HEIGHT - 1 - y, x) for y in range(HEIGHT) for x in range(WIDTH))


def read_screen(path: Path) -> tuple[Dots, bytes]:
    """The dots, and which of them count."""
    data = path.read_bytes()
    if not data.startswith(b"\x89PNG"):
        text = data.decode()
        if len(text.splitlines()) != HEIGHT // 2:
            raise ValueError(f"{path} is not a screen as `show` prints it, which has {HEIGHT // 2} lines")
        return fe_screen.from_text(text)
    try:
        return read_png(data), b"\1" * (WIDTH * HEIGHT)
    except (struct.error, zlib.error, LookupError, ValueError) as error:
        raise ValueError(f"{path} is not a picture of one screen from `cargo screens` or `shot`: {error}") from None


def unused(stack: bytes) -> int:
    """How much of a stack still has what it was filled with at the start. The one of the card is the first thing in the
    memory, so this is what it had left when it is asked of all of that."""
    return len(stack) - len(stack.lstrip(b"\xcc"))


def logged(ram: bytes) -> bytes:
    """The last of what our firmware logged through RTT, as probes read it: a ring in its RAM."""
    block = ram.find(b"SEGGER RTT\0")
    if block < 0:
        return b""
    ring, size, end = struct.unpack_from("<III", ram, block + 28)
    kept = ram[ring - RAM : ring - RAM + size]
    return (kept[end:] + kept[:end]).lstrip(b"\0")


def in_words(kept: bytes, elf: Path) -> str | None:
    """What `logged` found, which only the program that logged it can tell. Nothing without defmt-print."""
    reader = shutil.which("defmt-print")
    return reader and subprocess.run([reader, "-e", str(elf)], input=kept, stdout=subprocess.PIPE).stdout.decode()


class Flipper:
    def __init__(self, firmware: Path, card: Path | None, options: list[str], patience: float):
        self.firmware, self.patience = firmware, patience
        self.name = f"boot-{os.getpid()}"
        self.folder = EMULATOR / "devices" / self.name
        self.scratch = tempfile.TemporaryDirectory(prefix="oxiflipper-")
        self.said = Path(self.scratch.name) / "said"
        call = ["run", "--firmware", str(firmware.absolute()), "--headless", "--audio", "none"]
        if more := more_flash(firmware.read_bytes()):
            (place := Path(self.scratch.name) / "more").write_bytes(more)
            more = "-global", f"stm32wb55-soc.more-memory={place}"
            options = [*options, *(() if "--" in options else ("--",)), *more]
        if card:
            self.folder.mkdir(parents=True)
            (self.folder / "sd.img").symlink_to(card.absolute())
        elif firmware.suffix != ".tgz":
            call.append("--no-sd")
        with self.said.open("wb") as said:
            self.process = subprocess.Popen(
                self.launcher(*call, *options), stdin=subprocess.DEVNULL, stdout=said, stderr=said, start_new_session=True
            )
        self.monitor: Line | None = None

    def launcher(self, *call: str) -> list[str]:
        return [sys.executable, str(EMULATOR / "flipperemu"), "--device", self.name, *call]

    def close(self) -> None:
        if self.monitor:
            self.monitor.close()
        self.process.terminate()
        with suppress(subprocess.TimeoutExpired):
            self.process.wait(10)
        # The launcher passes that on. An emulator that hangs ignores it, and one that was only starting never hears of it.
        with suppress(ProcessLookupError):
            os.killpg(self.process.pid, signal.SIGKILL)
        self.process.wait()
        shutil.rmtree(self.folder, ignore_errors=True)
        self.scratch.cleanup()

    def connect(self) -> None:
        end = time.monotonic() + 60  # A package is unpacked on a new card first.
        while self.monitor is None:
            if self.process.poll() is not None or time.monotonic() > end:
                raise Failure(NO_EMULATOR, f"The emulator did not start.\n{self.said.read_text(errors='replace')}")
            try:
                self.monitor = Line(str(self.folder / "monitor.sock"))
            except OSError:
                time.sleep(0.05)

    def start(self) -> None:
        self.connect()
        if not self.wait_for(any):
            raise Failure(OTHER_SCREEN, f"Nothing on the screen after {self.patience:g} s.")

    def command(self, line: str) -> str:
        assert self.monitor
        return self.monitor.cmd(line)

    def ram(self) -> bytes:
        copy = Path(self.scratch.name) / "ram"
        self.command(f'pmemsave {RAM} {RAM_SIZE} "{copy}"')
        ram = copy.read_bytes()
        # Linux writes a file that is replaced to the disk at once, and the emulator would stand still for as long.
        copy.unlink()
        return ram

    def check(self) -> None:
        assert self.monitor
        fault = json.loads(self.command(f"qom-get {CPU} last-fault"))  # A text, empty when there was none.
        # Momentum crashes without a fault: it writes why to its log and halts, or leaves a note and starts again.
        halt = flipperemu.firmware_halt(flipperemu.Device(self.name), self.monitor)
        note = flipperemu.last_fault(self.monitor)
        # Ours starts again, and sleeps in the same two instructions as a halt. Only one that says so is one.
        if fault or note or (halt and halt["kind"]) or record(self.ram()) is not None:
            raise Failure(CRASHED, "The firmware crashed.")

    def screen(self) -> Dots:
        assert self.monitor
        self.check()
        picture = Path(self.scratch.name) / "screen.ppm"
        self.monitor.screenshot(str(picture))
        return fe_screen.from_ppm(picture.read_bytes())

    def wait_for(self, is_right: Callable[[Dots], bool]) -> bool:
        end = time.monotonic() + self.patience
        while True:
            # A look goes through the disk, and can take seconds on a busy computer. The last one starts after the end.
            is_last = time.monotonic() > end
            if is_right(self.screen()):
                return True
            if is_last:
                return False
            time.sleep(0.05)

    def press(self, key: str, milliseconds: int) -> None:
        assert self.monitor
        self.check()  # The first key after a crash of Momentum wipes its note.
        self.monitor.press(key, milliseconds)

    def expect(self, path: Path, wanted: tuple[Dots, bytes]) -> None:
        if not self.wait_for(lambda dots: fe_screen.differing(dots, *wanted) == 0):
            now = self.screen()
            differing = fe_screen.differing(now, *wanted)
            raise Failure(OTHER_SCREEN, f"The screen is not {path}: {differing} dots differ.\n{fe_screen.to_text(now)}")

    def shot(self, path: Path) -> None:
        dots = self.screen()
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            if path.suffix == ".png":
                write_png(dots, path)
            else:
                path.write_text(fe_screen.to_text(dots))
        except OSError as error:
            raise Failure(WRONG_CALL, f"The screen cannot be kept: {error}") from None

    def set(self, part: str, what: str, value: str) -> None:
        if answer := self.command(f"qom-set /machine/{part} {what} {value}").strip():
            raise Failure(WRONG_CALL, f"{part}:{what}:{value}: {answer}")

    def show(self) -> None:
        print(fe_screen.to_text(self.screen()), end="", flush=True)

    def log(self) -> None:
        kept = logged(self.ram())
        elf = self.folder / "firmware.elf"  # The emulator keeps it when that is what it was given, whatever its name.
        if kept and elf.exists() and (said := in_words(kept, elf)) is not None:
            print(said, end="", flush=True)
        elif kept:
            print("It logged. Showing it takes an ELF, and defmt-print in the PATH:")
            print("cargo install --locked defmt-print", flush=True)

    def walk(self, steps: list[Callable[["Flipper"], None]]) -> None:
        self.start()
        for step in steps:
            step(self)
        self.check()

    def tell_fault(self) -> None:
        """In words, with the function and the line. We can ask nothing more after this."""
        assert self.monitor
        ram = self.ram()
        if (at := record(ram)) is not None:
            place, callers = crashed_at(ram, at)
            print("cargo crash", self.firmware, place, *callers, file=sys.stderr)
        self.monitor.close()  # It takes one at a time.
        status = subprocess.run(self.launcher("status"), capture_output=True, text=True)
        lines = [line for line in status.stdout.splitlines() if line.startswith(("firmware", "fault"))]
        print("\n".join(lines) or status.stderr, file=sys.stderr)


def code_of(work: Callable[[], None]) -> int:
    try:
        work()
        return 0
    except Failure as failure:
        print(failure, file=sys.stderr, flush=True)
        return failure.code


def seconds(text: str) -> float:
    value = float(text)
    if not 0 <= value <= 3600:
        raise ValueError(f"{text} s is not a time from 0 to an hour")
    return value


def step(text: str) -> Callable[[Flipper], None]:
    kind, _, rest = text.partition(":")
    match kind:
        case "press":
            key, _, held = rest.partition(":")
            if key not in KEYS:
                raise ValueError(f"{text}: a key is one of {', '.join(KEYS)}")
            milliseconds = int(held or 100)
            if not 1 <= milliseconds <= 3_600_000:
                raise ValueError(f"{text}: a key is held from 1 ms to an hour")
            return lambda flipper: flipper.press(key, milliseconds)
        case "wait":
            pause = seconds(rest)
            return lambda _: time.sleep(pause)
        case "expect":
            path = Path(rest)
            wanted = read_screen(path)
            return lambda flipper: flipper.expect(path, wanted)
        case "shot" if Path(rest).suffix in (".png", ".txt"):
            return lambda flipper: flipper.shot(Path(rest))
        case "set" if rest.count(":") == 2:
            return lambda flipper: flipper.set(*rest.split(":"))
        case "show" if not rest:
            return Flipper.show
        case "log" if not rest:
            return Flipper.log
    raise ValueError(f"{text}: no such step")


def main() -> int:
    call, options = sys.argv[1:], list[str]()
    if "--" in call:
        cut = call.index("--")
        call, options = call[:cut], call[cut + 1 :]
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path, metavar="FIRMWARE")
    parser.add_argument("steps", nargs="*", metavar="STEP")
    parser.add_argument("--card", type=Path, metavar="IMAGE", help="its SD card. What it writes stays in the image")
    parser.add_argument("--patience", type=seconds, default=10, metavar="SECONDS", help="to wait for a screen (10)")
    given = parser.parse_intermixed_args(call)
    try:
        for path in (given.firmware, given.card):
            if path and not path.is_file():
                raise ValueError(f"{path} is not a file")
        steps = [step(text) for text in given.steps or ["show"]]
    except (OSError, ValueError) as error:
        parser.error(str(error))

    end_when_stopped()
    flipper = Flipper(given.firmware, given.card, options, given.patience)
    try:
        code = code_of(lambda: flipper.walk(steps))
        if code == CRASHED:
            code_of(flipper.log)
            flipper.tell_fault()
        return code
    finally:
        flipper.close()


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception:  # Python would end with 1, which says that the firmware crashed.
        traceback.print_exc()
        sys.exit(BROKEN)
