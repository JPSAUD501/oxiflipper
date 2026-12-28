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
SHORTEST = 100
"""In ns. Neither data sheet asks for more between two edges, or between two times that a chip is selected."""

SAYS, SAYS_MOST = b"oxi updatetest 1", 4096
"""Before what firmware/examples/update_test.rs has to say, in the memory, and how much that can be."""

TAIL = 200 << 10
"""How much each firmware has at most that the other one has not."""
END = 816 << 10
"""Where the pages of a firmware end. What comes after them is kept, and no update of ours may write it."""
LINES = 12
"""How many of the log to show."""
PATIENCE = 300
"""How many seconds to wait for what the device does by itself. A busy computer needs that many."""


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


def make_card(path: Path, megabytes: int, packages: dict[str, Path], asks_for: str | None) -> None:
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
        make_card(self.card, 256, {"new": self.bundle}, "new")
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
                )
                ways["the older one started" if self.has(flipper, self.old) else "the new one started"] += 1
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
        make_card(self.used, 256, {"new": self.bundle, "mntm": folder}, "mntm")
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


class Port(Walk):
    """An update as the person has it, from firmware/examples/update_test.rs to the updater and back."""

    PROGRAM = "examples/update_test"
    WORDS = (b"the newer one", b"the older one")

    def copy(self, name: str, changes: dict[str, str] | None = None) -> Path:
        package = self.scratch / name
        shutil.copytree(self.bundle, package)
        described(package, changes or {})
        return package

    def refusals(self) -> None:
        """Every reason against a package is said before anything is written, and only what nothing speaks against is
        installed."""
        radio, options = {"Radio": " radio.bin", "Radio version": " 01 0D 03 00 00 03"}, " 01" * 128
        body = b"not a radio stack"
        radio["Radio CRC"] = " " + struct.pack("<I", zlib.crc32(body)).hex(" ").upper()
        mask = " FF" * 128
        ways = {
            "new": (self.copy("new"), ""),
            "model": (self.copy("model", {"Target": " 18"}), "other-model update.fuf"),
            "old": (self.copy("old", {"Version": " 1"}), "too-old update.fuf"),
            "half": (self.copy("half", {"Loader CRC": " nothing"}), "not-whole update.fuf"),
            "torn": (self.copy("torn"), "damaged firmware.dfu"),
            "without": (self.copy("without"), "not-whole firmware.dfu"),
            "long": (self.scratch / "long", "outside firmware.dfu"),
            "options": (
                self.copy("options", {"OB reference": options, "OB mask": mask, "OB write mask": mask}),
                "options",
            ),
            "radio": (self.copy("radio", radio), "radio-stays"),
            "only": (self.copy("only", radio | {"Firmware": " "}), "outside radio.bin radio-stays"),
            "full": (self.copy("full", {"Resources": " resources.tar.gz"}), "no-room resources.tar.gz"),
            "another": (self.scratch / "another", ""),
        }
        torn = ways["torn"][0] / "firmware.dfu"
        bad = bytearray(torn.read_bytes())
        bad[len(bad) // 2] ^= 1
        torn.write_bytes(bad)
        (ways["without"][0] / "firmware.dfu").unlink()
        for name in ("radio", "only"):
            (ways[name][0] / "radio.bin").write_bytes(body)
        grow(self.bundle, ways["long"][0], bytes(END + PAGE - self.end))
        self.fill(ways["full"][0] / "resources.tar.gz", 300)
        self.of_another(ways["another"][0])

        packages = {name: package for name, (package, _) in ways.items()}
        make_card(self.card, 64, packages, None)
        # The files of `full` need 9 MB as we count, and a cluster of this card is a block.
        used = sum(file.stat().st_size + 1024 for package in packages.values() for file in package.iterdir())
        rest = self.scratch / "rest"
        tool("truncate", "-s", (56 << 20) - used, rest)
        tool("mcopy", "-i", self.card, rest, "::rest")
        rest.unlink()

        with self.flipper(self.old) as flipper:
            flipper.on("-S")
            flipper.command("qom-set /machine/charger usb off")
            flipper.command("qom-set /machine/gauge soc 9")
            flipper.command("cont")
            said = flipper.until_it_says("ready")
            for name, (_, expected) in ways.items():
                words = next((line.split()[1:] for line in said if line.startswith(f"update/{name}:")), None)
                if words is None or sorted(words) != sorted([*expected.split(), "battery"]):
                    raise Wrong(f"{name}: {expected!r} and the battery speak against it, and it said {words}\n{said}")
            flipper.press_until("ok", lambda: any("stayed, Against" in line for line in flipper.says()))
            if "battery: Some(9)" not in flipper.says()[-1]:
                raise Wrong(flipper.says()[-1])
            flipper.command("qom-set /machine/gauge soc 80")
            # It also asks the gauge only now and then.
            stays = "battery: None, problem: None, has_other_options: true"
            flipper.press_until("right", lambda: any(stays in line for line in flipper.says()))
            if flipper.flash() != self.old or tool("mdir", "-b", "-i", self.used, "::").find(b".fupdate") >= 0:
                raise Wrong("It wrote something for a package that it refused.")

        # The updater of another firmware is never started, so its package needs one of ours on the card.
        make_card(self.card, 64, {"another": ways["another"][0]}, None)
        with self.flipper(self.old) as flipper:
            flipper.on()
            said = flipper.until_it_says("ready")
            if "update/another: no-updater" not in " ".join(" ".join(said).split()):
                raise Wrong(f"{said}")
        for package in packages.values():
            shutil.rmtree(package)

    def fill(self, archive: Path, count: int) -> None:
        """An archive with so many small files, and the list that ours have."""
        names = [f"filler/{number}" for number in range(count)]
        sum_of_one = hashlib.md5(b"a").hexdigest()
        text = "V:0\nT:0\nD:filler\n" + "".join(f"F:{sum_of_one}:1:{name}\n" for name in names)
        with tarfile.open(archive, "w:gz", format=tarfile.USTAR_FORMAT) as out:
            folder = tarfile.TarInfo("filler")
            folder.type = tarfile.DIRTYPE
            out.addfile(folder)
            for name, data in [("Manifest", text.encode()), *((name, b"a") for name in names)]:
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
        described(package, {"Info": " another", "Loader CRC": " " + struct.pack("<I", zlib.crc32(updater)).hex(" ").upper()})

    def install(self) -> None:
        """OK on the device, an update, and the person is told of it once."""
        make_card(self.card, 64, {"new": self.bundle}, None)
        with self.flipper(self.old) as flipper:
            flipper.on()
            if "nothing to tell" not in flipper.until_it_says("ready"):
                raise Wrong(f"{flipper.says()}")
            flipper.press_until("ok", lambda: flipper.journal() == WRITING)
            told = flipper.until_it_says("ready")
            if told[:2] != ["this is the newer one", "told done of update/new, nothing was wrong, asked from 0.1.0"]:
                raise Wrong(f"{told}")
            if not self.has(flipper, self.new) or flipper.journal() != TRYING:
                raise Wrong("Not all of the new firmware is there.")
            flipper.until("the word that it works", flipper.says_that_it_works)
            flipper.command("system_reset")
            flipper.until_it_says("nothing to tell")
            flipper.until("a journal with nothing to go on with", lambda: flipper.journal() == 0)

    def fails(self) -> None:
        """The card gets damaged after it was read. The updater finds that, and the older firmware tells it."""
        make_card(self.card, 64, {"new": self.bundle}, None)
        with self.flipper(self.old) as flipper:
            flipper.on()
            flipper.until_it_says("ready")
            piece = pieces(self.bundle)[0][1][-self.tail:][:64]
            with self.used.open("r+b") as card:
                at = card.read().find(piece)
                card.seek(at)
                card.write(bytes([piece[0] ^ 1]))
            if at < 0:
                raise Wrong("The package is not on the card in one piece.")
            flipper.press_until("ok", lambda: flipper.light() == PURPLE)
            told = flipper.until_it_says("ready")
            if told[:2] != ["this is the older one", "told failed of update/new, damaged was wrong, asked from 0.1.0"]:
                raise Wrong(f"{told}")

    def cut_as_it_begins(self) -> None:
        """The battery comes out between OK and the updater. Whatever starts then says once what became of it."""
        make_card(self.card, 64, {"new": self.bundle}, None)
        ways = Counter[str]()
        for part in range(8):
            with self.flipper(self.old) as flipper:
                flipper.on()
                flipper.until_it_says("ready")
                flipper.press_until("ok", lambda: any(line.startswith("asks") for line in flipper.says()))
                time.sleep(part * 0.6)
                flipper.off()
                # A firmware can already have started and told it before the battery was out.
                there = tool("mdir", "-b", "-a", "-i", self.used, "::update")
                was_told = b"/.last" in there and b"/.untold" not in there
                flipper.on()
                line = flipper.until_it_says("ready")[1]
                is_new = self.has(flipper, self.new)
                if not is_new and not self.has(flipper, self.old):
                    raise Wrong("Something started with half a firmware.")
                good = "done of update/new, nothing" if is_new else "failed of update/new, unknown"
                if line not in ("nothing to tell", f"told {good} was wrong, asked from 0.1.0"):
                    raise Wrong(line)
                if is_new and was_told != (line == "nothing to tell"):
                    raise Wrong(f"It was {'' if was_told else 'not '}told before, and now it says: {line}")
                ways[" ".join(line.split()[:2])] += 1
                flipper.off()
                if b".fupdate" in tool("mdir", "-b", "-i", self.used, "::"):
                    raise Wrong("An update still waits.")
        print("   ", ", ".join(f"{what}: {times}" for what, times in sorted(ways.items())))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("bundle", type=Path, metavar="FOLDER")
    parser.add_argument("--cuts", type=int, default=20, metavar="N")
    parser.add_argument("--seed", type=int, default=1, metavar="N")
    parser.add_argument("--pictures", type=Path, metavar="FOLDER")
    parser.add_argument("--momentum", type=Path, metavar="FOLDER")
    parser.add_argument("--port", type=Path, metavar="FOLDER")
    parser.add_argument("--only", metavar="STEP", help="run one step, by its name")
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
            port = Port(given.port, Path(scratch) / "port")
            steps |= {
                "refusals": port.refusals,
                "install": port.install,
                "fails": port.fails,
                "cut as it begins": port.cut_as_it_begins,
            }
        if given.only:
            steps = {given.only: steps[given.only]}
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
