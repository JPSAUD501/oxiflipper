#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Walks through updates in the emulator, with the battery taken out on the way, and says whether the device came back.

    cargo bundle
    run.py [--cuts N] [--seed N] [--pictures FOLDER] [--momentum FOLDER] target/bundle/oxiflipper-0.1.0

What it looks at is the flash, the light, the display and the program that runs. The device has the older of two firmwares,
and a card with a package of the new one. Both are the one of the bundle: the older one has another word on its home, and
each has 200 KB of its own behind it, so that most pages have to be written.

--cuts N takes the battery out up to three times in each of N updates, at any moment (20). The seed chooses the moments.
--pictures FOLDER gets each picture that the updater shows in the first step and with a package that is damaged. The
words of both have to be those of docs/screens, for somebody who reads Portuguese and holds the device upright.
--momentum FOLDER is the folder of a release of Momentum, unpacked: `f7-update-mntm-012` of its .tgz. Then a device also
goes there with our updater, and comes back with theirs. That takes some minutes.

It needs mtools, dosfstools and the emulator of scripts/emulator/setup.sh. It ends with 0 when all of it went well.
"""

import argparse
import os
import random
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from collections import Counter
from collections.abc import Callable
from contextlib import suppress
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from boot import EMULATOR, HEIGHT, RAM, RAM_SIZE, WIDTH, Failure, Line, fe_screen, read_screen, write_png

START, PAGE, SIZE = 0x0800_0000, 4096, 1 << 20
RESIDENT, FIRMWARE = 6 * PAGE, 8 * PAGE
"""Where the part that always stays ends, and where the firmware starts. The journal is between them."""
WRITING, TRYING = 1, 3
"""What the journal says while the firmware is not whole, and until it said that it works."""
ST = range(0x1FFF_0000, 0x1FFF_7000)
OFF, BLUE, PURPLE, WHITE, RED = "000000", "0000ff", "ff00ff", "ffffff", "ff0000"

MODE, UPDATE = 0x10F1, 3 << 16
"""The two words beside the clock with which a firmware asks for an update."""
NOTES, IT_WORKS = 0x4000_2890, 0x0F11_0100
"""The word beside the clock where a firmware on trial says that it works."""
SAVED, SAVED_WORDS = 4240, 4160
"""The size of what the emulator keeps while it is off, and where the words beside the clock are in it."""

READER = "Language: pt-BR\nHeld: upright\n"
"""What a firmware leaves for the updater, about whoever asked for the update."""
SCREENS = Path(__file__).resolve().parents[2] / "docs/screens/update"

TAIL = 200 << 10
"""How much each firmware has that the other one has not."""
PATIENCE = 300
"""How many seconds to wait for what the device does by itself. A busy computer needs that many."""


class Wrong(Exception):
    pass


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


def make_card(path: Path, megabytes: int, packages: dict[str, Path], asks_for: str) -> None:
    path.unlink(missing_ok=True)
    tool("truncate", "-s", f"{megabytes}M", path)
    tool("mkfs.vfat", "-F", "32", "-s", "1", path)
    tool("mmd", "-i", path, "::update")
    for name, package in packages.items():
        tool("mcopy", "-s", "-i", path, package, f"::update/{name}")
    pointer = path.with_suffix(".fupdate")
    pointer.write_text(f"/ext/update/{asks_for}/update.fuf")
    tool("mcopy", "-i", path, pointer, "::.fupdate")
    asked = path.with_suffix(".asked")
    asked.write_text(READER)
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

    def __init__(self, scratch: Path, flash: bytes, card: Path | None):
        self.name = f"update-{os.getpid()}"
        self.folder = EMULATOR / "devices" / self.name
        shutil.rmtree(self.folder, ignore_errors=True)
        self.folder.mkdir(parents=True)
        self.image = self.folder / "flash.img"
        self.image.write_bytes(flash)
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

    def __exit__(self, *_: object) -> None:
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
        raise Wrong(f"It does not hear {key}, with the light at {self.light()}.")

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

    def says_that_it_works(self) -> bool:
        said = self.command(f"xp /1wx {NOTES:#x}").split(":")[1]
        return int(said.split()[0], 16) == IT_WORKS

    def flash(self) -> bytes:
        return self.image.read_bytes()

    def journal(self) -> int:
        """The kind of its newest line, and 0 for none."""
        pages, newest = self.flash()[RESIDENT:FIRMWARE], (0, 0)
        for at in range(0, len(pages), 512):
            slot = pages[at : at + 512]
            if slot[:4] == b"OXI1" and slot[-16:] != b"\xff" * 16:
                newest = max(newest, (struct.unpack_from("<I", slot, 504)[0], slot[4]))
        return newest[1]

    def until(self, what: Callable[[], bool], seconds: float) -> list[str]:
        """The colors of its light until then, in their order."""
        colors, end = list[str](), time.monotonic() + seconds
        while not what():
            if time.monotonic() > end:
                raise Wrong(f"It waits for something that does not come, with the light at {colors}.")
            color = self.light()
            if colors[-1:] != [color]:
                colors.append(color)
            self.look()
            time.sleep(0.02)
        return colors

    def waits(self) -> None:
        self.until(lambda: self.light() == BLUE, PATIENCE)


class Walk:
    def __init__(self, bundle: Path, scratch: Path, pictures: Path | None):
        self.bundle, self.scratch, self.pictures = scratch / "package", scratch, pictures
        grow(bundle, self.bundle, random.randbytes(TAIL))
        package = pieces(self.bundle)
        ((at, image),) = package
        firmware = image[:-TAIL].replace(b"Let us read your first card", b"Let us read your older card")
        if firmware == image[:-TAIL]:
            raise Wrong("The home has other words now, so the older firmware is not another one.")
        older = [(at, firmware + random.randbytes(TAIL))]
        blank = b"\xff" * SIZE
        self.new, self.old = written(blank, package), written(blank, older)
        self.end = max(at + len(piece) for at, piece in package)
        self.card, self.used = scratch / "card", scratch / "used"
        make_card(self.card, 64, {"new": self.bundle}, "new")
        self.takes = 1.0
        """How long an update takes here, in seconds. A busy computer needs longer."""

    def flipper(self, flash: bytes, card: bool = True) -> Flipper:
        shutil.copy(self.card, self.used)
        return Flipper(self.scratch, flash, self.used if card else None)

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

    def last(self) -> str:
        return tool("mtype", "-i", self.used, "::update/.last").decode()

    def update(self) -> None:
        """A firmware asks for it, and it is done."""
        with self.flipper(self.old) as flipper:
            flipper.on(asks=True)
            start = time.monotonic()
            colors = flipper.until(lambda: self.is_home(flipper, self.new), PATIENCE)
            self.takes = time.monotonic() - start
            if PURPLE not in colors or flipper.journal() != TRYING or "Result: done" not in self.last():
                raise Wrong(f"{colors}, {flipper.journal()}\n{self.last()}")
            self.keep(flipper, "update")
            seen = {words(screen) for screen in flipper.shown}
            if missing := [step for step in ("check", "write", "compare") if words(drawn(step)) not in seen]:
                raise Wrong(f"It did not say that it does these: {missing}")
            rest = -(-self.end // PAGE) * PAGE
            if flipper.flash()[rest:] != self.old[rest:]:
                raise Wrong("Something after the firmware was written.")
            # It says that it works, and the next start writes that down.
            flipper.until(flipper.says_that_it_works, PATIENCE)
            flipper.command("system_reset")
            flipper.until(lambda: flipper.journal() == 0, PATIENCE)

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
                flipper.until(lambda: self.is_home(flipper, self.old) or self.is_home(flipper, self.new), PATIENCE)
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
                flipper.until(lambda: self.is_home(flipper, self.new), PATIENCE)
                return
        raise Wrong("It was never cut while it writes.")

    def no_firmware(self) -> None:
        """Nothing to start: OK installs what is on the card."""
        with self.flipper(self.old[:FIRMWARE].ljust(SIZE, b"\xff")) as flipper:
            flipper.on()
            flipper.waits()
            flipper.press_until("ok", lambda: flipper.light() != BLUE)
            flipper.until(lambda: self.is_home(flipper, self.new), PATIENCE)

    def damaged(self) -> None:
        """A package with a wrong byte: red, with what happened and what comes of it, and the older firmware again."""
        shutil.copy(self.card, self.used)
        bad = bytearray((self.bundle / "firmware.dfu").read_bytes())
        bad[len(bad) // 2] ^= 1
        (self.scratch / "bad").write_bytes(bad)
        tool("mcopy", "-o", "-i", self.used, self.scratch / "bad", "::update/new/firmware.dfu")
        with Flipper(self.scratch, self.old, self.used) as flipper:
            flipper.on(asks=True)
            flipper.until(lambda: self.is_home(flipper, self.old), PATIENCE)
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
            flipper.until(lambda: self.is_home(flipper, self.old), PATIENCE)
            flipper.hold("left", 1500)
            flipper.command("system_reset")
            flipper.waits()
            flipper.press_until("left", lambda: flipper.runs() in ST)
            # The key can still be down, and after a reset that would be the recovery again.
            flipper.off()
            flipper.on()
            flipper.until(lambda: self.is_home(flipper, self.old), PATIENCE)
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
            for _ in range(3):
                flipper.until(lambda: self.is_home(flipper, self.new) and flipper.light() == OFF, PATIENCE)
                flipper.command("system_reset")
                time.sleep(0.5)
            # The first start of a firmware can erase the words beside the clock, and the count with them.
            if flipper.light() != BLUE:
                flipper.command("system_reset")
            flipper.waits()

    def momentum(self, folder: Path) -> None:
        """To Momentum with our updater, and back with theirs. It unpacks thousands of files, which can take an hour on a
        busy computer."""
        hour = 3600
        theirs = pieces(folder)
        make_card(self.used, 256, {"new": self.bundle, "mntm": folder}, "mntm")
        with Flipper(self.scratch, self.old, self.used) as flipper:

            def is_theirs() -> bool:
                flash = flipper.flash()
                return written(flash, theirs) == flash

            flipper.on(asks=True)
            flipper.until(is_theirs, hour)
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
            flipper.until(lambda: self.is_home(flipper, self.new), hour)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("bundle", type=Path, metavar="FOLDER")
    parser.add_argument("--cuts", type=int, default=20, metavar="N")
    parser.add_argument("--seed", type=int, default=1, metavar="N")
    parser.add_argument("--pictures", type=Path, metavar="FOLDER")
    parser.add_argument("--momentum", type=Path, metavar="FOLDER")
    given = parser.parse_args()
    random.seed(given.seed)
    with tempfile.TemporaryDirectory(prefix="update-test-") as scratch:
        walk = Walk(given.bundle, Path(scratch), given.pictures)
        steps = [walk.update, walk.card_later, walk.no_firmware, walk.damaged, walk.no_card, walk.keys, walk.never_works]
        steps.append(lambda: walk.cuts(given.cuts))
        if given.momentum:
            steps.append(lambda: walk.momentum(given.momentum))
        names = ["update", "card later", "no firmware", "damaged", "no card", "keys", "never works", "cuts", "momentum"]
        failed = 0
        for name, step in zip(names, steps, strict=False):
            print(f"{name}...", flush=True)
            try:
                step()
            except (Wrong, Failure) as why:
                failed += 1
                print(f"    FAILED: {why}", flush=True)
    print("It went wrong." if failed else "All of it went well.")
    return min(failed, 1)


if __name__ == "__main__":
    sys.exit(main())
