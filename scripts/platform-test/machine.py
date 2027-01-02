# SPDX-License-Identifier: GPL-3.0-only
"""The firmware in the emulator, one turn of its tasks at a time.

All tasks of the firmware run in one interrupt, `LCD`. This stops the emulator where that begins and where it ends,
through its door for a debugger, so nothing in the firmware has to know. In between it reads the clock, the picture and
the memory, and moves the fingers. Each instruction counts 16 ns there and a sleep takes no time here, so what is
measured does not depend on how busy this computer is."""

import re
import socket
import struct
import sys
from collections.abc import Callable
from contextlib import suppress
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from boot import BROKEN, CRASHED, NO_EMULATOR, OTHER_SCREEN, RAM, Failure, Flipper, crashed_at, record, write_png

PATIENCE = 30
"""After how many seconds here an emulator that does not stop any more hangs."""
AT_ONCE = 5
"""In microseconds. When the tasks begin again as soon as this, nobody else had the processor in between."""
SHORTEST = 40_000
"""How long a press lasts there at least, in microseconds: `PRESS_MIN_NS` in the emulator's flipper_panel.c."""
WIRE = 8 * (3 + 128) * 8 // 4
"""What a whole picture takes to the display, in microseconds: eight strips with their commands, at 4 Mbit/s. It goes out
beside the tasks, and the emulator does not count it."""
LATE = 10_000
"""In microseconds. A picture is on the display so long after it was drawn, at most."""
PAINT = 0xCCCC_CCCC
"""What cortex-m-rt fills the stack with at the start."""
GUARD = 1024
"""What may not be touched below the stack, and its alignment, as in crates/services/src/record.rs."""


class Ended(Exception):
    """The firmware does not go on from here, and this is what happened."""


class TurnedOff(Ended):
    """The power went off, or the emulator with it."""


class Symbols:
    """What the linker called things."""

    def __init__(self, path: Path):
        data = path.read_bytes()
        if data[:6] != b"\x7fELF\x01\x01":
            raise Failure(NO_EMULATOR, f"{path} is no ELF, and only that says where things are.")
        (start,), (size, count) = struct.unpack_from("<I", data, 32), struct.unpack_from("<HH", data, 46)
        sections = [struct.unpack_from("<10I", data, start + at * size) for at in range(count)]
        self.of = dict[str, tuple[int, int]]()
        self.functions = list[tuple[int, int, str]]()
        self.loaded = [(s[3], data[s[4] : s[4] + s[5]]) for s in sections if s[1] == 1 and s[2] & 2]
        for section in (s for s in sections if s[1] == 2):
            names = sections[section[6]][4]
            for name, value, length, kind in struct.iter_unpack("<IIIB3x", data[section[4] : section[4] + section[5]]):
                text = data[names + name : data.index(b"\0", names + name)].decode(errors="replace")
                self.of[text] = (value, length)
                if kind & 15 == 2:
                    self.functions.append((value & ~1, length, text))
        self.functions.sort()

    def __getitem__(self, name: str) -> int:
        if name not in self.of:
            raise Failure(NO_EMULATOR, f"The firmware has no {name}, and this needs to know where that is.")
        return self.of[name][0]

    def one(self, *path: str) -> int:
        """The one whose mangled name ends with these, in this order. The compiler puts `.0` behind a part of a value."""
        wanted = re.compile(".*".join(f"{len(part)}{part}" for part in path) + r"(\.\d+)?$")
        found = [value for name, (value, _) in self.of.items() if wanted.search(name)]
        if len(found) != 1:
            raise Failure(NO_EMULATOR, f"The firmware has {len(found)} of {'::'.join(path)}, and not one.")
        return found[0]

    def at(self, address: int) -> str:
        """The function that is there, by the names in its mangled one."""
        address &= ~1
        for value, length, name in self.functions:
            if value <= address < value + max(length, 2):
                return "::".join(names_in(name)) or name
        return f"{address:#010x}"

    def ends(self, name: str) -> dict[int, int]:
        """Where this function returns, or the one that it goes on into at its end, and how much of the stack each of these
        gives back. Others may go on into the same one, so the stack says who returns there."""
        value, length = self.of[name]
        ends, functions = dict[int, int](), {(value & ~1, length)}
        seen = set[tuple[int, int]]()
        while functions:
            seen.add(function := functions.pop())
            returns, goes_on = self.ways_out(*function)
            ends |= returns
            functions |= {(begin, length) for begin, length, _ in self.functions if begin in goes_on} - seen
        if not ends:
            raise Failure(NO_EMULATOR, f"{name} never returns, so nobody can say when the tasks end.")
        return ends

    def ways_out(self, value: int, length: int) -> tuple[dict[int, int], set[int]]:
        """Where a function returns, with how much of the stack that gives back, and where it jumps to outside of itself."""
        base, code = next((base, data) for base, data in self.loaded if base <= value < base + len(data))
        at, returns, goes_on = value, dict[int, int](), set[int]()
        while at < value + length:
            first, second = struct.unpack_from("<HH", code, at - base)
            # `bx lr`, a `pop` of the program counter, and the long form of that.
            if first == 0x4770:
                returns[at] = 0
            elif first >> 8 == 0xBD:
                returns[at] = 4 * (first & 0x1FF).bit_count()
            elif first == 0xE8BD and second >> 15:
                returns[at] = 4 * second.bit_count()
            # `b`, and the long form of that.
            to = None
            if first >> 11 == 0b11100:
                to = at + 4 + 2 * ((first & 0x7FF ^ 0x400) - 0x400)
            elif first >> 11 == 0b11110 and second & 0xD000 == 0x9000:
                sign = first >> 10 & 1
                high = (sign ^ (second >> 13 & 1) ^ 1) << 23 | (sign ^ (second >> 11 & 1) ^ 1) << 22
                to = at + 4 + (high | (first & 0x3FF) << 12 | (second & 0x7FF) << 1) - (sign << 24)
            if to is not None and not value <= to < value + length:
                goes_on.add(to)
            at += 4 if first >> 11 >= 0b11101 else 2
        return returns, goes_on


def names_in(mangled: str) -> list[str]:
    """Such as `oxiflipper`, `display`, `Link` and `draw`. In Rust's form a name has its length before it. What tells
    two of the same name apart, and what points back to something, has other digits in it and ends with a line."""
    found, at = list[str](), 2
    while mangled.startswith("_R") and at < len(mangled):
        if hit := re.compile(r"(\d+)_?").match(mangled, at):
            at = hit.end() + int(hit[1])
            name = mangled[hit.end() : at]
            if name and name not in found:
                found.append(name)
        elif hit := re.compile(r"[sBLG][0-9a-zA-Z]*_").match(mangled, at):
            at = hit.end()
        else:
            at += 1
    return found


class Debugger:
    """As much of GDB's protocol as this needs. It stops the emulator at a few places, and knows where and when."""

    STACK, PROGRAM_COUNTER = 13, 15
    CLOCK = "qRcmd," + b"qom-get /machine clock".hex()

    def __init__(self, path: Path, places: set[int]):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(PATIENCE)
        self.socket.connect(str(path))
        self.heard = b""
        self.places, self.at, self.clock, self.stack = places, 0, 0, 0
        self._ask(*(f"Z1,{place:x},2" for place in places))

    def close(self) -> None:
        self.socket.close()

    def go_on(self) -> int:
        """Until it gets to one of its places, and says which. Where it stands does not count until it is left."""
        # Whoever goes on from a place at which the emulator is to stop does not get away from there. So that one is aside for
        # one step, and no longer, because it may be the next one too. The step may also lead to another one.
        if self.at in self.places:
            self._run(f"z1,{self.at:x},2", "s", after=f"Z1,{self.at:x},2")
            if self.at in self.places:
                return self.at
        self._run("c")
        return self.at

    def _run(self, *packets: str, after: str | None = None) -> None:
        *_, stopped = self._ask(*packets)
        if stopped[:1] in ("W", "X"):
            raise TurnedOff("The power went off.")
        if after:
            self._ask(after)
        self.look()

    def look(self) -> None:
        """Where it stands, and when, in microseconds of the emulator."""
        at, stack, clock = self._ask(f"p{self.PROGRAM_COUNTER:x}", f"p{self.STACK:x}", self.CLOCK)
        self.at, self.stack = (int.from_bytes(bytes.fromhex(said[:8]), "little") for said in (at, stack))
        self.clock = int(clock)

    def number(self, address: int) -> int:
        """The word that is there."""
        (said,) = self._ask(f"m{address:x},4")
        return int.from_bytes(bytes.fromhex(said), "little")

    def _ask(self, *packets: str) -> list[str]:
        data = b"".join(b"$%s#%02x" % (packet.encode(), sum(packet.encode()) & 0xFF) for packet in packets)
        try:
            self.socket.sendall(data)
            return [self._answer() for _ in packets]
        except TimeoutError:
            # It has to stand still before it can go back to a moment. This ends the wait for the answer, with one.
            self.socket.sendall(b"\x03")
            self._answer()
            raise Ended("It hangs, and nothing in it notices that.") from None
        except OSError:
            raise TurnedOff("The power went off.") from None

    def _answer(self) -> str:
        said = b""
        while True:
            while not (hit := re.search(rb"\$([^#]*)#..", self.heard, re.DOTALL)):
                more = self.socket.recv(65536)
                if not more:
                    raise TurnedOff("The power went off.")
                self.heard += more
            self.heard, packet = self.heard[hit.end() :], hit[1]
            # What the monitor says comes in pieces, before the answer to the question.
            if packet[:1] == b"O" and packet != b"OK":
                said += bytes.fromhex(packet[1:].decode())
            else:
                return (said or packet).decode("latin-1")


class Turn(NamedTuple):
    """From when the tasks begin until all of them wait, in microseconds of the emulator."""

    began: int
    ended: int
    draws: bool


class Machine:
    """It stands still between two calls, right after the tasks had their turn."""

    OVER = b"prop /walk over null\n"

    def __init__(self, firmware: Path, card: Path | None):
        self.symbols = Symbols(firmware)
        self.begin, self.ends = self.symbols["LCD"] & ~1, self.symbols.ends("LCD")
        self.reset = self.symbols["Reset"] & ~1
        self.pictures = self.symbols.one("oxiflipper", "display", "PICTURES")
        guard = -(-self.symbols["__sheap"] // GUARD) * GUARD
        self.stack = range(guard + GUARD, self.symbols["_stack_start"], 4)
        self.longest = self.drawn = 0
        """For how long nobody else had a turn, in microseconds, and how many pictures there were."""
        self.was_free = self.busy_since = 0
        self.down = dict[str, int]()
        self.debugger: Debugger | None = None
        self.panel: socket.socket | None = None
        # What it writes goes to files that are gone when it ends, and those can also hold a moment to go back to.
        options = ["--", "-S", "-snapshot", "-icount", "shift=4,sleep=off", "-seed", "1", "-no-shutdown"]
        self.flipper = Flipper(firmware, card, options, PATIENCE)
        try:
            self.flipper.connect()
            folder = self.flipper.folder
            self.flipper.command(f'gdbserver "unix:{folder}/gdb.sock,server=on,wait=off"')
            self.debugger = Debugger(folder / "gdb.sock", {self.reset, self.begin, *self.ends})
            self.panel = socket.socket(socket.AF_UNIX)
            self.panel.settimeout(PATIENCE)
            self.panel.connect(str(folder / "panel.sock"))
            # Nothing is there, so it says this only at the end of what it was asked for.
            self.panel.sendall(b"watch /walk over\n")
            while self.OVER not in self.panel.recv(65536):
                pass
            self.debugger.go_on()
        except OSError as error:
            self.close()
            raise Failure(NO_EMULATOR, f"The emulator does not open its doors: {error}") from None
        except BaseException:
            self.close()
            raise

    def close(self) -> None:
        for door in (self.debugger, self.panel):
            if door:
                door.close()
        self.flipper.close()

    def clock(self) -> int:
        """In microseconds."""
        assert self.debugger
        return self.debugger.clock

    def turn(self) -> Turn:
        """Lets the tasks have their next one."""
        assert self.debugger
        self._until(lambda at: at == self.begin)
        began, stack = self.clock(), self.debugger.stack
        self._until(lambda at: at in self.ends and self.debugger.stack + self.ends[at] == stack)
        ended = self.clock()
        if began - self.was_free > AT_ONCE:
            self.busy_since = began
        self.longest = max(self.longest, ended - self.busy_since)
        self.was_free = ended
        before, self.drawn = self.drawn, self.debugger.number(self.pictures)
        return Turn(began, ended, self.drawn != before)

    def _until(self, is_it: Callable[[int], bool]) -> None:
        assert self.debugger
        while not is_it(at := self.debugger.go_on()):
            if at == self.reset:
                raise Ended(self.why())
            if at not in self.debugger.places:
                raise TurnedOff("It turned the power off.")

    def why(self) -> str:
        """What the firmware left in its memory before it began anew, in crates/services/src/record.rs."""
        ram = self.flipper.ram()
        at = record(ram)
        if at is None:
            return "It started again, and left no word of why."
        # The mark and two more words, then the cause, two numbers, 17 registers and the callers.
        words = struct.unpack_from("<96I", ram, at)
        cause, status, has_address, address = words[5:9]
        place, _ = crashed_at(ram, at)
        match cause:
            case 1:
                what = f"It panicked at {place}"
            case 2:
                what = "The stack ran over"
            case 3:
                what = "A task hung"
            case 4:
                where = f", address {address:#010x}" if has_address else ""
                what = f"The core could not go on, status {status:#010x}{where}"
            case 5:
                what = f"Nobody handles interrupt {status}"
            case _:
                what = f"It crashed, for the unknown cause {cause}"
        # The one that it was in, and who called it. The counter of the program and the one to go back to come first.
        callers = [self.symbols.at(word) for word in (words[26], words[25], *words[28:44]) if word]
        return f"{what}. It was in {', from '.join(dict.fromkeys(callers[:6]))}"

    def finger(self, key: str, is_down: bool) -> None:
        if is_down:
            self.down[key] = self.clock()
        else:
            self.down.pop(key, None)
        self._panel(f"{'press' if is_down else 'release'} {key}\n")

    def picture(self) -> bytes:
        """What is on the display, row by row, 1 for a dark dot."""
        rows = bytes.fromhex(self._panel(""))
        return bytes(byte >> bit & 1 for byte in rows for bit in range(7, -1, -1))

    def _let_go(self) -> None:
        """Takes the fingers off that were down as it ended. The emulator lets go of a key only after its shortest
        press, by the clock, and that is another one after going back."""
        assert self.debugger
        for key, since in list(self.down.items()):
            with suppress(Ended):
                while self.clock() < since + SHORTEST:
                    self.debugger.go_on()
            self.finger(key, False)

    def _panel(self, order: str) -> str:
        """It says what is on the display once it took the order."""
        assert self.panel
        self.panel.sendall(f"{order}refresh\n".encode())
        heard = b""
        while not heard.endswith(b"\n") or self.OVER not in heard:
            more = self.panel.recv(65536)
            if not more:
                raise TurnedOff("The power went off.")
            heard += more
        return re.findall(rb"lcd ([0-9a-f]{2048})\n", heard[: heard.index(self.OVER)])[-1].decode()

    def sent(self) -> dict[str, int]:
        """How much went out so far by each radio, the light and the contact, in bytes that the emulator keeps of it."""
        return {
            folder.name: sum(file.stat().st_size for file in folder.rglob("*") if file.is_file())
            for folder in self.flipper.folder.glob("*-tx*")
        }

    def stack_left(self) -> int:
        """How many bytes of it were never used since the start."""
        ram = self.flipper.ram()
        used = (at for at in self.stack if struct.unpack_from("<I", ram, at - RAM)[0] != PAINT)
        return next(used, self.stack.stop) - self.stack.start

    def save(self, name: str) -> None:
        self._moment("savevm", name)

    def load(self, name: str) -> None:
        assert self.debugger
        self._let_go()
        self._moment("loadvm", name)
        self.debugger.look()
        self.was_free = 0
        # The emulator takes all fingers off the keys when it goes on, so no key may go down before that.
        self.turn()
        self.longest = 0

    def forget(self, name: str) -> None:
        self._moment("delvm", name)

    def _moment(self, what: str, name: str) -> None:
        if said := self.flipper.command(f"{what} {name}").strip():
            raise Failure(NO_EMULATOR, f"{what}: {said}")
