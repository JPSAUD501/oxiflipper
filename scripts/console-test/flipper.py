#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""A Flipper in the emulator that runs firmware/examples/link_test.rs, the open port at the other end of its cable, and the
old messages. The run.py here and the one of link-test use it."""

import re
import shutil
import socket
import struct
import sys
import tempfile
import time
import traceback
from collections.abc import Callable, Iterator
from contextlib import contextmanager, suppress
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "scripts/emulator"), str(ROOT / "scripts/usb-test")]
import boot  # noqa: E402
from computer import Computer, Refused  # noqa: E402, F401

MARK = b"oxi link test  1"
MESSAGES = ROOT / "crates/protocol/tests/old_messages.txt"
OUT, BACK = 1, 2
PROMPT = b">: "
PATIENCE = 30  # seconds
WIDTH, HEIGHT = 128, 64
MORE_FLASH = 0x0810_0000
"""Right after the flash of the chip. Only the emulator has it, and there only when it is told what is in it."""


def more_flash(elf: bytes) -> bytes:
    """The code that has no room in the flash of the chip, as firmware/build.rs puts it."""
    (start,), (size, count) = struct.unpack_from("<I", elf, 28), struct.unpack_from("<HH", elf, 42)
    for at in range(start, start + size * count, size):
        kind, offset, _, address, length = struct.unpack_from("<5I", elf, at)
        if (kind, address) == (1, MORE_FLASH):
            return elf[offset : offset + length]
    raise ValueError("this firmware was built without OXIFLIPPER_LARGE_EXAMPLE")


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    console: int
    sessions: int
    in_arena: int
    question: int
    acting: int
    presses: int
    down: int
    has_card: int
    turn: int
    jobs: int
    free: int
    is_locked: int
    now: int


class Device(boot.Flipper):
    def __init__(self, firmware: Path, card: Path, *options: str):
        with socket.create_server(("127.0.0.1", 0)) as free:
            self.port = free.getsockname()[1]
        self.more = tempfile.NamedTemporaryFile(prefix="oxiflipper-", suffix=".bin")
        self.more.write(more_flash(firmware.read_bytes()))
        self.more.flush()
        more = "-global", f"stm32wb55-soc.more-memory={self.more.name}"
        super().__init__(firmware, card, ["--usbip", str(self.port), *options, "--", *more], PATIENCE)
        self.has_cable = True

    def report(self) -> Report:
        ram = self.ram()
        at = ram.find(MARK)
        assert at >= 0, "the firmware is not the one of the test"
        return Report(*struct.unpack_from("<13I", ram, at + len(MARK)))

    def until(self, is_right: Callable[[Report], bool], patience: float = PATIENCE) -> Report:
        end = time.monotonic() + patience
        while not is_right(report := self.report()):
            self.check()
            assert time.monotonic() < end, f"it never came: {report}"
            time.sleep(0.05)
        return report

    def press(self, key: str, milliseconds: int) -> None:
        """The emulator lets go of the key by its own clock, which also goes on while the chip has nothing to do. On a busy
        computer all of a short press can pass before the chip has its turn, and then nobody pressed anything."""
        while True:
            before = self.report()
            super().press(key, milliseconds)
            end = before.now + milliseconds + 200
            if self.until(lambda now: now.presses != before.presses or now.now >= end).presses != before.presses:
                return

    def rests(self, milliseconds: int) -> None:
        """By its own clock, which is slower than ours when the computer is busy."""
        end = self.report().now + milliseconds
        self.until(lambda report: report.now >= end)

    def answers(self, kind: int, key: str = "ok", held: int = 100, patience: float = PATIENCE) -> None:
        """The person answers a question. It does not listen to a finger that was on its way already."""
        self.until(lambda report: report.question == kind, patience)
        self.rests(1000)
        self.press(key, held)
        self.until(lambda report: report.question != kind)

    def shows(self, lights: dict[str, str]) -> None:
        """They get there step by step."""
        end = time.monotonic() + PATIENCE
        while (now := {what: self.command(f"qom-get /machine/led {what}").strip() for what in lights}) != lights:
            assert time.monotonic() < end, now
            time.sleep(0.05)

    def cable(self, is_in: bool) -> None:
        """Its data and its power, as `flipperemu usb` does it. The charger is only asked now and then, so whoever wants the
        device to know that it was out leaves it out for three seconds."""
        self.has_cable = is_in
        now = "on" if is_in else "off"
        answer = self.command(f"qom-set /machine/soc/usb attached {now}") + self.command(f"qom-set /machine/charger usb {now}")
        assert not answer.strip(), answer

    def card(self, is_in: bool) -> None:
        answer = self.command(f"qom-set /machine sd-card {'on' if is_in else 'off'}").strip()
        assert not answer, answer

    @contextmanager
    def somebody_has_the_card(self) -> Iterator[None]:
        """While a finger is on Up, which is for longer than anybody waits."""
        self.command("sendkey up 6000")
        self.until(lambda report: report.has_card == 1)
        yield
        assert self.report().has_card, "it took too long to answer"
        self.until(lambda report: report.has_card == 0)


class Port:
    """The serial port, open."""

    def __init__(self, device: Device):
        self.computer = Computer(device.port, patience=PATIENCE)
        self.computer.configure()
        self.device = device
        self.came = b""
        self.reads = list[int]()
        self.is_open(True)

    def is_open(self, is_open: bool) -> None:
        self.computer.tell(0x21, 0x22, 3 if is_open else 0, 0)

    def __enter__(self) -> "Port":
        return self

    def __exit__(self, *_: object) -> None:
        with suppress(OSError, Refused):
            self.is_open(False)
            time.sleep(0.2)
        self.computer.line.close()

    def write(self, data: bytes) -> None:
        for at in range(0, len(data), 64):
            self.computer.write(OUT, data[at : at + 64])

    def more(self) -> None:
        self.came += self.computer.read(BACK)

    def take(self, length: int) -> bytes:
        while len(self.came) < length:
            self.more()
        taken, self.came = self.came[:length], self.came[length:]
        return taken

    def until(self, end: bytes) -> str:
        while end not in self.came:
            self.more()
        taken, _, self.came = self.came.partition(end)
        return taken.decode()

    def greeting(self) -> str:
        return self.until(PROMPT)

    def answer(self) -> str:
        """All that a command says, without its line."""
        return self.until(PROMPT).partition("\r\n")[2].strip()

    def run(self, line: str) -> str:
        self.write(line.encode() + b"\r")
        return self.answer()

    def allow(self, kind: int, key: str = "ok", patience: float = PATIENCE) -> None:
        """The person answers what the display asks."""
        self.device.answers(kind, key, patience=patience)

    def facts(self, line: str) -> dict[str, str]:
        return dict(re.findall(r"^(\S+) *: (.*?)\r?$", self.run(line), re.M))


def port(device: Device) -> Port:
    opened = Port(device)
    greeting = opened.greeting()
    assert "Oxiflipper" in greeting, greeting
    return opened


# The old messages, as far as this needs them.


def number(value: int) -> bytes:
    found = bytearray()
    while value >= 0x80:
        found.append(value & 0x7F | 0x80)
        value >>= 7
    return bytes([*found, value])


def field(at: int, value: int | bytes | str) -> bytes:
    if isinstance(value, int):
        return number(at << 3) + number(value)
    data = value.encode() if isinstance(value, str) else value
    return number(at << 3 | 2) + number(len(data)) + data


Fields = dict[int, list[int | bytes]]


def cut_number(data: bytes) -> tuple[int, bytes]:
    """The one that the data starts with, and what comes after it."""
    value = 0
    for at, byte in enumerate(data):
        value |= (byte & 0x7F) << 7 * at
        if byte < 0x80:
            return value, data[at + 1 :]
    raise ValueError(data.hex())


def fields(data: bytes) -> Fields:
    found: Fields = {}
    while data:
        head, data = cut_number(data)
        value, data = cut_number(data)
        if head & 7:
            assert head & 7 == 2, data.hex()
            value, data = data[:value], data[value:]
        found.setdefault(head >> 3, []).append(value)
    return found


class Asked(NamedTuple):
    name: str
    text: str
    data: bytes


def asked() -> list[Asked]:
    """What a program sends, of all the messages there are."""
    lines = [line for line in MESSAGES.read_text().splitlines() if line and not line.startswith("#")]
    found = []
    for text, data in zip(lines[::2], lines[1::2], strict=True):
        content = re.search(r"([a-z0-9_]+) \{", text)
        assert content
        name = content.group(1)
        if name != "empty" and not re.search(r"_response$|^gui_screen_frame$|^desktop_status$", name):
            found.append(Asked(name, text, bytes.fromhex(data.removeprefix("= "))))
    return found


def statuses() -> dict[int, str]:
    """By their numbers, as the bytes in that file have them."""
    found = {0: "OK"}
    lines = MESSAGES.read_text().splitlines()
    for text, data in zip(lines, lines[1:]):
        if status := re.fullmatch(r"command_status: (\w+) empty \{\}", text):
            found[fields(cut_number(bytes.fromhex(data[2:]))[1]).get(2, [0])[0]] = status.group(1)
    return found


STATUS = statuses()
PING, INFO, POWER, SCREEN = 5, 32, 44, 22
"""The numbers of their contents."""


class Answer(NamedTuple):
    status: str
    contents: list[tuple[int, Fields]]

    def pairs(self) -> dict[str, str]:
        texts = [(content[1][0], content[2][0]) for _, content in self.contents if 2 in content]
        return {key.decode(): value.decode() for key, value in texts}


class Session:
    """What a program such as qFlipper does with an open port."""

    def __init__(self, port: Port):
        self.port = port
        self.device = port.device
        self.count = 1000
        self.pictures = list[Fields]()
        port.write(b"start_rpc_session\r")
        line = port.until(b"\n")
        assert line == "start_rpc_session\r", line

    def message(self) -> Fields:
        length = self.port.take(1)
        while length[-1] >= 0x80:
            length += self.port.take(1)
        return fields(self.port.take(cut_number(length)[0]))

    def answer(self, wanted: int) -> Answer:
        contents = []
        while True:
            said = self.message()
            (content,) = [(at, fields(value[0])) for at, value in said.items() if at > 3]
            if content[0] == SCREEN:
                self.pictures.append(content[1])
                continue
            assert said.get(1, [0])[0] == wanted, f"an answer to another message: {said}"
            contents.append(content)
            if not said.get(3, [0])[0]:
                return Answer(STATUS[said.get(2, [0])[0]], contents)

    def raw(self, data: bytes) -> Answer:
        """A message of the file, which has its own number or none."""
        self.port.write(data)
        return self.answer(fields(cut_number(data)[1]).get(1, [0])[0])

    def send(self, content: int, body: bytes = b"", has_more: bool = False, own: int | None = None) -> int:
        if own is None:
            self.count += 1
        command = own or self.count
        data = field(1, command) + (field(3, 1) if has_more else b"") + field(content, body)
        self.port.write(number(len(data)) + data)
        return command

    def ask(self, content: int, body: bytes = b"") -> Answer:
        return self.answer(self.send(content, body))

    def save(self, path: str, data: bytes) -> str:
        own = None
        for at in range(0, max(len(data), 1), 512):
            has_more = at + 512 < len(data)
            own = self.send(11, field(1, path) + field(2, field(4, data[at : at + 512])), has_more, own)
        assert own
        return self.answer(own).status

    def read(self, path: str) -> bytes:
        answer = self.ask(9, field(1, path))
        assert answer.status == "OK", answer
        return b"".join(fields(content[1][0]).get(4, [b""])[0] for _, content in answer.contents if 1 in content)

    def picture(self) -> Fields:
        while not self.pictures:
            said = self.message()
            assert SCREEN in said, said
            self.pictures.append(fields(said[SCREEN][0]))
        return self.pictures.pop(0)


def dots(picture: Fields) -> bytes:
    """As scripts/emulator/boot.py has them: row by row, 1 for a dark dot."""
    (data,) = picture[1]
    assert isinstance(data, bytes) and len(data) == WIDTH * HEIGHT // 8
    return bytes(data[y // 8 * WIDTH + x] >> y % 8 & 1 for y in range(HEIGHT) for x in range(WIDTH))


def run(
    steps: dict[str, Callable[[Device], None]],
    usage: str,
    options: dict[str, list[str]] | None = None,
    prepare: Callable[[str, Path], None] = lambda name, image: None,
) -> int:
    """Each step has a device of its own, with these options. `prepare` puts on its card what a step needs."""
    if len(sys.argv) < 3:
        print(usage, file=sys.stderr)
        return 2
    firmware, card = Path(sys.argv[1]), Path(sys.argv[2])
    held = True
    for name in sys.argv[3:] or steps:
        with tempfile.TemporaryDirectory(prefix="oxiflipper-") as folder:
            image = Path(folder) / "card.img"
            shutil.copyfile(card, image)
            prepare(name, image)
            device = Device(firmware, image, *(options or {}).get(name, []))
            try:
                device.start()
                steps[name](device)
                device.check()
                print(f"  ok  {name}", flush=True)
            except boot.Failure as failure:
                print(f"  BAD {name}: {failure}", flush=True)
                if failure.code != boot.CRASHED:
                    return failure.code
                held = False
                device.log()
                device.tell_fault()
            except Exception:
                held = False
                print(f"  BAD {name}\n{traceback.format_exc()}", flush=True)
                try:
                    device.log()
                    device.check()
                    print(f"     {device.report()}", flush=True)
                except boot.Failure as failure:
                    print(f"     {failure}", flush=True)
                    device.tell_fault()
            finally:
                device.close()
    return 0 if held else 1
