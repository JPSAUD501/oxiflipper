#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/file_jobs_test.rs in the emulator, and does with its keys what a person does with their files.

    cargo firmware --example file_jobs_test
    run.py target/thumbv7em-none-eabihf/release/examples/file_jobs_test [TRIAL...]

Each trial has a card of its own, made here with dosfstools and mtools. What the device left on it is read by them too, and
so is every disk image on it, so no code of ours says whether ours is right. The trials are

    keys     looks, searches, copies, moves, deletes, restores, unpacks and names, on the card and in a disk image
    asks     the same and packing as a program asks for it, some of it stopped or let go of halfway
    errand   another area has the person pick a file
    trouble  images that are cut or no disk, a card that comes out at each step, and somebody else who has the card
    long     a folder with 1,000 files, a file of 10 MB, and how long they take
    emptied  the trash, stopped halfway

Without one, it runs all of them. It ends with 0 when all of that held, 1 when it did not, and with the other codes of
scripts/emulator/boot.py, which it uses. OXIFLIPPER_EMULATOR says which emulator.
"""

import argparse
import gzip
import hashlib
import io
import random
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
import time
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/emulator"))
import boot  # noqa: E402

MARK = b"oxi file jobs 1\0"
WORDS = struct.Struct("<18I")
ASKS, ANSWER = 40, struct.Struct("<4I100s")
PATIENCE = 90  # seconds
DONE, STOPPED = 1, 2
KEYBOARD = ("left", "down", "down", "down", "down", "ok")
"""From the first letter of the keyboard to the last of the commands beside it."""
MB = 1 << 20
KEPT = 64 << 10
"""How much of a copy is written before it stays, in crates/trash: what a card that comes out can lose."""
OPTIONS = ["-icount", "shift=4,sleep=on"]
"""It counts instructions, so that what the firmware measures is not how busy this computer is."""


class Bad(Exception):
    pass


class Answer(NamedTuple):
    ending: int
    took: int
    number: int
    words: str


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    millis: int
    changes: int
    is_busy: int
    done: int
    ended: int
    ending: int
    took: int
    refused: int
    latest: int
    slowest: int
    free: int
    least: int
    stack_start: int
    stack_end: int
    is_taken: int
    asked: int
    asks: int
    keys: int
    name: str
    title: str
    says: str
    answers: list[Answer]


def text(ram: bytes, at: int, size: int) -> str:
    (length,) = struct.unpack_from("<I", ram, at)
    return ram[at + 4 : at + 4 + min(length, size)].decode(errors="replace")


class Card:
    """A card and what is on it, as mtools see it."""

    def __init__(self, path: Path, megabytes: int = 128, label: str = "TRIAL"):
        self.path = path
        subprocess.run(["truncate", "-s", f"{megabytes}M", path], check=True)
        call = ["mkfs.vfat", "-n", label, "-F", "32" if megabytes > 64 else "12", path]
        subprocess.run(call, check=True, capture_output=True)

    def tool(self, *call: str | Path, wrong_is_fine: bool = False) -> bytes:
        done = subprocess.run([call[0], "-i", self.path, *call[1:]], capture_output=True)
        if done.returncode and not wrong_is_fine:
            raise Bad(f"{call}: {done.stderr.decode(errors='replace')}")
        return done.stdout

    def make(self, folder: str) -> None:
        if folder:
            above = folder.rpartition("/")[0]
            self.make(above)
            self.tool("mmd", "-D", "s", f"::/{folder}", wrong_is_fine=True)

    def put(self, files: dict[str, bytes]) -> "Card":
        with tempfile.TemporaryDirectory() as scratch:
            folders = dict[str, list[Path]]()
            for number, (path, data) in enumerate(files.items()):
                folder, _, name = path.rpartition("/")
                here = Path(scratch) / str(number)
                here.mkdir()
                (here / name).write_bytes(data)
                folders.setdefault(folder, []).append(here / name)
            for folder, paths in folders.items():
                self.make(folder)
                self.tool("mcopy", "-Q", *paths, f"::/{folder}")
        return self

    def files(self) -> dict[str, bytes]:
        """All that is on it, with every byte."""
        with tempfile.TemporaryDirectory() as scratch:
            self.tool("mcopy", "-s", "-n", "-Q", "::/", scratch)
            root = Path(scratch)
            return {
                str(path.relative_to(root)): path.read_bytes() if path.is_file() else b"folder"
                for path in sorted(root.rglob("*"))
            }

    def check(self, what: str, lost: int = 0) -> dict[str, bytes]:
        """Whether a computer finds nothing to mend, but for as many bytes of no file as may be `lost`."""
        if lost:
            before = self.files()
            done = subprocess.run(["fsck.vfat", "-a", self.path], capture_output=True, text=True)
            found = re.search(r"^ *Reclaimed .* \((\d+) bytes\)", done.stdout, re.MULTILINE)
            right(f"{what} lost little", (int(found[1]) if found else 0) <= lost, done.stdout.strip())
            after = self.files()
            # It can put what it found of no file in files of its own.
            changed = [path for path, data in before.items() if after.get(path) != data]
            same(f"and no file of {what} changed with that", changed, [])
        done = subprocess.run(["fsck.vfat", "-n", "-v", self.path], capture_output=True, text=True)
        if done.returncode:
            raise Bad(f"{what} has a file system that has to be mended:\n{done.stdout}{done.stderr}")
        return self.files()


def image(files: dict[str, bytes], megabytes: int = 1) -> bytes:
    with tempfile.TemporaryDirectory() as scratch:
        return Card(Path(scratch) / "disk", megabytes, "DISK").put(files).path.read_bytes()


def files_in(data: bytes, what: str, lost: int = 0) -> dict[str, bytes]:
    with tempfile.TemporaryDirectory() as scratch:
        path = Path(scratch) / "disk"
        path.write_bytes(data)
        card = Card.__new__(Card)
        card.path = path
        return card.check(what, lost)


def archive(files: dict[str, bytes], is_packed: bool = True) -> bytes:
    into = io.BytesIO()
    with tarfile.open(fileobj=into, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for path, data in files.items():
            head = tarfile.TarInfo(path)
            head.size = len(data)
            tar.addfile(head, io.BytesIO(data))
    return gzip.compress(into.getvalue()) if is_packed else into.getvalue()


def some(size: int, seed: int) -> bytes:
    return random.Random(seed).randbytes(size)


class Device(boot.Flipper):
    least = 1 << 30
    deepest = 0
    spare = 1 << 30
    """What was never used of the stack of the card, which is the first thing in the memory."""

    def __init__(self, firmware: Path, card: Card):
        super().__init__(firmware, card.path, ["--", *OPTIONS], PATIENCE)

    def __enter__(self) -> "Device":
        try:
            self.start()
            self.until("came up", lambda now: now.asks < ASKS)
            # The example opens the first screen as a program does, and then no key counts that was on its way already.
            self.pause(1500)
        except Exception as failure:
            self.__exit__(type(failure))
            raise
        return self

    def __exit__(self, kind, *_) -> None:
        try:
            if kind is None:
                # The card gets what makes its next start faster once nobody used it for two seconds.
                time.sleep(4)
                self.report()
            elif self.monitor and kind is boot.Failure:
                now = self.report()
                room = now.stack_start - now.stack_end
                print(f"{self.deepest} of {room} bytes of the stack were used: {now}", file=sys.stderr)
                boot.code_of(self.log)
                self.tell_fault()
        finally:
            self.close()

    def report(self) -> Report:
        ram = self.ram()
        at = ram.find(MARK)
        if at < 0:
            raise Bad("The firmware is not the one of the test.")
        words = WORDS.unpack_from(ram, at + len(MARK))
        at += len(MARK) + WORDS.size
        said = []
        for size in (32, 64, 256):
            said.append(text(ram, at, size))
            at += 4 + size
        answers = [ANSWER.unpack_from(ram, at + number * ANSWER.size) for number in range(ASKS)]
        rows = [Answer(*row[:3], row[4][: row[3]].decode(errors="replace")) for row in answers]
        report = Report(*words, *said, rows)
        if report.stack_start:
            low, high = report.stack_end - boot.RAM, report.stack_start - boot.RAM
            self.deepest = max(self.deepest, high - low - boot.unused(ram[low:high]))
            # Before it came up, nobody painted that one yet.
            if report.asks < ASKS:
                self.spare = min(self.spare, boot.unused(ram))
        self.least = min(self.least, report.least)
        return report

    def until(self, what: str, is_right, patience: float = PATIENCE) -> Report:
        end = time.monotonic() + patience
        while not is_right(report := self.report()):
            self.check()
            if time.monotonic() > end:
                raise Bad(f"It never {what}: {report._replace(answers=[])}")
            time.sleep(0.03)
        return report

    def is_on(self, name: str, says: str | None = None, patience: float = PATIENCE) -> Report:
        """Waits for a screen, and for words on it."""
        return self.until(
            f"was on {name}{f' with {says!r}' if says else ''}",
            lambda now: now.name == name and (says is None or says in now.says),
            patience,
        )

    def key(self, key: str, times: int = 1) -> None:
        for _ in range(times):
            before = self.report()
            for _ in range(5):
                self.press(key, 60)
                pressed = self.report().millis
                now = self.until("got so far", lambda now: now.keys > before.keys or now.millis > pressed + 1000)
                if now.keys > before.keys:
                    break
                # On a busy computer, the emulator can miss one that is so short.
            else:
                raise Bad(f"It does not hear {key}.")

    def pause(self, milliseconds: int) -> Report:
        """Waits by the clock of the device, which is behind ours when this computer is busy."""
        end = self.report().millis + milliseconds
        return self.until("got so far", lambda now: now.millis >= end)

    def quiet(self) -> Report:
        """When nothing goes on, and nothing changed for as long as the shell gives a new picture before a key counts."""
        since, last = 0, None
        end = time.monotonic() + 4 * PATIENCE
        while time.monotonic() < end:
            now = self.report()
            state = (now.changes, now.is_busy, now.ended)
            if state != last or now.is_busy:
                since, last = now.millis, state
            if now.millis - since > 450:
                return now
            time.sleep(0.03)
        raise Bad(f"It never came to rest: {now._replace(answers=[])}")

    def select(self, words: str) -> None:
        first = now = self.quiet()
        while now.says != words:
            self.key("down")
            now = self.quiet()
            if now.says == first.says:
                raise Bad(f"There is no {words!r}: {now._replace(answers=[])}, and before {first._replace(answers=[])}")

    def choose(self, words: str) -> None:
        self.select(words)
        # What changes something waits until there was time to read it.
        self.pause(700)
        self.key("ok")

    def back_to(self, title: str) -> None:
        """Presses Back until a list with this title is on."""
        while (now := self.quiet()).name != "files.list" or now.title != title:
            if not now.name.startswith("files."):
                raise Bad(f"The way back to {title} went to {now._replace(answers=[])}")
            self.key("back")

    def save_name(self, letters: int = 0) -> None:
        """Types the first letter of the keyboard so many times, and saves."""
        self.quiet()
        self.key("ok", letters)
        for key in KEYBOARD:
            self.key(key)

    def card(self, is_in: bool) -> None:
        if answer := self.command(f"qom-set /machine sd-card {'on' if is_in else 'off'}").strip():
            raise Bad(answer)

    def somebody_else(self, has_it: bool) -> None:
        """Whether somebody else has the card. The example takes it when the cable is pulled."""
        self.set("charger", "usb", "off" if has_it else "on")
        self.until("saw the cable", lambda now: bool(now.is_taken) == has_it)

    def all_asked(self) -> list[Answer]:
        report = self.until("did all that was asked", lambda now: now.asked >= now.asks, 4 * PATIENCE)
        return report.answers[: report.asks]


def right(what: str, is_right: bool, more: object = "") -> None:
    print(f"  {'ok ' if is_right else 'BAD'} {what}{f': {more}' if more != '' else ''}", flush=True)
    if not is_right:
        raise Bad(what)


def same(what: str, got: object, wanted: object) -> None:
    right(what, got == wanted, "" if got == wanted else f"{got!r}, and not {wanted!r}")


def no_halves(files: dict[str, bytes]) -> bool:
    return not any(".copy" in path.split("/") or path.endswith("OXIFLIP.TMP") for path in files)


PACK = {"tv/a.ir": b"Filetype: IR library file\n" * 40, "tv/deep/b.ir": some(50_000, 3), "one.txt": b"1"}


def keys(firmware: Path, folder: Path) -> Device:
    gate, disk = some(9000, 1), image({"LEIAME.TXT": b"old", "music/song.fmf": b"la"})
    card = Card(folder / "keys.img").put(
        {
            "nfc/Casa.nfc": b"card",
            "nfc/Casa.shd": b"shadow",
            "subghz/Gate.sub": gate,
            "notas/Lista.txt": b"abc",
            "notas/Crachá.txt": b"abc",
            "Old.img": disk,
            "pack.tgz": archive(PACK),
        }
    )
    with Device(firmware, card) as device:
        device.is_on("files.list")
        device.choose("notas")
        device.choose("Lista.txt")
        device.choose("Details")
        now = device.until("said its sum", lambda now: now.name == "files.details" and not now.is_busy)
        right("details have a sum", now.ending == DONE and "900150983cd24fb0" in now.says.replace(" ", ""), repr(now.says))
        device.back_to("Files")
        device.choose("More")
        device.choose("Find")
        device.quiet()
        for key in ("right", "right", "ok", "left", "left"):
            device.key(key)
        device.save_name()
        device.is_on("files.found")
        device.select("Crachá.txt")
        right("a search finds a name by a part of it", True)
        device.back_to("Files")
        device.choose("subghz")
        device.choose("Gate.sub")
        device.choose("Copy")
        device.is_on("files.place")
        # It begins in the folder where the thing is, and Back leads out of that.
        device.quiet()
        device.key("back")
        device.choose("notas")
        device.choose("Copy here")
        device.is_on("files.job", "Copied")
        device.is_on("files.list")
        same("a copy ends on the copy", device.quiet().says, "Gate.sub")
        device.choose("Gate.sub")
        device.choose("Rename")
        device.save_name(letters=1)
        device.is_on("files.name.saved")
        device.is_on("files.item")
        device.choose("Move to")
        device.choose("New folder")
        device.save_name(letters=1)
        device.is_on("files.place")
        device.choose("Move here")
        device.is_on("files.list")
        device.back_to("Files")

        device.choose("nfc")
        device.choose("Casa.nfc")
        device.choose("Delete")
        device.is_on("files.delete")
        device.choose("To trash")
        device.is_on("files.deleted")
        device.is_on("files.list")
        device.back_to("Files")
        device.choose("More")
        device.choose("Trash")
        device.is_on("files.trash")
        device.select("Casa.nfc")
        device.key("ok")
        device.choose("Restore")
        device.is_on("files.trash.back")
        device.is_on("files.list")
        device.back_to("Files")

        device.choose("pack.tgz")
        device.choose("Unpack")
        device.choose("Unpack here")
        device.is_on("files.job", "Unpacked")
        device.is_on("files.list")
        same("the unpacked folder is on", device.quiet().says, "pack")

        device.choose("Old.img")
        device.choose("Open")
        device.is_on("files.list")
        same("an image opens as a folder", device.quiet().says, "music")
        device.choose("LEIAME.TXT")
        device.choose("Copy")
        device.choose("nfc")
        device.choose("Copy here")
        device.is_on("files.job", "Copied")
        device.is_on("files.list")
        device.key("up")
        device.choose("Casa.nfc")
        device.choose("Move to")
        device.quiet()
        device.key("back")
        device.choose("Old.img")
        device.choose("Move here")
        device.is_on("files.job", "Moved")
        device.is_on("files.list")
        same("what moved is in the image", device.quiet().says, "Casa.nfc")
        device.choose("LEIAME.TXT")
        device.choose("Delete")
        # There is no trash in an image, and what is gone for good takes a held key.
        device.choose("Delete")
        device.press("ok", 1500)
        device.is_on("files.deleted")
        device.is_on("files.list")
        device.back_to("Files")
        device.choose("pack.tgz")
        device.choose("Unpack")
        device.choose("Old.img")
        device.choose("Unpack here")
        device.is_on("files.job", "Unpacked")
        device.is_on("files.list")
        device.quiet()
    files = card.check("the card")
    same("the copy has a new name in a new folder", files.get("notas/A/Gatea.sub") or files.get("A/Gatea.sub"), gate)
    same("the first one is as it was", files["subghz/Gate.sub"], gate)
    for path, data in PACK.items():
        same(f"pack/{path}", files.get(f"pack/{path}"), data)
    same("what came out of the image", files.get("nfc/LEIAME.TXT"), b"old")
    right("what moved is gone from the card", "nfc/Casa.nfc" not in files and "nfc/Casa.shd" not in files)
    right("no half of anything is left", no_halves(files), sorted(files))
    inside = files_in(files["Old.img"], "the image")
    same("both parts are in the image", (inside.get("Casa.nfc"), inside.get("Casa.shd")), (b"card", b"shadow"))
    right("what was deleted in it is gone, and the rest is not", "LEIAME.TXT" not in inside and "music/song.fmf" in inside)
    for path, data in PACK.items():
        same(f"Old.img/pack/{path}", inside.get(f"pack/{path}"), data)
    right("no half of anything is left in it", no_halves(inside), sorted(inside))
    return device


def asks(firmware: Path, folder: Path) -> Device:
    big, small = some(3 * MB, 5), some(70_000, 6)
    disk = image({"a.txt": b"a"}, 8)
    lines = [
        "whole|0|pack|/ext/set|/ext/set.tar",
        "whole|0|unpack|/ext/set.tar|/ext/again",
        "whole|0|copy|/ext/set|/ext/disk.img/set",
        "whole|0|tree|/ext/disk.img",
        "whole|0|find|small|/ext/disk.img",
        "whole|0|pack|/ext/disk.img/set|/ext/disk.img/set.tar",
        "whole|0|unpack|/ext/disk.img/set.tar|/ext/out",
        "whole|0|replace|/ext/set/small.bin|/ext/old.bin",
        "whole|0|merge|/ext/one|/ext/two",
        "whole|0|trash|/ext/away.txt",
        "whole|0|delete|/ext/gone.txt",
        "whole|0|list",
        "whole|0|copy|/ext/set|/ext/again",
        "whole|0|copy|/ext/nothing|/ext/something",
        "whole|0|move|/ext/disk.img/a.txt|/ext/a.txt",
        "stop|300|copy|/ext/big.bin|/ext/stopped.bin",
        "stop|300|copy|/ext/big.bin|/ext/disk.img/stopped.bin",
        "stop|300|pack|/ext/big.bin|/ext/stopped.tar",
        "stop|300|unpack|/ext/big.tgz|/ext/stopped",
        "drop|300|copy|/ext/big.bin|/ext/disk.img/dropped.bin",
        "whole|0|copy|/ext/set/small.bin|/ext/disk.img/after.bin",
        "drop|300|copy|/ext/big.bin|/ext/dropped.bin",
        "drop|300|unpack|/ext/big.tgz|/ext/dropped",
        "whole|0|copy|/ext/set/small.bin|/ext/after.bin",
        "whole|0|empty|0",
    ]
    card = Card(folder / "asks.img").put(
        {
            "asks.txt": "\n".join(lines).encode(),
            "set/small.bin": small,
            "set/deep/x.txt": b"x",
            "disk.img": disk,
            "old.bin": b"old",
            "one/same.txt": b"one",
            "one/1.txt": b"1",
            "two/same.txt": b"two",
            "away.txt": b"away",
            "gone.txt": b"gone",
            "big.bin": big,
            "big.tgz": archive({"big.bin": big}),
        }
    )
    with Device(firmware, card) as device:
        answers = device.all_asked()
        for line, answer in zip(lines, answers):
            print(f"      {answer.ending:4} {answer.took:6} ms  {line}  {answer.words!r}")
    endings = [answer.ending for answer in answers]
    same("what is whole is done", [endings[at] for at in (*range(12), 14, 20, 23, 24)], [DONE] * 16)
    right("a name in use and one that is not there are refused", endings[12] > 100 and endings[13] > 100, endings[12:14])
    same("what is stopped or let go of says so", [endings[at] for at in (15, 16, 17, 18, 19, 21, 22)], [STOPPED] * 7)
    right("every row of the image", "small.bin" in answers[4].words, answers[4].words)
    files = card.check("the card")
    same("unpacked as it was packed", (files["again/set/small.bin"], files["again/set/deep/x.txt"]), (small, b"x"))
    with tarfile.open(fileobj=io.BytesIO(files["set.tar"])) as tar:
        names = {member.name.rstrip("/") for member in tar.getmembers()}
        same("tar reads our archive", tar.extractfile("set/small.bin").read(), small)
        right("with all that was in it", {"set", "set/deep", "set/deep/x.txt"} <= names, names)
    same("out of the archive in the image", files["out/set/small.bin"], small)
    same("a new one took the place of the old one", files["old.bin"], small)
    same("two folders are one", files["two/same.txt"], b"two")
    right("with all of both", files.get("two/1.txt") == b"1" and files.get("two/same 2.txt") == b"one")
    right("and only one", not any(path.startswith("one") for path in files))
    right("deleted for good and not", "gone.txt" not in files and "away.txt" not in files)
    same("out of the image", files["a.txt"], b"a")
    same("after one that was let go of", files["after.bin"], small)
    same("nothing of what was stopped", [path for path in files if "stopped" in path or "dropped" in path], [])
    right("no half of anything is left", no_halves(files), sorted(files))
    inside = files_in(files["disk.img"], "the image")
    same("the copy in the image", (inside["set/small.bin"], inside["after.bin"]), (small, small))
    same("nothing of what was stopped in it", [path for path in inside if "stopped" in path or "dropped" in path], [])
    right("no half of anything is left in it", no_halves(inside), sorted(inside))
    return device


def errand(firmware: Path, folder: Path) -> Device:
    card = Card(folder / "errand.img").put(
        {"badusb/hello.txt": b"STRING hello\n", "badusb/more/x.txt": b"STRING x\n", "asks.txt": b"whole|0|open|badusb"}
    )
    with Device(firmware, card) as device:
        device.all_asked()
        device.is_on("badusb")
        device.key("ok")
        now = device.until("asked Files for one", lambda now: now.name.startswith("files."))
        right("Files does the errand", True, now.name)
        device.choose("more")
        device.quiet()
        device.key("back")
        device.choose("hello.txt")
        now = device.until("came back with it", lambda now: now.name.startswith("badusb"))
        right("the file goes to who asked", True, now.name)
    card.check("the card")
    return device


def trouble(firmware: Path, folder: Path) -> Device:
    whole = image({"a.txt": b"a", "b.bin": some(300_000, 8)}, 4)
    big = some(2 * MB, 9)
    files = {
        "cut.img": whole[: 200 * 1024],
        "bad.img": some(4096, 10),
        "empty.img": b"",
        "good.img": whole,
        "big.bin": big,
        "two.img": image({"t.txt": b"t"}, 4),
        "new/n.txt": b"n",
        "early/e.txt": b"e",
        "nfc/1.nfc": b"1",
    }
    card = Card(folder / "trouble.img").put(files)
    with Device(firmware, card) as device:
        for name in ("bad.img", "empty.img"):
            device.choose(name)
            device.choose("Open")
            now = device.is_on("files.not-read")
            right(f"{name} is no disk", True, repr(now.says))
            device.key("back")
            device.quiet()
            if device.report().name != "files.list":
                device.key("back")
            device.is_on("files.list")

        device.choose("cut.img")
        device.choose("Open")
        device.is_on("files.list")
        same("what is there of an image that is cut can be seen", device.quiet().says, "a.txt")
        copy_into(device, "nfc", "b.bin")
        now = device.is_on("files.job", "damaged")
        right("what is not there of it does not come out as whole", True, repr(now.says))
        device.quiet()
        device.key("back")
        device.back_to("Files")

        device.choose("good.img")
        device.choose("Open")
        device.choose("a.txt")
        device.quiet()
        device.card(False)
        device.choose("Details")
        now = device.is_on("sdcard.missing")
        right("the card of an open image is out", True, repr(now.says))
        device.card(True)
        now = device.is_on("files.details", "0cc175b9c0f1b6a8")
        right("and what is in the image is there again with it", True)
        device.back_to("Files")

        copy_into(device, "early")
        device.card(False)
        # How far it is by then depends on how busy this computer is.
        now = device.until("noticed it", lambda now: not now.is_busy or "taken out" in now.says)
        right("a card that is out at once ends it, or is asked for", now.is_busy or now.ending > 100, (now.says, now.ending))
        device.card(True)
        device.quiet()
        device.back_to("Files")

        for folder in ("nfc", "good.img"):
            copy_into(device, folder)
            device.until("wrote something", lambda now: now.done > 100)
            device.card(False)
            now = device.is_on("files.job", "taken out")
            right(f"on the way to {folder}, a card that is out is asked for", True, repr(now.says))
            device.card(True)
            device.is_on("files.list", patience=4 * PATIENCE)
            same("and the copy goes on", device.report().ending, DONE)
            device.back_to("Files")

        for folder in ("new", "two.img"):
            copy_into(device, folder)
            device.until("wrote something", lambda now: now.done > 100)
            device.somebody_else(True)
            now = device.is_on("sdcard.in-use", "in use")
            right(f"on the way to {folder}, somebody else takes the card", True, repr(now.says))
            device.somebody_else(False)
            device.quiet()
            device.key("back")
            device.back_to("Files")

        for folder in ("new", "two.img"):
            copy_into(device, folder)
            device.until("wrote something", lambda now: now.done > 100)
            before = device.report().millis
            device.key("back")
            now = device.is_on("files.job", "Stopped")
            right(f"on the way to {folder}, Back stops it", now.ending == STOPPED, (now.millis - before, now.says))
            device.quiet()
            device.key("back")
            device.back_to("Files")

        device.select("good.img")
        device.somebody_else(True)
        device.key("ok")
        device.choose("Open")
        now = device.until("said why", lambda now: now.ending > 100)
        now = device.quiet()
        right("an image does not open while somebody else has the card", "in use" in now.says.lower(), (now.name, now.says))
        device.somebody_else(False)
        device.quiet()
    # The card came out once in the middle of each of these copies.
    now = card.check("the card", KEPT)
    inside = files_in(now["good.img"], "the image", KEPT)
    same("the file is whole on the card and in the image", (now["nfc/big.bin"], inside["big.bin"]), (big, big))
    same("and what was there is as it was", inside["a.txt"], b"a")
    same("nothing of what was stopped is in the folder", [path for path in now if path.startswith("new/")], ["new/n.txt"])
    same("nor in the image", list(files_in(now["two.img"], "the other image")), ["OXIFLIP.LOG", "t.txt"])
    right("no half of anything is left", no_halves(now) and no_halves(inside), sorted(now))
    right("nor is what the cut image did not have", "nfc/b.bin" not in now)
    for name in ("cut.img", "bad.img", "empty.img"):
        same(f"{name} is as it was", now[name], files[name])
    return device


def copy_into(device: Device, folder: str, name: str = "big.bin") -> None:
    device.choose(name)
    device.choose("Copy")
    device.is_on("files.place")
    device.choose(folder)
    device.choose("Copy here")
    device.is_on("files.job")


def long(firmware: Path, folder: Path) -> Device:
    big = some(10 * MB, 11)
    many = {f"many/File {number}.txt": b"x" for number in range(1, 1001)}
    # It first counts what there is, for two seconds and a half.
    lines = [
        "whole|0|copy|/ext/big.bin|/ext/copy.bin",
        "stop|1500|delete|/ext/half",
        "stop|6000|delete|/ext/half",
        "whole|0|delete|/ext/more",
    ]
    more = {path.replace("many", other): data for other in ("half", "more") for path, data in many.items()}
    # The screen of a job goes with the job.
    asked = "\n".join([*lines, "whole|0|open|files"]).encode()
    card = Card(folder / "long.img", 256).put({"big.bin": big, "asks.txt": asked, **many, **more})
    with Device(firmware, card) as device:
        # The keys go on meanwhile.
        for at, line in enumerate(lines):
            slowest = latest = 0
            while (now := device.report()).asked <= at:
                device.press("down", 60)
                time.sleep(0.15)
                now = device.report()
                slowest, latest = max(slowest, now.slowest), max(latest, now.latest)
            answer = now.answers[at]
            print(f"      {answer.ending} {answer.took:6} ms, a key {slowest} ms at most, a look {latest} ms late: {line}")
            right("a key has its picture within a frame", slowest <= 50 and latest <= 20, (slowest, latest))
            if line.startswith("stop"):
                right("it ends as soon as it is stopped", answer.took - int(line.split("|")[1]) < 200, answer.took)
        device.all_asked()
        device.back_to("Files")
        device.choose("many")
        now = device.quiet()
        right("1,000 files are listed", now.says == "File 1.txt", f"{now.took} ms")
        took = []
        for number in range(2, 61):
            device.key("down")
            now = device.quiet()
            took.append(now.took)
            if now.says != f"File {number}.txt":
                raise Bad(f"{now.says} and not {number}")
        device.key("up", 1)
        print(f"      a row that was not at hand: {max(took)} ms")
        right("every row is in its place", True)
    files = card.check("the card")
    same("10 MB are the same", hashlib.md5(files["copy.bin"]).digest(), hashlib.md5(big).digest())
    left = [path for path in files if path.startswith("half/")]
    right("what was stopped deleted some", 0 < len(left) < 1000, len(left))
    right("and the other is gone", not any(path.startswith("more") for path in files))
    right("no half of anything is left", no_halves(files))
    return device


def emptied(firmware: Path, folder: Path) -> Device:
    lines = "whole|0|trash|/ext/many", "stop|2000|empty|0", "whole|0|list"
    many = {f"many/File {number}.txt": b"x" for number in range(1, 301)}
    card = Card(folder / "emptied.img").put({"asks.txt": "\n".join(lines).encode(), **many})
    with Device(firmware, card) as device:
        _, stopped, rows = device.all_asked()
    right("it ends as soon as it is stopped", stopped.ending == STOPPED and stopped.took < 2200, stopped.took)
    right("the folder is still in the trash", rows.words.endswith("/ext/many"), rows.words)
    left = [path for path in card.check("the card") if path.startswith(".trash/") and "File " in path]
    right("with a part of what was in it", 0 < len(left) < 300, len(left))
    return device


TRIALS = {"keys": keys, "asks": asks, "errand": errand, "trouble": trouble, "long": long, "emptied": emptied}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("trials", nargs="*", metavar="TRIAL", choices=[[], *TRIALS], default=[])
    parser.add_argument("--keep", type=Path, help="a folder for the cards")
    given = parser.parse_args()
    with tempfile.TemporaryDirectory() as scratch:
        folder = given.keep or Path(scratch)
        folder.mkdir(parents=True, exist_ok=True)
        try:
            for name in given.trials or TRIALS:
                print(name, flush=True)
                device = TRIALS[name](given.firmware, folder)
                print(f"  {device.least} bytes of the arena free at least, and {device.deepest} of the stack used")
                print(f"  {device.spare} bytes of the stack of the card never used")
        except Bad as bad:
            print(f"BAD {bad}", file=sys.stderr)
            return 1
        except boot.Failure as failure:
            print(failure, file=sys.stderr)
            return failure.code
    return 0


if __name__ == "__main__":
    sys.exit(main())
