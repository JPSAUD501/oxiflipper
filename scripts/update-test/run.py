#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Walks through updates in the emulator, with the battery taken out on the way, and says whether the device came back.

    cargo bundle
    cargo bundle --example update_test
    run.py [--cuts N] [--seed N] [--pictures FOLDER] [--port target/bundle/update_test] [--momentum FOLDER]
           target/bundle/oxiflipper-0.1.0

What it looks at is the flash, the light, the display and the program that runs. The device has the older of two firmwares,
and a card with a package of the new one. Both are the one of the bundle, and each has up to 200 KB of its own behind it, as
much as there is room for, so that there is something to write.

The card has files of the firmware before too, and the list that says so. What the new firmware loads takes their place when
it is there, and not while the older one can still start.

It also listens to what the resident part and the updater tell the two radio chips before anything else.

A step that fails says what it waited for and for how long, each color of the light with the second when it came, what
ran, what the journal and the words beside the clock had, where the chip stopped, and the last lines of the firmware's
log. For the last two it needs the programs that `cargo bundle` left beside the package, and defmt-print in the PATH.

--port FOLDER is the bundle of firmware/examples/update_test.rs, which asks for an update as a person does: over the port of
the firmware, with OK. It has to refuse a package for each reason there is, and say once how an update ended.
--cuts N takes the battery out up to three times in each of N updates, at any moment (20). The seed chooses the moments.
--pictures FOLDER gets each picture that the updater shows in the first step and with a package that is damaged. The
words of both have to be those of docs/screens, for somebody who reads Portuguese and holds the device upright.
--momentum FOLDER is the folder of a release of Momentum, unpacked: `f7-update-mntm-012` of its .tgz. Then a device also
goes there with our updater, and comes back with theirs. That takes some minutes.

It needs mtools, dosfstools and the emulator of scripts/emulator/setup.sh. It ends with 0 when all of it went well.
"""

import argparse
import hashlib
import io
import os
import random
import re
import shutil
import signal
import struct
import subprocess
import sys
import tarfile
import tempfile
import textwrap
import time
import zlib
from collections import Counter
from collections.abc import Callable
from contextlib import suppress
from dataclasses import dataclass
from pathlib import Path
from typing import NoReturn

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from boot import (
    EMULATOR,
    HEIGHT,
    RAM,
    RAM_SIZE,
    WIDTH,
    Failure,
    Line,
    fe_screen,
    flipperemu,
    in_words,
    logged,
    read_screen,
    write_png,
)
from fe_cov import Elf

START, PAGE, SIZE = 0x0800_0000, 4096, 1 << 20
RESIDENT, FIRMWARE = 6 * PAGE, 8 * PAGE
"""Where the part that always stays ends, and where the firmware starts. The journal is between them."""
WRITING, TRYING = 1, 3
"""What the journal says while the firmware is not whole, and until it said that it works."""
ST = range(0x1FFF_0000, 0x1FFF_7000)
OFF, BLUE, PURPLE, WHITE, RED = "000000", "0000ff", "ff00ff", "ffffff", "ff0000"
COLORS = {OFF: "off", BLUE: "blue", PURPLE: "purple", WHITE: "white", RED: "red", "00ff00": "green"}
JOURNAL = {0: "nothing to go on with", WRITING: "the firmware is not whole", 2: "files come next", TRYING: "on trial"}

MODE, UPDATE = 0x10F1, 3 << 16
"""The two words beside the clock with which a firmware asks for an update."""
NOTES, IT_WORKS = 0x4000_2890, 0x0F11_0100
"""The word beside the clock where a firmware on trial says that it works."""
PULLS, HELD = 0x5800_0420, [0, 1 << 8, 1 << 0, 1 << 1 | 1 << 8 | 1 << 9 | 1 << 13]
"""The pulls that stay on through a restart: up and down for port A, and then for port B."""
SAVED, SAVED_WORDS = 4240, 4160
"""The size of what the emulator keeps while it is off, and where the words beside the clock are in it."""

ASKED = "Language: pt-BR\nHeld: upright\nBar: 52\nLeft: 58\n"
"""What a firmware leaves for the updater: how whoever asked for the update reads, and where the bar and the time are."""
STAGES = ("minute", "goes-on")
"""What it says on the way from there, as docs/screens has it."""
SCREENS = Path(__file__).resolve().parents[2] / "docs/screens/update"

ORDERS = [("cc1101", "30"), ("cc1101", "022e"), ("cc1101", "39"), ("st25r3916", "c2"), ("st25r3916", "0200")]
"""What both programs tell the radio chips. The CC1101 is reset, lets go of its data pin, and sleeps when it is let go of
(SWRS061I). The ST25R3916 ends all that it does, and then has neither field, receiver nor oscillator (DS12484)."""
LOADED = "oxiflipper/parts"
BEFORE = {f"{LOADED}/{name}.piece": f"{name} of the firmware before".encode() for name in ("theme", "gone")}
"""What the older firmware has on the card. The new one has other code for the first and nothing like the second."""
SHORTEST = 100
"""In ns. Neither data sheet asks for more between two edges, or between two times that a chip is selected."""

STORE = 209 * PAGE
"""The first page with what outlives an update."""

TAIL = 200 << 10
"""How much each firmware has at most that the other one has not."""
END = 816 << 10
"""Where the pages of a firmware end. What comes after them is kept, and no update of ours may write it."""
FREE = 64
"""How many megabytes a card has for what an update puts on it."""
LINES = 12
"""How many of the log to show."""
AFTER_YES = ("update.going", "update.install", "update.refused", "update.battery", "update.no-updater")
"""The screens that a yes to a package leads to, which then leads from one to the next by itself."""
VERSION_SIZE = 20, 8
"""In dots, of a version like 0.1.0 in a text."""
PATIENCE = 900
"""How many seconds to wait for what the device does by itself. A package has 10 MB of parts to put on the card, which takes
300 and more while the computer builds something too."""


class Wrong(Exception):
    pass


@dataclass
class Heard:
    """What a radio chip heard while it was selected. The times are in ns."""

    start: int
    end: int
    chip: str
    lead: int
    """From there to the first edge of the clock."""
    shortest: int
    """Of all the times between one thing on the wires and the next."""
    text: str

    @staticmethod
    def read(line: str) -> "Heard":
        start, end, chip, lead, *others, text = line.split()
        shortest = min(int(time) for time in [lead, *others] if int(time) >= 0)
        return Heard(int(start), int(end), chip, int(lead), shortest, text.removesuffix("+0"))


def tool(*call: object) -> bytes:
    done = subprocess.run([str(part) for part in call], capture_output=True)
    if done.returncode:
        raise Wrong(f"{call[0]}: {done.stderr.decode(errors='replace')}")
    return done.stdout


def pieces(package: Path) -> list[tuple[int, bytes]]:
    """What a package writes, and where."""
    data = (package / "firmware.dfu").read_bytes()
    (count,), at, out = struct.unpack_from("<I", data, 11 + 270), 11 + 274, []
    for _ in range(count):
        address, length = struct.unpack_from("<II", data, at)
        out.append((address - START, data[at + 8 : at + 8 + length]))
        at += 8 + length
    return out


def grow(bundle: Path, package: Path, tail: bytes) -> None:
    """The same package with this after its firmware."""
    shutil.copytree(bundle, package)
    (address, image), *others = pieces(bundle)
    if others:
        raise Wrong("The bundle writes in more than one piece now.")
    image += tail
    old = (bundle / "firmware.dfu").read_bytes()
    element = struct.pack("<II", START + address, len(image)) + image
    # What is before the piece: the file with its length, and the target with the length of its pieces.
    head = struct.pack("<5sBIB", b"DfuSe", 1, 11 + 274 + len(element), 1)
    target = old[11 : 11 + 266] + struct.pack("<II", len(element), 1)
    data = head + target + element + old[-16:-4]
    (package / "firmware.dfu").write_bytes(data + struct.pack("<I", zlib.crc32(data) ^ 0xFFFF_FFFF))


def written(flash: bytes, package: list[tuple[int, bytes]]) -> bytes:
    image = bytearray(flash)
    for at, piece in package:
        image[at : at + len(piece)] = piece
    return bytes(image)


def described(package: Path, changes: dict[str, str]) -> None:
    """Changes lines of its description, by their names, and adds those that are not there."""
    path = package / "update.fuf"
    lines = dict(line.split(":", 1) for line in path.read_text().splitlines())
    path.write_text("".join(f"{name}:{value}\n" for name, value in (lines | changes).items()))


def list_of(files: dict[str, bytes]) -> bytes:
    """The list of the files that came with a firmware."""
    folders = sorted({str(parent) for name in files for parent in Path(name).parents} - {"."})
    lines = [f"F:{hashlib.md5(data).hexdigest()}:{len(data)}:{name}" for name, data in files.items()]
    return "\n".join(["V:0", "T:0", *(f"D:{folder}" for folder in folders), *lines, ""]).encode()


def put(card: Path, files: dict[str, bytes]) -> None:
    """Puts these on a card, in folders that may not be there yet."""
    with tempfile.TemporaryDirectory(prefix="update-test-") as scratch:
        for name, data in files.items():
            path = Path(scratch, name)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        tool("mcopy", "-s", "-o", "-i", card, *Path(scratch).iterdir(), "::")


def pieces_of(package: Path) -> dict[str, bytes]:
    """The files with code of its firmware that `cargo firmware` cut out of it."""
    with tarfile.open(package / "resources.tar.gz") as files:
        names = [name for name in files.getnames() if name.startswith(LOADED) and name.endswith(".piece")]
        return {name: inside.read() for name in names if (inside := files.extractfile(name))}


def make_card(path: Path, free: int, packages: dict[str, Path], asks_for: str | None) -> None:
    """As large as what goes on it, with at least so many megabytes for what the device puts there."""
    files = [file.stat().st_size for package in packages.values() for file in package.rglob("*") if file.is_file()]
    # A file takes whole clusters of 512 bytes, and each of them has 4 more in both tables.
    takes = sum(-(-size // 512) * (512 + 2 * 4) for size in files)
    # The emulator only takes a power of two.
    megabytes = 1 << (-(-takes >> 20) + free - 1).bit_length()
    path.unlink(missing_ok=True)
    tool("truncate", "-s", f"{megabytes}M", path)
    tool("mkfs.vfat", "-F", "32", "-s", "1", path)
    tool("mmd", "-i", path, "::update")
    for name, package in packages.items():
        tool("mcopy", "-s", "-i", path, package, f"::update/{name}")
    if asks_for is None:
        return
    pointer = path.with_suffix(".fupdate")
    pointer.write_text(f"/ext/update/{asks_for}/update.fuf")
    tool("mcopy", "-i", path, pointer, "::.fupdate")
    asked = path.with_suffix(".asked")
    asked.write_text(ASKED)
    tool("mcopy", "-i", path, asked, "::update/.asked")


def free_on(card: Path) -> int:
    """In bytes."""
    last = tool("mdir", "-i", card, "::").decode().strip().splitlines()[-1]
    return int("".join(re.findall(r"\d+", last)))


def drawn(name: str) -> bytes:
    """What the simulator drew for the reader of these packages."""
    return read_screen(SCREENS / f"updater.{name}.portrait.pt-BR.png")[0]


def words(screen: bytes) -> bytes:
    """What is under the bar, in portrait: there the rows of the display are the columns, and the bar has a line at its
    foot."""
    columns = [screen[x::WIDTH] for x in range(WIDTH)]
    foot = max((x for x, column in enumerate(columns) if sum(column) > HEIGHT * 3 // 4), default=0)
    return b"".join(columns[foot + 1 :])


class Flipper:
    """A device that keeps its flash and its card when it is off."""

    def __init__(self, scratch: Path, flash: bytes, card: Path | None, elf: Path):
        self.name = f"update-{os.getpid()}"
        self.folder = EMULATOR / "devices" / self.name
        shutil.rmtree(self.folder, ignore_errors=True)
        self.folder.mkdir(parents=True)
        self.image = self.folder / "flash.img"
        self.image.write_bytes(flash)
        self.resident, self.elf = flash[:RESIDENT], elf
        self.saved = scratch / "saved"
        self.has_card = card is not None
        if card:
            (self.folder / "sd.img").symlink_to(card)
        self.process: subprocess.Popen[bytes] | None = None
        self.monitor: Line | None = None
        self.shown = list[bytes]()
        """Each picture of the updater that was seen."""

    def __enter__(self) -> "Flipper":
        return self

    def __exit__(self, _: object, why: BaseException | None, __: object) -> None:
        if isinstance(why, Wrong) and self.monitor:
            # When nothing more can be asked, what went wrong still counts.
            with suppress(Failure, OSError):
                why.add_note(self.tell())
        self.off()
        shutil.rmtree(self.folder, ignore_errors=True)

    def on(self, *options: str, asks: bool = False) -> None:
        """With `asks` it starts as after a firmware that asked for the update of the card, and else as after the battery
        was out."""
        kept = self.folder / "nvram.bin"
        kept.unlink(missing_ok=True)
        if asks:
            if not self.saved.exists():
                self.start()
                assert self.monitor and self.process
                with suppress(Failure):
                    self.monitor.cmd("quit")
                self.process.wait(20)
                shutil.copy(kept, self.saved)
                self.off()
            words = bytearray(self.saved.read_bytes())
            if len(words) != SAVED:
                raise Wrong("The emulator keeps something else than it did, so nobody knows where the words are.")
            struct.pack_into("<II", words, SAVED_WORDS, MODE, UPDATE)
            kept.write_bytes(words)
        self.start(*options)

    def start(self, *options: str) -> None:
        call = [sys.executable, str(EMULATOR / "flipperemu"), "--device", self.name, "run", "--headless", "--audio", "none"]
        if not self.has_card:
            call.append("--no-sd")
        with (self.folder / "said").open("wb") as said:
            self.process = subprocess.Popen(
                [*call, "--", *options], stdin=subprocess.DEVNULL, stdout=said, stderr=said, start_new_session=True
            )
        end = time.monotonic() + 30
        while self.monitor is None:
            if self.process.poll() is not None or time.monotonic() > end:
                raise Wrong((self.folder / "said").read_text(errors="replace"))
            with suppress(OSError):
                self.monitor = Line(str(self.folder / "monitor.sock"))
            time.sleep(0.02)

    def off(self) -> None:
        """At once, as when the battery comes out."""
        if self.monitor:
            self.monitor.close()
        if self.process:
            with suppress(ProcessLookupError):
                os.killpg(self.process.pid, signal.SIGKILL)
            self.process.wait()
        self.process = self.monitor = None
        for name in ("monitor.sock", "run.json"):
            (self.folder / name).unlink(missing_ok=True)

    def command(self, line: str) -> str:
        assert self.monitor
        return self.monitor.cmd(line)

    def hold(self, key: str, milliseconds: int = 100) -> None:
        """Comes back at once, with the key still down."""
        self.command(f"sendkey {({'ok': 'ret', 'back': 'backspace'}).get(key, key)} {milliseconds}")

    def press_until(self, key: str, what: Callable[[], bool]) -> None:
        """Again and again, because it can still be busy with the key before this one."""
        for _ in range(PATIENCE):
            self.hold(key)
            again = time.monotonic() + 1
            while time.monotonic() < again:
                if what():
                    return
                time.sleep(0.02)
        raise Wrong(f"It was told {key} for {PATIENCE} s, and does not hear it.")

    def light(self) -> str:
        return self.command("qom-get /machine/led led").strip().strip('"')

    def screen(self) -> bytes:
        path = self.folder / "screen.ppm"
        assert self.monitor
        self.monitor.screenshot(str(path))
        return fe_screen.from_ppm(path.read_bytes())

    def look(self) -> None:
        """Keeps the picture, when the updater shows another one. The resident part shows none."""
        if self.light() in (PURPLE, WHITE, RED) and RAM <= self.runs() < RAM + RAM_SIZE:
            screen = self.screen()
            if any(screen) and self.shown[-1:] != [screen]:
                self.shown.append(screen)

    def runs(self) -> int:
        """The address that the core is at."""
        line = next(line for line in self.command("info registers").splitlines() if "R15=" in line)
        return int(line.split("R15=")[1].split()[0], 16)

    def is_in_recovery(self) -> bool:
        """The light goes between white and blue by itself. The emulator then gives the brightest that it gets."""
        blinks = self.command("qom-get /machine/led blinking").strip() == "true"
        runs = blinks and self.light() == WHITE and self.runs() - START < RESIDENT
        return runs and self.flash()[:RESIDENT] == self.resident

    def notes(self) -> int:
        return int(self.command(f"xp /1wx {NOTES:#x}").split(":")[1].split()[0], 16)

    def says_that_it_works(self) -> bool:
        return self.notes() == IT_WORKS

    def part(self, name: str, what: str) -> str:
        return self.command(f"qom-get /machine/{name} {what}").strip().strip('"')

    def heard(self) -> list[Heard]:
        """What the radio chips heard on pins that a program moved by hand, since the emulator started."""
        said = self.part("radio-wires", "heard")
        if said.startswith("Error"):
            raise Wrong(f"The emulator has not all of scripts/emulator/patches: {said}")
        return [Heard.read(line) for line in said.split(";") if line]

    def check_pulls(self) -> None:
        """The motor, the speaker, the infrared light, the RFID coil and two wires of the display never float."""
        said = self.command(f"xp /4wx {PULLS:#x}").split(":")[1]
        if [int(word, 16) for word in said.split()[:4]] != HELD:
            raise Wrong(f"These wires are held: {said}")

    def flash(self) -> bytes:
        return self.image.read_bytes()

    def says(self) -> list[str]:
        """The whole lines of firmware/examples/update_test.rs since it started."""
        copy = self.folder / "ram"
        self.command(f'pmemsave {RAM} {RAM_SIZE} "{copy}"')
        ram = copy.read_bytes()
        # Linux writes a file that is replaced to the disk at once, and the emulator would stand still for as long.
        copy.unlink()
        # The mark is also in the packages, and a page of one can be in the memory while it is read.
        for found in re.finditer(re.escape(SAYS) + rb"(.{4})this is ", ram, re.DOTALL):
            (length,) = struct.unpack("<I", found[1])
            if length <= SAYS_MOST:
                return ram[found.end(1) :][:length].decode(errors="replace").split("\n")[:-1]
        return []

    def until_it_says(self, line: str) -> list[str]:
        self.until(f"the line {line!r}", lambda: any(line in said for said in self.says()))
        return self.says()

    def journal(self) -> int:
        """The kind of its newest line, and 0 for none."""
        pages, newest = self.flash()[RESIDENT:FIRMWARE], (0, 0)
        for at in range(0, len(pages), 512):
            slot = pages[at : at + 512]
            if slot[:4] == b"OXI1" and slot[-16:] != b"\xff" * 16:
                newest = max(newest, (struct.unpack_from("<I", slot, 504)[0], slot[4]))
        return newest[1]

    def tell(self) -> str:
        """All that can be known about what it does now."""
        assert self.monitor
        at, notes, journal, light = self.runs(), self.notes(), self.journal(), self.light()
        if START <= at < START + RESIDENT:
            runs = "the resident part"
        elif START + FIRMWARE <= at < START + SIZE:
            runs = "the firmware"
        elif RAM <= at < RAM + RAM_SIZE:
            runs = "a program in the memory, as the updater is"
        else:
            runs = "ST's bootloader" if at in ST else "something else"
        works = "said" if notes & 0x100 else "did not say"
        is_told = notes >> 16 == IT_WORKS >> 16
        lines = [
            f"light:   {COLORS.get(light, light)}",
            f"runs:    {runs}, at {at:#010x}",
            f"journal: {JOURNAL.get(journal, journal)}",
            f"trial:   {f'started {notes & 0xFF} times, and {works} that it works' if is_told else 'nothing is counted'}",
        ]
        copy = self.folder / "ram"
        self.command(f'pmemsave {RAM} {RAM_SIZE} "{copy}"')
        kept = logged(copy.read_bytes())
        if fault := flipperemu.cpu_fault(self.monitor):
            if self.elf.exists():
                # The launcher only looks for names in a program that has all of the flash, and ours shares it.
                program = Elf(self.elf)
                flipperemu.PLACES[self.name] = [program, program.functions(), None]
            place = flipperemu.fault_text(flipperemu.fault_named(flipperemu.Device(self.name), fault, lines=True))
            lines.append(f"fault:   {fault['count']}, and the last was {place}")
        if not kept:
            lines.append("log:     nothing")
        elif not self.elf.exists() or (said := in_words(kept, self.elf)) is None:
            lines.append(f"log:     there is one. To tell it takes defmt-print in the PATH, and {self.elf}")
        else:
            lines += ["log:", *(f"    {line}" for line in said.splitlines()[-LINES:] or ["nothing whole"])]
        return "\n".join(lines)

    def until(self, what: str, has_come: Callable[[], bool], seconds: float = PATIENCE) -> list[str]:
        """The colors of its light until then, in their order."""
        colors, start = list[tuple[str, float]](), time.monotonic()
        while not has_come():
            passed, color = time.monotonic() - start, self.light()
            if not colors or colors[-1][0] != color:
                colors.append((color, passed))
            # Nothing comes after the recovery until somebody presses a key.
            is_stuck = len(colors) > 1 and self.is_in_recovery() and not has_come()
            if passed > seconds or is_stuck:
                seen = ", ".join(f"{COLORS.get(color, color)} at {when:.1f} s" for color, when in colors)
                why = "it is in the recovery" if is_stuck else "it did not come"
                raise Wrong(f"It waited {passed:.1f} s for {what}, and {why}. Its light: {seen}.")
            self.look()
            time.sleep(0.02)
        return [color for color, _ in colors]

    def waits(self) -> None:
        self.until("the light of the recovery", self.is_in_recovery)


class Walk:
    PROGRAM = "oxiflipper"

    def __init__(self, bundle: Path, scratch: Path, pictures: Path | None):
        self.bundle, self.scratch, self.pictures = scratch / "package", scratch, pictures
        # The older firmware differs only in what comes after it, so this one is good for both.
        self.elf = bundle.absolute().parent / "build/thumbv7em-none-eabihf/release" / self.PROGRAM
        (at, image), *_ = pieces(bundle)
        self.tail = tail = min(TAIL, END - at - len(image))
        if tail < PAGE:
            raise Wrong("Nothing fits behind this firmware, so two of them would be the same.")
        grow(bundle, self.bundle, random.randbytes(tail))
        package = pieces(self.bundle)
        ((at, image),) = package
        older = [(at, image[:-tail] + random.randbytes(tail))]
        blank = b"\xff" * SIZE
        self.new, self.old = written(blank, package), written(blank, older)
        self.end = max(at + len(piece) for at, piece in package)
        self.card, self.used = scratch / "card", scratch / "used"
        make_card(self.card, FREE, {"new": self.bundle}, "new")
        put(self.card, {**BEFORE, "Manifest": list_of(BEFORE)})
        self.pieces = pieces_of(self.bundle)
        if not self.pieces:
            raise Wrong("This firmware has no piece, so this says nothing of them.")
        self.takes = 1.0
        """How long an update takes here, in seconds. A busy computer needs longer."""

    def flipper(self, flash: bytes, card: bool = True) -> Flipper:
        shutil.copy(self.card, self.used)
        return Flipper(self.scratch, flash, self.used if card else None, self.elf)

    def has(self, flipper: Flipper, firmware: bytes) -> bool:
        flash = flipper.flash()
        stays = flash[:RESIDENT] == self.new[:RESIDENT]
        return stays and flash[FIRMWARE : self.end] == firmware[FIRMWARE : self.end]

    def is_home(self, flipper: Flipper, firmware: bytes) -> bool:
        return self.has(flipper, firmware) and FIRMWARE <= flipper.runs() - START < self.end and any(flipper.screen())

    def keep(self, flipper: Flipper, name: str) -> None:
        if self.pictures:
            self.pictures.mkdir(parents=True, exist_ok=True)
            for number, screen in enumerate(flipper.shown):
                write_png(screen, self.pictures / f"{name}.{number:03}.png")

    def until_home(self, flipper: Flipper, firmware: bytes, seconds: float = PATIENCE) -> list[str]:
        which = "new" if firmware is self.new else "older"
        return flipper.until(f"the home of the {which} firmware", lambda: self.is_home(flipper, firmware), seconds)

    def there(self, name: str) -> bytes | None:
        try:
            return tool("mtype", "-i", self.used, f"::{name}")
        except Wrong:
            return None

    def has_pieces_of(self, firmware: bytes) -> None:
        """What a firmware loads is on the card while that one starts, and nothing of the other one."""
        right = self.pieces if firmware is self.new else BEFORE
        for name in {**self.pieces, **BEFORE}:
            if self.there(name) != right.get(name):
                raise Wrong(f"The card has another {name} than the firmware that runs.")

    def last(self) -> str:
        return tool("mtype", "-i", self.used, "::update/.last").decode()

    def update(self) -> None:
        """A firmware asks for it, and it is done."""
        with self.flipper(self.old) as flipper:
            flipper.on(asks=True)
            start = time.monotonic()
            colors = self.until_home(flipper, self.new)
            self.takes = time.monotonic() - start
            if PURPLE not in colors or flipper.journal() != TRYING or "Result: done" not in self.last():
                raise Wrong(f"{colors}, {flipper.journal()}\n{self.last()}")
            self.has_pieces_of(self.new)
            self.keep(flipper, "update")
            seen = {words(screen) for screen in flipper.shown}
            if missing := [stage for stage in STAGES if words(drawn(stage)) not in seen]:
                raise Wrong(f"It did not say these on the way: {missing}")
            rest = -(-self.end // PAGE) * PAGE
            if flipper.flash()[rest:] != self.old[rest:]:
                raise Wrong("Something after the firmware was written.")
            if self.rounds(flipper) < 3:
                raise Wrong("The resident part, the updater and the resident part again did not all stop the radios.")
            # It says that it works, and the next start writes that down.
            flipper.until("the word that it works", flipper.says_that_it_works)
            flipper.command("system_reset")
            flipper.until("a journal with nothing to go on with", lambda: flipper.journal() == 0)

    def rounds(self, flipper: Flipper) -> int:
        """How many times both radio chips were stopped. Nobody may have told them anything else."""
        heard = [(each.chip, each.text) for each in flipper.heard()]
        count = len(heard) // len(ORDERS)
        if heard != ORDERS * count:
            raise Wrong(f"The radio chips heard something else: {heard}")
        return count

    def radios(self) -> None:
        """The resident part stops both radio chips, whether the CC1101 says that it is ready or never does."""
        for is_silent in (False, True):
            with self.flipper(self.old[:FIRMWARE].ljust(SIZE, b"\xff")) as flipper:
                # 256 ns for each instruction, which is close to one beat of the 4 MHz that it starts with.
                flipper.on("-icount", "shift=8,sleep=off", *["-global", "flipper-wires.silent=on"][: 2 * is_silent])
                flipper.waits()
                if not self.rounds(flipper):
                    raise Wrong("Nobody stopped the radios.")
                heard = flipper.heard()[: len(ORDERS)]
                for each in heard:
                    # 2 ms are for a chip that never says that it is ready.
                    if each.shortest < SHORTEST or (each.lead > 2_000_000) != (is_silent and each.chip == "cc1101"):
                        raise Wrong(f"A chip was spoken to too early, too fast or too late: {each}")
                if min(after.start - before.end for before, after in zip(heard, heard[1:], strict=False)) < SHORTEST:
                    raise Wrong(f"A chip was not let go of for long enough: {heard}")
                subghz, nfc = flipper.part("subghz", "radio"), flipper.part("nfc", "radio")
                if not subghz.startswith("state=sleep") or nfc != "idle":
                    raise Wrong(f"They still do something: {subghz}, {nfc}")
                begin, end = heard[0].start / 1e6, heard[-1].end / 1e6
                which = "never answers" if is_silent else "answers"
                print(f"    A CC1101 that {which}: from {begin:.2f} to {end:.2f} ms, at 256 ns for an instruction")

    def cuts(self, count: int) -> None:
        """The battery comes out."""
        ways = Counter[str]()
        for _ in range(count):
            with self.flipper(self.old) as flipper:
                flipper.on(asks=True)
                for _ in range(random.randint(1, 3)):
                    if random.random() < 0.5:
                        time.sleep(random.uniform(0, self.takes))
                    else:
                        # The writing is a small part of the time, and the one that matters.
                        end = time.monotonic() + self.takes
                        while flipper.journal() != WRITING and time.monotonic() < end:
                            time.sleep(0.001)
                        time.sleep(random.uniform(0, self.takes / 4))
                    flipper.off()
                    half = not self.has(flipper, self.old) and not self.has(flipper, self.new)
                    ways["with half a firmware" if half else "with a whole one"] += 1
                    flipper.on()
                flipper.until(
                    "the home of either firmware",
                    lambda: self.is_home(flipper, self.old) or self.is_home(flipper, self.new),
                    max(PATIENCE, 4 * self.takes),
                )
                is_old = self.has(flipper, self.old)
                ways["the older one started" if is_old else "the new one started"] += 1
                self.has_pieces_of(self.old if is_old else self.new)
        print("   ", ", ".join(f"{what}: {times}" for what, times in sorted(ways.items())))
        if count > 10 and not ways["with half a firmware"]:
            raise Wrong("It was never cut while it writes, so this says nothing.")

    def card_later(self) -> None:
        """Cut while it writes, started without the card, and then the card comes."""
        for _ in range(10):
            with self.flipper(self.old) as flipper:
                flipper.on(asks=True)
                while flipper.journal() == 0:
                    time.sleep(0.001)
                flipper.off()
                if flipper.journal() != WRITING:
                    continue
                flipper.on("-M", "sd-card=off")
                flipper.waits()
                flipper.command("qom-set /machine sd-card on")
                self.until_home(flipper, self.new)
                self.has_pieces_of(self.new)
                return
        raise Wrong("It was never cut while it writes.")

    def no_firmware(self) -> None:
        """Nothing to start: OK installs what is on the card."""
        with self.flipper(self.old[:FIRMWARE].ljust(SIZE, b"\xff")) as flipper:
            flipper.on()
            flipper.waits()
            flipper.press_until("ok", lambda: not flipper.is_in_recovery())
            self.until_home(flipper, self.new)

    def damaged(self) -> None:
        """A package with a wrong byte: red, with what happened and what comes of it, and the older firmware again."""
        shutil.copy(self.card, self.used)
        bad = bytearray((self.bundle / "firmware.dfu").read_bytes())
        bad[len(bad) // 2] ^= 1
        (self.scratch / "bad").write_bytes(bad)
        tool("mcopy", "-o", "-i", self.used, self.scratch / "bad", "::update/new/firmware.dfu")
        with Flipper(self.scratch, self.old, self.used, self.elf) as flipper:
            flipper.on(asks=True)
            self.until_home(flipper, self.old)
            self.keep(flipper, "damaged")
            if flipper.shown[-1:] != [drawn("kept")]:
                raise Wrong("It did not say why nothing was installed.")
        if "Reason: damaged" not in self.last():
            raise Wrong(self.last())

    def no_card(self) -> None:
        """OK without a card: red, and it waits again."""
        with self.flipper(self.old[:FIRMWARE].ljust(SIZE, b"\xff"), card=False) as flipper:
            flipper.on()
            flipper.waits()
            flipper.press_until("ok", lambda: flipper.light() == RED)
            flipper.waits()

    def keys(self) -> None:
        """Left while it starts is the recovery, Left there is ST's bootloader, and Back turns it off."""
        with self.flipper(self.old) as flipper:
            flipper.on()
            self.until_home(flipper, self.old)
            flipper.check_pulls()
            flipper.hold("left", 1500)
            flipper.command("system_reset")
            flipper.waits()
            flipper.press_until("left", lambda: flipper.runs() in ST)
            flipper.check_pulls()
            # The key can still be down, and after a reset that would be the recovery again.
            flipper.off()
            flipper.on()
            self.until_home(flipper, self.old)
        with self.flipper(self.old[:FIRMWARE].ljust(SIZE, b"\xff")) as flipper:
            flipper.on()
            flipper.waits()
            flipper.command("qom-set /machine/soc/usb attached off")
            flipper.command("qom-set /machine/charger usb off")
            # An emulator that is off does not answer.
            with suppress(Failure):
                flipper.press_until("back", lambda: False)

    def never_works(self) -> None:
        """The new one starts and never says that it works. It starts three times, and then it is the recovery."""
        with self.flipper(self.old) as flipper:
            flipper.on(asks=True)
            self.until_home(flipper, self.new)
            starts = 0
            while not flipper.is_in_recovery():
                starts += 1
                if starts > 6:
                    raise Wrong("It was started seven times.")
                flipper.command("system_reset")
                time.sleep(0.5)
                flipper.until(
                    "the new firmware or the recovery",
                    lambda: self.is_home(flipper, self.new) or flipper.is_in_recovery(),
                )
            # The first start of a firmware can erase the words beside the clock, and the count with them.
            if starts < 3:
                raise Wrong(f"It was only started {starts} times.")

    def momentum(self, folder: Path) -> None:
        """To Momentum with our updater, and back with theirs. It unpacks thousands of files, which can take an hour on a
        busy computer."""
        hour = 3600
        theirs = pieces(folder)
        make_card(self.used, 200, {"new": self.bundle, "mntm": folder}, "mntm")
        with Flipper(self.scratch, self.old, self.used, self.elf) as flipper:

            def is_theirs() -> bool:
                flash = flipper.flash()
                return written(flash, theirs) == flash

            flipper.on(asks=True)
            flipper.until("all of Momentum in the flash", is_theirs, hour)
            call = [sys.executable, str(EMULATOR / "flipperemu"), "--device", flipper.name, "cli"]

            def ask(command: str) -> str:
                # The emulator has one place for whoever talks to it.
                assert flipper.monitor
                flipper.monitor.close()
                try:
                    return subprocess.run([*call, command], capture_output=True, text=True, timeout=120).stdout
                except subprocess.TimeoutExpired:
                    return ""
                finally:
                    flipper.monitor = Line(str(flipper.folder / "monitor.sock"))

            end = time.monotonic() + hour
            while "mntm-012" not in (said := ask("device_info")):
                if time.monotonic() > end:
                    raise Wrong(f"Momentum does not answer.\n{said}")
                time.sleep(5)
            if "File" not in ask("storage stat /ext/Manifest"):
                raise Wrong("Its files did not get to the card.")
            ask("update install /ext/update/new/update.fuf")
            self.until_home(flipper, self.new, hour)


@dataclass
class Report:
    """What firmware/examples/update_test.rs says about itself."""

    LAYOUT = struct.Struct("<16s16s32sIIIIIII")
    MARK = b"oxi updatetest 4"

    which: str
    screen: str
    screens: int
    """How many there were until now. One that changes counts again."""
    answer: int
    """How many milliseconds after the last key it came, by the clock of the device."""
    job: int
    arena: int
    stack_left: int
    ran: int = 0
    """How often its piece ran, which it tries after each job, and how often that was not on the card as it knows it."""
    refused: int = 0

    @staticmethod
    def read(data: bytes) -> "Report | None":
        mark, which, screen, *numbers = Report.LAYOUT.unpack(data)
        return Report(in_ascii(which), in_ascii(screen), *numbers) if mark == Report.MARK else None


def in_ascii(text: bytes) -> str:
    return text.rstrip(b"\0.").decode(errors="replace")


def place_of(name: str, elf: Path) -> int:
    """Where a static of a program is."""
    program = Elf(elf)
    _, symbols = program.section(".symtab")
    names = program.sections[symbols[6]][4]
    for at in range(symbols[4], symbols[4] + symbols[5], 16):
        text, address = struct.unpack_from("<II", program.data, at)
        if name in program.data[names + text : program.data.index(b"\0", names + text)].decode():
            return address
    raise Wrong(f"There is no {name} in {elf}.")


class Held(Flipper):
    """A device in the hands of a person, who reads the display and presses the keys."""

    def __init__(self, scratch: Path, flash: bytes, card: Path, elf: Path):
        super().__init__(scratch, flash, card, elf)
        self.report_at = place_of("REPORT", elf)

    def tell(self) -> str:
        return f"{super().tell()}\nreport:  {self.report()}\n{fe_screen.to_text(self.screen())}"

    def report(self) -> Report | None:
        """None while something else runs."""
        copy = self.folder / "report"
        self.command(f'pmemsave {self.report_at} {Report.LAYOUT.size} "{copy}"')
        report = Report.read(copy.read_bytes())
        copy.unlink()
        return report

    def on_screen(self) -> str:
        report = self.report()
        return report.screen if report else ""

    def sees(self, *screens: str, seconds: float = PATIENCE) -> str:
        """Waits for one of these, by their names."""
        self.until(f"the screen {' or '.join(screens)}", lambda: self.on_screen() in screens, seconds)
        return self.on_screen()

    def press(self, key: str, *screens: str) -> str:
        """A key that leads to one of these screens. It counts once, so it is only pressed again when nothing came of it. A
        screen that stays and only says more, such as what is new in a package, did not hear the key."""

        def count() -> int | None:
            report = self.report()
            return report and report.screens

        for _ in range(5):
            before, was_on = count(), self.on_screen()
            self.hold(key)
            start, name = time.monotonic(), was_on
            while (passed := time.monotonic() - start) < 5 or name != was_on and passed < PATIENCE:
                name = self.on_screen()
                if name in screens or not screens and count() != before:
                    return name
                time.sleep(0.02)
            if name != was_on:
                break
        raise Wrong(f"{key} did not lead to {' or '.join(screens) or 'anything'}.")

    def shows(self, picture: str, has_version: bool = False) -> None:
        """The display has this one of docs/screens. What goes round the edge while a program acts is not in it, and with
        `has_version` there can be another version than the made-up one, in one place as large as that."""
        wanted = read_screen(SCREENS / f"{picture}.landscape.en.png")[0]

        def is_there() -> bool:
            screen = self.screen()
            inner = ((x, y) for y in range(1, HEIGHT - 1) for x in range(1, WIDTH - 1))
            other = [(x, y) for x, y in inner if screen[y * WIDTH + x] != wanted[y * WIDTH + x]]
            sizes = [max(line) - min(line) for line in zip(*other, strict=True)]
            return not other or has_version and sizes[0] < VERSION_SIZE[0] and sizes[1] < VERSION_SIZE[1]

        self.until(f"the picture {picture}", is_there, 30)

    def pull(self, is_in: bool = False) -> None:
        self.command(f"qom-set /machine sd-card {'on' if is_in else 'off'}")

    def cable(self, is_in: bool) -> None:
        self.command(f"qom-set /machine/charger usb {'on' if is_in else 'off'}")

    def battery(self, percent: int) -> None:
        self.command(f"qom-set /machine/gauge soc {percent}")


class Port(Walk):
    """An update as the person has it: firmware/examples/update_test.rs has the screens, the job and the port of the
    firmware, and nothing here gets anywhere but with the keys."""

    PROGRAM = "examples/update_test"
    NAME, FOLDER = "Oxiflipper 1.3.0", "oxiflipper-1.3.0"
    """As in the pictures of docs/screens. The program itself is an older one, so this is offered as newer."""

    def __init__(self, bundle: Path, scratch: Path, pictures: Path | None):
        super().__init__(bundle, scratch, pictures)
        described(self.bundle, {"Info": f" {self.NAME}"})
        (self.bundle / "news.en.txt").write_text("It opens the garage.\n")
        self.old = self.old.replace(b"the newer one...", b"the older one...")
        if self.old.count(b"the older one...") != 1:
            raise Wrong("Nobody could tell the two firmwares apart.")
        self.most = Report("", "", 0, 0, 0, 0, 1 << 20)
        """The most that the jobs took of each, and the least that was left of the stack."""

    def copy(self, name: str, changes: dict[str, str] | None = None) -> Path:
        package = self.scratch / name
        shutil.copytree(self.bundle, package)
        described(package, changes or {})
        return package

    def held(self, flash: bytes) -> Held:
        shutil.copy(self.card, self.used)
        return Held(self.scratch, flash, self.used, self.elf)

    def start(self, flipper: Held, *settings: tuple[str, str]) -> None:
        """Turns it on, with these things around it, until the person can do something."""
        flipper.on("-S")
        for part, value in settings:
            flipper.command(f"qom-set /machine/{part} {value}")
        flipper.command("cont")
        flipper.until("a first screen", lambda: flipper.on_screen().startswith("home"))
        time.sleep(1)

    def open(self, flipper: Held, *screens: str) -> str:
        """To the first screen of the area."""
        screen = flipper.press("right", *(screens or ("update.ready", "update.none")))
        # What opens by itself hears no key at first, which can still be for what was there.
        time.sleep(1)
        return screen

    def counts(self, flipper: Held) -> None:
        if report := flipper.report():
            most = self.most
            most.job, most.arena = max(most.job, report.job), max(most.arena, report.arena)
            most.stack_left = min(most.stack_left, report.stack_left)

    def weigh(self, flipper: Held) -> str:
        """The yes to a package that is on the display, and what comes when all of it is read."""
        self.begin_to_weigh(flipper)
        flipper.until("the end of the reading", lambda: flipper.on_screen() != "update.going")
        self.counts(flipper)
        return flipper.on_screen()

    def begin_to_weigh(self, flipper: Held) -> None:
        """One of another firmware takes the place of all that is here, so that is a question first."""
        if flipper.press("ok", "update.unknown", *AFTER_YES) == "update.unknown":
            flipper.press("down")
            flipper.press("ok", *AFTER_YES)

    def is_untouched(self, flipper: Held) -> None:
        if flipper.flash()[:END] != self.old[:END] or b".fupdate" in tool("mdir", "-b", "-a", "-i", self.used, "::"):
            raise Wrong("Something was written for a package that nobody installs.")

    def picture(self, flipper: Held, name: str) -> None:
        if self.pictures:
            time.sleep(0.5)
            self.pictures.mkdir(parents=True, exist_ok=True)
            write_png(flipper.screen(), self.pictures / f"port.{name}.png")

    def refusals(self) -> None:
        """Every reason against a package is said at once and before anything is written."""
        radio, options = {"Radio": " radio.bin", "Radio version": " 01 14 00 00 00 03"}, " 01" * 128
        body, mask = b"not a radio stack", " FF" * 128
        radio["Radio CRC"] = " " + struct.pack("<I", zlib.crc32(body)).hex(" ").upper()
        # The screen of each, and the picture that it has. In the list, those that do not say their name come last.
        ways = {
            "model": (self.copy("model", {"Target": " 18"}), "update.refused", "refused-other-model"),
            "torn": (self.copy("torn"), "update.refused", "refused-damaged"),
            "without": (self.copy("without"), "update.refused", "refused-not-whole"),
            "long": (self.scratch / "long", "update.refused", "refused-damaged"),
            "options": (
                self.copy("options", {"OB reference": options, "OB mask": mask, "OB write mask": mask}),
                "update.ready",
                "",
            ),
            "radio": (self.copy("radio", radio), "update.ready", ""),
            "old": (self.copy("old", {"Version": " 1"}), "update.refused", "refused-too-old"),
            "half": (self.copy("half", {"Loader CRC": " nothing"}), "update.refused", "refused-not-whole"),
        }
        torn = ways["torn"][0] / "firmware.dfu"
        bad = bytearray(torn.read_bytes())
        bad[len(bad) // 2] ^= 1
        torn.write_bytes(bad)
        (ways["without"][0] / "firmware.dfu").unlink()
        (ways["radio"][0] / "radio.bin").write_bytes(body)
        grow(self.bundle, ways["long"][0], bytes(END + PAGE - self.end))
        make_card(self.card, FREE, {name: package for name, (package, _, _) in ways.items()}, None)
        with self.held(self.old) as flipper:
            self.start(flipper)
            self.open(flipper)
            self.more(flipper, 0, "update.versions")
            for number, (name, (_, screen, picture)) in enumerate(ways.items()):
                if number:
                    flipper.press("down")
                at = flipper.press("ok", "update.ready", "update.refused")
                # The page of a package says what stays as it is, and OK there is a yes to that too.
                if screen != "update.ready" and at == "update.ready":
                    at = self.weigh(flipper)
                self.picture(flipper, name)
                if at != screen:
                    raise Wrong(f"{name}: it is {at}, and not {screen}.")
                if picture:
                    flipper.shows(picture, has_version=True)
                if at == "update.refused":
                    flipper.press("down", "update.problem")
                    self.picture(flipper, f"{name}-problem")
                    flipper.press("back", "update.refused")
                # One whose description is good has its page before the list.
                if at != "update.refused" or flipper.press("back", "update.ready", "update.versions") == "update.ready":
                    flipper.press("back", "update.versions")
            self.is_untouched(flipper)
        for package, _, _ in ways.values():
            shutil.rmtree(package)

    def fill(self, archive: Path, files: dict[str, bytes]) -> None:
        """An archive with these files, and the list that ours have."""
        with tarfile.open(archive, "w:gz", format=tarfile.USTAR_FORMAT) as out:
            for name, data in {"Manifest": list_of(files), **files}.items():
                info = tarfile.TarInfo(name)
                info.size = len(data)
                out.addfile(info, io.BytesIO(data))

    def of_another(self, package: Path) -> None:
        """As a firmware that is not ours comes: all of the flash up to the radio stack, and an updater of its own."""
        shutil.copytree(self.bundle, package)
        image = struct.pack("<II", 0x2002_0000, START + 0x101) + random.randbytes(300 << 10)
        data = (self.bundle / "firmware.dfu").read_bytes()
        element = struct.pack("<II", START, len(image)) + image
        head = struct.pack("<5sBIB", b"DfuSe", 1, 11 + 274 + len(element), 1)
        dfu = head + data[11 : 11 + 266] + struct.pack("<II", len(element), 1) + element + data[-16:-4]
        (package / "firmware.dfu").write_bytes(dfu + struct.pack("<I", zlib.crc32(dfu) ^ 0xFFFF_FFFF))
        updater = random.randbytes(2000)
        (package / "updater.bin").write_bytes(updater)
        loader = " " + struct.pack("<I", zlib.crc32(updater)).hex(" ").upper()
        described(package, {"Info": " mntm-012", "Loader CRC": loader})

    def refusals_of_the_device(self) -> None:
        """What speaks against a good package: no room, no updater of ours, and a battery that is almost empty."""
        full, another = self.copy("full", {"Resources": " resources.tar.gz"}), self.scratch / "another"
        self.fill(full / "resources.tar.gz", {f"filler/{number}": b"a" for number in range(300)})
        make_card(self.card, FREE, {"full": full}, None)
        # The files need 9 MB as we count.
        rest = self.scratch / "rest"
        tool("truncate", "-s", free_on(self.card) - (7 << 20), rest)
        tool("mcopy", "-i", self.card, rest, "::rest")
        rest.unlink()
        with self.held(self.old) as flipper:
            self.start(flipper, ("charger usb", "off"), ("gauge soc", "9"))
            self.open(flipper)
            at = self.weigh(flipper)
            self.picture(flipper, "full-battery")
            if at != "update.refused":
                raise Wrong(f"The card is full, and it is {at}.")
            flipper.press("down", "update.problem")
            self.picture(flipper, "full-battery-problem")
            self.is_untouched(flipper)

        # The updater of another firmware is never started, so its package needs one of ours on the card.
        self.of_another(another)
        make_card(self.card, FREE, {"mntm-012": another}, None)
        for battery, picture in ((80, "no-updater"), (9, "no-updater-battery")):
            with self.held(self.old) as flipper:
                self.start(flipper, ("charger usb", "off"), ("gauge soc", str(battery)))
                self.open(flipper, "update.none")
                self.more(flipper, 0, "update.versions")
                flipper.press("ok", "update.ready")
                at = self.weigh(flipper)
                self.picture(flipper, picture)
                if at != "update.no-updater":
                    raise Wrong(f"It has nothing to install it with, and it is {at}.")
                self.is_untouched(flipper)
        for package in (full, another):
            shutil.rmtree(package)

    def battery_low(self) -> None:
        """A good package waits for the cable, and goes on by itself to where it was. Without the cable it is refused again."""
        self.only_new()
        with self.held(self.old) as flipper:
            self.start(flipper, ("charger usb", "off"), ("gauge soc", "9"))
            self.open(flipper)
            if (at := self.weigh(flipper)) != "update.battery":
                raise Wrong(f"The battery is almost empty, and it is {at}.")
            flipper.shows("battery")
            flipper.cable(True)
            flipper.sees("update.ready")
            flipper.cable(False)
            time.sleep(3)
            if (at := self.weigh(flipper)) != "update.battery":
                raise Wrong(f"The cable is out again, and it is {at}.")
            self.is_untouched(flipper)

    def only_new(self) -> None:
        make_card(self.card, FREE, {self.FOLDER: self.bundle}, None)

    def back(self) -> None:
        """Back while all of it is read ends that at once, and the same can be asked again."""
        self.only_new()
        with self.held(self.old) as flipper:
            # An empty battery ends the reading before anything is installed, and tells how long it takes.
            self.start(flipper, ("charger usb", "off"), ("gauge soc", "9"))
            self.open(flipper)
            begins = time.monotonic()
            self.weigh(flipper)
            takes = time.monotonic() - begins
            flipper.cable(True)
            flipper.sees("update.ready")
            for part in range(3):
                self.begin_to_weigh(flipper)
                time.sleep(part * takes / 5)
                flipper.press("back", "update.stopped")
                report = flipper.report()
                flipper.shows("stopped", has_version=True)
                if report is None or report.answer > 500:
                    raise Wrong(f"Back was not answered at once: {report}")
                flipper.press("back", "update.ready")
            self.is_untouched(flipper)

    def card_out(self) -> None:
        """The card is pulled out on each screen on the way to the updater. The next thing that needs it says so, and it can
        be asked again when it is back."""
        self.only_new()
        for step in ("ready", "going"):
            with self.held(self.old) as flipper:
                self.start(flipper)
                self.open(flipper)
                if step == "going":
                    self.begin_to_weigh(flipper)
                    time.sleep(0.5)
                flipper.pull()
                if step == "going":
                    flipper.sees("update.stopped", seconds=20)
                else:
                    time.sleep(2)
                    flipper.press("ok", "update.stopped")
                self.picture(flipper, f"no-card-{step}")
                flipper.pull(is_in=True)
                time.sleep(3)
                flipper.press("back", "update.ready")
                if (at := self.weigh(flipper)) != "update.install":
                    raise Wrong(f"The card is back, and it is {at}.")

    def asks(self, flipper: Held) -> None:
        """All the way to the updater."""
        self.open(flipper)
        if (at := self.weigh(flipper)) != "update.install":
            raise Wrong(f"Nothing speaks against it, and it is {at}.")

    def install(self) -> None:
        """OK on the device, the restart, the updater, the new firmware on trial, and the person is told of it once."""
        self.only_new()
        with self.held(self.old) as flipper:
            self.start(flipper)
            self.asks(flipper)
            self.picture(flipper, "install")
            flipper.until("the word of the newer one", lambda: (report := flipper.report()) and report.which == "the newer one")
            self.keep(flipper, "port.updater")
            flipper.sees("mine.news")
            self.picture(flipper, "news")
            if not self.has(flipper, self.new) or flipper.journal() != TRYING:
                raise Wrong("Not all of the new firmware is there.")
            flipper.until("the word that it works", flipper.says_that_it_works)
            flipper.press("ok")
            if not self.is_first(flipper.on_screen()):
                raise Wrong(f"OK leads to {flipper.on_screen()}.")
            self.counts(flipper)
            self.again(flipper)
            # It says that it works, and the next start writes that down.
            flipper.until("the word that it works", flipper.says_that_it_works)
            flipper.command("system_reset")
            flipper.until("a journal with nothing to go on with", lambda: flipper.journal() == 0)

    def again(self, flipper: Held) -> None:
        """The next start tells nothing of the last update any more."""
        # The word for it is taken away after the screen went.
        time.sleep(1)
        flipper.off()
        if not self.was_told():
            raise Wrong("It is still to be told.")
        flipper.on()
        flipper.until("a first screen", lambda: flipper.on_screen().startswith("home"))
        end = time.monotonic() + 5
        while time.monotonic() < end:
            if not self.is_first(flipper.on_screen()):
                raise Wrong(f"It was told already, and there is {flipper.on_screen()}.")
            time.sleep(0.1)

    @staticmethod
    def is_first(screen: str) -> bool:
        """The first screen with nothing to tell, whatever tab is on."""
        return screen.startswith("home")

    def was_told(self) -> bool:
        """There is a word of the last update, and nobody still has to hear of it."""
        there = tool("mdir", "-b", "-a", "-i", self.used, "::update")
        return b"/.last" in there and b"/.untold" not in there

    def leave_word(self, result: str) -> None:
        """What an updater left, on the card for the next start."""
        for name, text in {
            ".last": f"Filetype: Oxiflipper last update\nVersion: 1\nPackage: {self.NAME}\nFolder: update/{self.FOLDER}\n{result}",
            ".asked": f"Filetype: Oxiflipper asked for an update\nVersion: 1\nFolder: update/{self.FOLDER}\nFrom: 1.2.0\n"
            "Date: 2026-12-25 14:30\nBy: person\n",
            ".untold": "",
        }.items():
            path = self.scratch / name
            path.write_text(text)
            tool("mcopy", "-o", "-i", self.card, path, f"::update/{name}")

    def locked(self) -> None:
        """On a device that starts locked, nothing is told before the person opened it."""
        self.only_new()
        self.leave_word("Result: done\n")
        with self.held(self.old) as flipper:
            flipper.on()
            flipper.hold("down", 4000)
            flipper.command("system_reset")
            flipper.until("a first screen", lambda: flipper.on_screen() != "")
            print(f"    It starts with {flipper.on_screen()}")
            time.sleep(6)
            self.picture(flipper, "locked")
            if flipper.on_screen().startswith("mine.news") or self.was_told():
                raise Wrong("It was told to nobody.")
            # Once, however long the emulator still has Down down: held again, it opens the quick panel.
            flipper.hold("back", 1000)
            flipper.sees("mine.news")
            time.sleep(3)
            flipper.press("back")
            if not self.is_first(flipper.on_screen()):
                raise Wrong(f"Back leads to {flipper.on_screen()}.")
            self.again(flipper)

    def fails(self) -> None:
        """The card gets damaged after it was read. The updater finds that, and the older firmware tells it."""
        self.only_new()
        with self.held(self.old) as flipper:
            self.start(flipper)
            piece = pieces(self.bundle)[0][1][-TAIL:][:64]
            self.asks(flipper)
            with self.used.open("r+b") as card:
                at = card.read().find(piece)
                card.seek(at)
                card.write(bytes([piece[0] ^ 1]))
            if at < 0:
                raise Wrong("The package is not on the card in one piece.")
            flipper.until("the updater", lambda: flipper.light() == PURPLE)
            flipper.sees("mine.news.failed")
            if (report := flipper.report()) is None or report.which != "the older one" or not self.has(flipper, self.old):
                raise Wrong("It is not the older one that says it.")
            self.picture(flipper, "news-failed")
            flipper.press("ok", "update.failed")
            self.picture(flipper, "failed")
            flipper.press("down", "update.problem")
            self.picture(flipper, "failed-problem")
            flipper.press("back", "update.failed")
            flipper.press("back")
            # The news are under it, and go by themselves once there are no pictures either.
            flipper.until("the first screen", lambda: self.is_first(flipper.on_screen()))
            self.again(flipper)

    def cut_as_it_begins(self) -> None:
        """The battery comes out between OK and the updater. Whatever starts then says once what became of it."""
        self.only_new()
        ways = Counter[str]()
        for part in range(8):
            with self.held(self.old) as flipper:
                self.start(flipper)
                self.asks(flipper)
                time.sleep(part * 0.5)
                flipper.off()
                flipper.on()
                flipper.until("a first screen", lambda: flipper.on_screen().startswith("home"))
                with suppress(Wrong):
                    flipper.sees("mine.news", "mine.news.failed", seconds=8)
                screen, is_new = flipper.on_screen(), self.has(flipper, self.new)
                if not is_new and not self.has(flipper, self.old):
                    raise Wrong("Something started with half a firmware.")
                # The older one has nothing to tell when the person's yes never got to the card.
                if screen != "mine.news" and (is_new or screen != "mine.news.failed" and not self.is_first(screen)):
                    raise Wrong(f"The {'newer' if is_new else 'older'} one is there, and says {screen}.")
                if screen == "mine.news" and not is_new:
                    raise Wrong("The older one is there, and says that it is the newer one.")
                ways[screen] += 1
                flipper.off()
                if b".fupdate" in tool("mdir", "-b", "-a", "-i", self.used, "::"):
                    raise Wrong("An update still waits.")
        print("   ", ", ".join(f"{what}: {times}" for what, times in sorted(ways.items())))

    def settings_lost(self) -> None:
        """The new firmware finds settings in the flash that it cannot read, and says so with the update."""
        self.only_new()
        self.leave_word("Result: done\n")
        number = struct.pack("<I", 1)
        head = number + struct.pack("<I", zlib.crc32(b"OXK1" + number))
        # The length, the version and the length of the name.
        body = struct.pack("<HBB", 4, 200, 8) + b"settings" + b"what".ljust(8, b"\0")
        store = head * 2 + struct.pack("<I", zlib.crc32(body)) + body
        flash = self.new[:STORE] + store + self.new[STORE + len(store) :]
        with self.held(flash) as flipper:
            flipper.on()
            flipper.sees("mine.news.settings")
            self.picture(flipper, "news-no-settings")
            flipper.press("ok", "update.done")
            flipper.shows("done-no-settings")
            if "Step: restore" not in self.last():
                raise Wrong(self.last())
            flipper.press("down", "update.problem")
            self.picture(flipper, "no-settings-problem")

    def backups(self) -> None:
        """A copy of the settings is whole before one of before takes their place, and a damaged one changes nothing."""
        self.only_new()
        # One of Momentum's, because the device writes the file of ours anew. It is longer than a block.
        settings_of = "::.int/.power.settings"
        first, later = b"how it was\n" * 100, b"how it is\n" * 100
        settings, card = self.scratch / "settings", self.used

        def put(data: bytes) -> None:
            settings.write_bytes(data)
            tool("mcopy", "-o", "-i", card, settings, settings_of)

        def there() -> bytes:
            return tool("mtype", "-i", card, settings_of)

        tool("mmd", "-i", self.card, "::.int")
        with self.held(self.old) as flipper:
            put(first)
            self.start(flipper)
            self.open(flipper)
            self.more(flipper, 1, "update.backup")
            flipper.press("ok", "update.backup.saved")
            self.picture(flipper, "saved")
            flipper.off()
            put(later)
            self.start(flipper)
            self.open(flipper)
            self.more(flipper, 1, "update.backup")
            # Until the copies are read, there is one row.
            time.sleep(1)
            flipper.press("down")
            flipper.press("ok", "update.backup.restore")
            flipper.press("down")
            flipper.press("ok", "update.backup.restored")
            self.picture(flipper, "restored")
            self.counts(flipper)
            flipper.off()
            if there() != first:
                raise Wrong(f"The settings are not those of the copy: {there()[:40]}")
            copies = [line for line in tool("mdir", "-b", "-i", card, "::backup").decode().split("\n") if ".tar" in line]
            # The one that was asked for, and one of what was there before it.
            if len(copies) != 2:
                raise Wrong(f"These are the copies: {copies}")
            put(later)
            bad = bytearray(tool("mtype", "-i", card, copies[0].strip()))
            bad[600] ^= 1
            bad[148] ^= 1
            (self.scratch / "bad.tar").write_bytes(bad)
            for copy in copies:
                tool("mcopy", "-o", "-i", card, self.scratch / "bad.tar", copy.strip())
            self.start(flipper)
            self.open(flipper)
            self.more(flipper, 1, "update.backup")
            # Until the copies are read, there is one row.
            time.sleep(1)
            flipper.press("down")
            flipper.press("ok", "update.backup.restore")
            flipper.press("down")
            flipper.press("ok", "update.backup.not-restored")
            flipper.shows("backup.not-restored-damaged")
            flipper.off()
            if there() != later:
                raise Wrong("A damaged copy changed the settings.")

    def more(self, flipper: Held, row: int, *screens: str) -> str:
        """A row of what is under the first screen: the versions, the copies, the repair. Before them comes what is new,
        when the package of this version is on the card and says it."""
        flipper.press("right", "update.more")
        for _ in range(row):
            flipper.press("down")
        return flipper.press("ok", *screens)

    def repairs(self) -> None:
        """What is missing or changed on the card comes back from the package of this version, and Back ends it."""
        package = self.copy("package-here", {"Info": " Oxiflipper 0.1.0", "Resources": " resources.tar.gz"})
        files = {f"filler/{number}": f"it is {number}\n".encode() for number in range(40)} | self.pieces
        ((name, piece),) = self.pieces.items()
        self.fill(package / "resources.tar.gz", files)
        make_card(self.card, FREE, {"here": package}, None)

        def there(name: str) -> bytes:
            return tool("mtype", "-i", self.used, f"::{name}")

        with self.held(self.old) as flipper:

            def repair(*screens: str) -> None:
                self.start(flipper)
                self.open(flipper, "update.none")
                self.more(flipper, 3, *screens)
                self.counts(flipper)

            repair("update.repair.done")
            self.picture(flipper, "repaired")
            flipper.until("the piece that is back to run", lambda: (report := flipper.report()) and report.ran == 1)
            if not (report := flipper.report()) or not report.refused:
                raise Wrong("It did not say that its piece was missing.")
            flipper.off()
            if any(there(name) != data for name, data in files.items()):
                raise Wrong("Not all of the files are there.")

            (self.scratch / "mine").write_text("it is mine\n")
            tool("mcopy", "-o", "-i", self.used, self.scratch / "mine", "::filler/7")
            tool("mdel", "-i", self.used, "::filler/9")
            put(self.used, {name: BEFORE[f"{LOADED}/gone.piece"]})
            repair("update.repair.changed")
            self.picture(flipper, "changed")
            if there(name) != piece:
                raise Wrong("A piece of another firmware is still there.")
            if there("filler/7") != b"it is mine\n" or there("filler/9") != files["filler/9"]:
                raise Wrong("What the person changed is not theirs any more, or what was missing is not there.")
            flipper.press("down")
            flipper.press("down")
            flipper.press("ok", "update.repair.done")
            flipper.off()
            if there("filler/7") != files["filler/7"] or there(".trash/1/7") != b"it is mine\n":
                raise Wrong("Ours did not take the place of the other one, or that is not in the trash.")

            repair("update.repair.going")
            flipper.press("back", "update.repair.stopped")
            flipper.shows("repair.stopped")
            flipper.off()

            repair("update.repair.going")
            flipper.pull()
            flipper.until("another picture", lambda: flipper.on_screen() != "update.repair.going", 20)
            self.picture(flipper, "no-card-repair")
            print(f"    Without a card it is {flipper.on_screen()}")
        self.only_new()
        with self.held(self.old) as flipper:
            self.start(flipper)
            self.open(flipper)
            self.more(flipper, 2, "update.repair.failed")
            self.picture(flipper, "repair-no-package")
        shutil.rmtree(package)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("bundle", type=Path, metavar="FOLDER")
    parser.add_argument("--cuts", type=int, default=20, metavar="N")
    parser.add_argument("--seed", type=int, default=1, metavar="N")
    parser.add_argument("--pictures", type=Path, metavar="FOLDER")
    parser.add_argument("--momentum", type=Path, metavar="FOLDER")
    parser.add_argument("--port", type=Path, metavar="FOLDER")
    parser.add_argument(
        "--only",
        action="append",
        metavar="STEP",
        help="run this step, by its name, and others given so. The cuts need to know how long an update takes",
    )
    given = parser.parse_args()
    random.seed(given.seed)

    def stop(number: int, _: object) -> NoReturn:
        signal.signal(number, signal.SIG_IGN)  # `timeout` sends it twice, and the second would leave an emulator behind.
        sys.exit(128 + number)

    for number in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(number, stop)
    with tempfile.TemporaryDirectory(prefix="update-test-") as scratch:
        walk = Walk(given.bundle, Path(scratch), given.pictures)
        steps = {
            "radios": walk.radios,
            "update": walk.update,
            "card later": walk.card_later,
            "no firmware": walk.no_firmware,
            "damaged": walk.damaged,
            "no card": walk.no_card,
            "keys": walk.keys,
            "never works": walk.never_works,
            "cuts": lambda: walk.cuts(given.cuts),
        }
        if given.momentum:
            steps["momentum"] = lambda: walk.momentum(given.momentum)
        if given.port:
            (Path(scratch) / "port").mkdir()
            port = Port(given.port, Path(scratch) / "port", given.pictures)
            steps |= {
                "refusals": port.refusals,
                "refusals of the device": port.refusals_of_the_device,
                "battery": port.battery_low,
                "back": port.back,
                "card out": port.card_out,
                "install": port.install,
                "locked": port.locked,
                "fails": port.fails,
                "cut as it begins": port.cut_as_it_begins,
                "settings lost": port.settings_lost,
                "backups": port.backups,
                "repairs": port.repairs,
            }
        if given.only:
            steps = {name: steps[name] for name in given.only}
        failed = 0
        for name, step in steps.items():
            print(f"{name}...", flush=True)
            start = time.monotonic()
            try:
                step()
                print(f"    {time.monotonic() - start:.0f} s", flush=True)
            except (Wrong, Failure) as why:
                failed += 1
                told = "\n".join([f"FAILED: {why}", *getattr(why, "__notes__", [])])
                print(textwrap.indent(told, "    "), flush=True)
    print("It went wrong." if failed else "All of it went well.")
    return min(failed, 1)


if __name__ == "__main__":
    sys.exit(main())
