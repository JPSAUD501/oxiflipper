#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/console_test.rs in the emulator with a card, and plays the computer at the other end of its
cable: a person who types commands, and a program that sends every old message in crates/protocol/tests/old_messages.txt.

    OXIFLIPPER_LARGE_EXAMPLE=1 cargo firmware --example console_test
    run.py [--package FOLDER] target/thumbv7em-none-eabihf/release/examples/console_test CARD [STEP...]

CARD is an image with a FAT file system and nothing on it, and stays as it is. Without steps it does all.
--package is what `cargo bundle` made. Then `updates` also has it installed, until the device starts again for the updater.
That needs mtools, and it does not hold yet: the example stops after the yes, and nobody knows why.
It ends with 0 when every answer was right, 1 when one was not, and with the other codes of scripts/emulator/boot.py,
which it uses. OXIFLIPPER_EMULATOR says which emulator.
"""

import gzip
import hashlib
import io
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tarfile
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
from computer import Computer, Refused  # noqa: E402

sys.path.insert(0, str(boot.EMULATOR / "scripts"))
import fe_ble  # noqa: E402

MARK = b"oxi console tes1"
MESSAGES = ROOT / "crates/protocol/tests/old_messages.txt"
OUT, BACK = 1, 2
PROMPT = b">: "
PATIENCE = 30  # seconds
WIDTH, HEIGHT = 128, 64
REFUSED_FOR = 11  # seconds after Back, with one more for a busy computer


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    size: int
    question: int
    acting: int
    presses: int
    has_card: int


class Device(boot.Flipper):
    def __init__(self, firmware: Path, card: Path, *options: str):
        with socket.create_server(("127.0.0.1", 0)) as free:
            self.port = free.getsockname()[1]
        super().__init__(firmware, card, ["--usbip", str(self.port), *options], PATIENCE)

    def report(self) -> Report:
        ram = self.ram()
        at = ram.find(MARK)
        assert at >= 0, "the firmware is not the one of the test"
        return Report(*struct.unpack_from("<5I", ram, at + len(MARK)))

    def until(self, is_right: Callable[[Report], bool], patience: float = PATIENCE) -> Report:
        end = time.monotonic() + patience
        while not is_right(report := self.report()):
            self.check()
            assert time.monotonic() < end, f"it never came: {report}"
            time.sleep(0.05)
        return report

    def cable(self, is_in: bool) -> None:
        """Its data and its power, as `flipperemu usb` does it."""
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
        self.device.until(lambda report: report.question == kind, patience)
        self.device.press(key, 100)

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


# What is tried. Each has a device that was just turned on, and the cable in.


def commands(device: Device) -> None:
    """What a person can type about the device, and what it does."""
    with port(device) as cable:
        facts = cable.facts("device_info")
        assert facts["hardware_model"] == "Flipper Zero" and facts["firmware_origin_fork"] == "Oxiflipper", facts
        assert facts["hardware_uid"] and facts["hardware_name"], facts
        device.set("gauge", "soc", "41")
        end = time.monotonic() + PATIENCE
        while (power := cable.facts("info power"))["charge.level"] != "41":
            assert time.monotonic() < end, f"it does not see its battery: {power}"
            time.sleep(0.5)
        assert int(power["battery.voltage"]) > 3000, power
        assert cable.facts("info power_debug"), "nothing about the charger"
        assert re.fullmatch(r"\d+h\d+m\d+s", cable.run("uptime").removeprefix("Uptime: ")), "uptime"
        assert re.search(r"Total heap size: \d+", cable.run("free")), "free"

        cable.write(b"date 2031-02-03 04:05:06 1\r")
        cable.allow(1)
        assert "2031-02-03 04:05:0" in (said := cable.answer()), said
        assert "2031-02-03 04:05:" in (said := cable.run("date")), said
        # Once is enough for as long as the cable is in.
        assert cable.run("led r 255") == cable.run("led bl 0") == cable.run("vibro 1") == ""
        lights = [device.command(f"qom-get /machine/led {what}").strip() for what in ("led", "backlight")]
        assert lights == ['"ff0000"', "0"], lights
        assert cable.run("vibro 0") == ""
        # Upstream has it for who tests too.
        cable.run("sysctl debug 1")
        assert cable.run("power 3v3 0") == cable.run("power 3v3 1") == ""

        before = device.report().presses
        assert cable.run("input send left short") == ""
        device.until(lambda report: report.presses == before + 1)
        cable.write(b"log info\r")
        cable.until(b"\r\n")
        device.press("right", 100)
        cable.until(b"Right went down")
        cable.write(b"\x03")
        cable.until(PROMPT)
        cable.write(b"input dump\r")
        cable.until(b"\r\n")
        device.press("right", 100)
        said = [cable.until(b"\r\n") for _ in range(4)]
        assert [line for line in said if "right" in line.lower()], said
        cable.write(b"\x03")
        cable.until(PROMPT)


def files(device: Device) -> None:
    """A person and a script with the files of the card."""
    with port(device) as cable:
        cable.write(b"storage mkdir /ext/typed\r")
        cable.allow(1)
        assert cable.answer() == "", "a folder"
        cable.write(b"storage write_chunk /ext/typed/a.txt 200\r")
        cable.until(b"Ready\r\n")
        cable.write(bytes(range(200)))
        cable.until(PROMPT)
        assert cable.run("storage md5 /ext/typed/a.txt") == hashlib.md5(bytes(range(200))).hexdigest()
        assert "a.txt 200b" in (said := cable.run("storage list /ext/typed")), said
        with device.somebody_has_the_card():
            began = time.monotonic()
            said = cable.run("storage stat /ext/typed/a.txt")
            assert "file is already open" in said, said
            assert time.monotonic() - began > 1, "it did not wait at all"
        assert "200b" in (said := cable.run("storage stat /ext/typed/a.txt")), said
        device.card(False)
        time.sleep(1)
        said = cable.run("storage stat /ext/typed/a.txt")
        assert "not ready" in said, said
        device.card(True)
        time.sleep(1)
        assert "200b" in (said := cable.run("storage stat /ext/typed/a.txt")), said


def person(device: Device) -> None:
    """They say no, they press Back, and another program has to be asked about again."""
    with port(device) as cable:
        cable.write(b"led g 9\r")
        cable.allow(1, "back")
        assert "not allowed on the Flipper" in (said := cable.answer()), said
        assert device.report().question == 0
    device.cable(False)
    time.sleep(3)
    device.cable(True)
    with port(device) as cable:
        cable.write(b"storage write /ext/half.txt\r")
        cable.allow(1)
        device.until(lambda report: report.acting == 2)
        cable.write(b"some of it")
        device.press("back", 100)
        said = cable.answer()
        assert "Back" in said, said
        device.until(lambda report: report.acting == 0)
        assert "Back" in (said := cable.run("led g 9")), "it went on at once"
        assert "hardware_model" in cable.run("device_info"), "it may still read"
        # A session of a program that never says what it is, which the person allowed on this cable, is not asked again.
        cable.write(b"led g 9")
    with port(device) as cable:
        assert cable.run("uptime")


ANSWERS = {
    "system_ping_request": "OK",
    "system_device_info_request": "OK",
    "system_power_info_request": "OK",
    "system_get_datetime_request": "OK",
    "system_set_datetime_request": "OK",
    "system_play_audiovisual_alert_request": "OK",
    "system_protobuf_version_request": "OK",
    "property_get_request": "OK",
    "gui_start_screen_stream_request": "OK",
    "gui_stop_screen_stream_request": "OK",
    "gui_send_input_event_request": "OK",
    "gui_send_ascii_event_request": "OK",
    "storage_list_request": "OK",
    "storage_read_request": "OK",
    "storage_write_request": "OK",
    "storage_delete_request": "OK",
    "storage_mkdir_request": "OK",
    "storage_md5sum_request": "OK",
    "storage_stat_request": "OK",
    "storage_info_request": "OK",
    "storage_rename_request": "OK",
    "storage_timestamp_request": "OK",
    # It is carried out, but there is no such archive.
    "storage_tar_extract_request": "ERROR_STORAGE_INVALID_PARAMETER",
    # The error of upstream for a device that is not locked.
    "desktop_is_locked_request": "ERROR",
    "desktop_status_subscribe_request": "OK",
    "desktop_status_unsubscribe_request": "OK",
}
"""To what this firmware does. To the others it says that it does not have them, and the session goes on."""


def messages(device: Device) -> None:
    """Every message that a program can send, one after the other in one session."""
    with port(device) as cable:
        session = Session(cable)
        # What the messages are about.
        first = session.send(13, field(1, "/ext/infrared"))
        cable.allow(2)
        assert session.answer(first).status == "OK", "a folder"
        for folder in ("subghz", "nfc", "update", "old", "apps"):
            assert session.ask(13, field(1, f"/ext/{folder}")).status == "OK", folder
        card = b"Filetype: Flipper NFC device\n" * 100
        for path in ("nfc/card.nfc", "update/f7.tar", "subghz/gate.sub", "old/one", "a"):
            assert session.save(f"/ext/{path}", card) == "OK", path

        wrong = []
        for name, text, data in asked():
            if name in ("stop_session", "system_reboot_request") and "UPDATE" not in text:
                continue
            if name == "storage_write_request":
                session.port.write(data)
                answer = session.answer(session.send(11, field(1, "/ext/infrared/tv.ir") + field(2, field(4, "end")), own=5))
            else:
                answer = session.raw(data)
            wanted = ANSWERS.get(name, "ERROR_NOT_IMPLEMENTED")
            if answer.status != wanted:
                wrong.append(f"{text}: {answer.status} and not {wanted}")
        assert not wrong, "\n".join(wrong)
        assert session.read("/ext/infrared/tv.ir") == b"Filetype: IR signals file\nend"
        assert session.read("/ext/b") == card, "it has another name"
        device.until(lambda report: report.acting > 0)

        # It is over when the program says so, and the port has the command line again.
        cable.write(asked_for("stop_session"))
        session.answer(11)
        cable.until(PROMPT)
        assert "hardware_model" in cable.run("device_info")


def asked_for(name: str) -> bytes:
    return next(asked.data for asked in asked() if asked.name == name)


def program(device: Device) -> None:
    """What qFlipper and the phone app do: they show the display, press keys, and move files."""
    with port(device) as cable:
        session = Session(cable)
        assert session.raw(asked_for("system_ping_request")).contents[0][1][1] == [b"\0\xffping"]
        info = session.ask(INFO).pairs()
        assert info["hardware_model"] == "Flipper Zero" and "oxiflipper_protocol" in info, info
        assert session.ask(POWER).pairs()["charge_level"], "no battery"
        assert device.report().question == 0, "that needs no answer"

        first = session.send(20)
        cable.allow(2)
        assert session.answer(first).status == "OK"
        while dots(session.picture()) != device.screen():
            pass
        before = device.report().presses
        for kind in (0, 2, 1):  # Down, a short touch, and up again.
            assert session.ask(23, field(1, 2) + field(2, kind)).status == "OK"
        device.until(lambda report: report.presses == before + 1)
        seen = [dots(session.picture()) for _ in range(2)]
        assert sum(seen[0]) != sum(seen[1]), "the key does not go down there"
        assert session.ask(21).status == "OK"

        data = os.urandom(20_000)
        assert session.save("/ext/moved.bin", data) == "OK"
        back = session.read("/ext/moved.bin")
        assert back == data, f"{len(back)} bytes came back, and other ones"
        assert session.ask(14, field(1, "/ext/moved.bin")).contents[0][1][1] == [hashlib.md5(data).hexdigest().encode()]
        with device.somebody_has_the_card():
            assert (status := session.ask(24, field(1, "/ext/moved.bin")).status) == "ERROR_STORAGE_ALREADY_OPEN", status
        assert session.ask(24, field(1, "/ext/moved.bin")).status == "OK"
        device.card(False)
        time.sleep(1)
        assert (status := session.ask(24, field(1, "/ext/moved.bin")).status) == "ERROR_STORAGE_NOT_READY", status
        device.card(True)
        time.sleep(1)
        assert (status := session.ask(24, field(1, "/ext/moved.bin")).status) == "OK", status

        # It leaves in the middle of a file, with a key down.
        session.send(11, field(1, "/ext/moved.bin") + field(2, field(4, bytes(512))), True)
        session.send(23, field(1, 3) + field(2, 0))
        time.sleep(0.5)
    with port(device) as cable:
        session = Session(cable)
        assert session.read("/ext/moved.bin") == data, "half of a file took its place"
        names = [fields(entry)[2][0] for _, content in session.ask(7, field(1, "/ext")).contents for entry in content[1]]
        assert b"moved.bin" in names and not [name for name in names if name.startswith(b".oxi")], names
        end = time.monotonic() + PATIENCE
        while sum(device.screen()[20 * WIDTH : 36 * WIDTH]) > 6 * 60:
            assert time.monotonic() < end, "a key stayed down"


def pulled_cable(device: Device) -> None:
    """In the middle of what a program sends, and then another one can be at the other end."""
    with port(device) as cable:
        session = Session(cable)
        first = session.send(13, field(1, "/ext/pulled"))
        cable.allow(2)
        assert session.answer(first).status == "OK"
        session.send(11, field(1, "/ext/pulled/a") + field(2, field(4, bytes(512))), True)
        device.cable(False)
    time.sleep(3)
    device.cable(True)
    with port(device) as cable:
        session = Session(cable)
        assert device.report().question == 0
        first = session.send(24, field(1, "/ext/pulled/a"))
        cable.allow(2)
        assert (status := session.answer(first).status) == "ERROR_STORAGE_NOT_EXIST", status


def restart(device: Device) -> None:
    with port(device) as cable:
        session = Session(cable)
        first = session.send(13, field(1, "/ext/last"))
        cable.allow(2)
        assert session.answer(first).status == "OK"
        device.until(lambda report: report.acting > 0)
        session.send(31)
        device.until(lambda report: report.acting == 0 and report.presses == 0)
    with port(device) as cable:
        cable.write(b"storage stat /ext/last\r")
        cable.allow(1)
        assert "Directory" in (said := cable.answer()), said
        device.press("right", 100)
        # A script that does not wait for an answer.
        cable.write(b"power reboot\r")
    device.until(lambda report: report.presses == 0)


Entries = dict[str, bytes | None]


def packed(entries: Entries) -> bytes:
    """An archive as programs send them. A folder has no bytes."""
    room = io.BytesIO()
    with tarfile.open(fileobj=room, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name, data in entries.items():
            entry = tarfile.TarInfo(name)
            entry.type = tarfile.DIRTYPE if data is None else tarfile.REGTYPE
            entry.size = len(data or b"")
            archive.addfile(entry, io.BytesIO(data or b""))
    return room.getvalue()


def letters_only(data: bytes) -> bytes:
    """A heatshrink stream that repeats nothing, with the head that Momentum's packages have."""
    bits = "".join(f"1{byte:08b}" for byte in data)
    bits += "0" * (-len(bits) % 8)
    return struct.pack("<IBBB", 0x53445348, 1, 13, 6) + int(bits, 2).to_bytes(len(bits) // 8, "big")


def archives(device: Device) -> None:
    """A program sends one and has it unpacked, as the phone app does with what it installs."""
    entries: Entries = {
        "apps": None,
        "apps/long.bin": os.urandom(3000) + bytes(5000),
        "apps/deep/er/empty": b"",
        "small.txt": b"small",
    }
    plain = packed(entries)
    with port(device) as cable:
        session = Session(cable)

        def unpack(archive: str, folder: str) -> str:
            return session.ask(71, field(1, f"/ext/{archive}") + field(2, f"/ext/{folder}")).status

        first = session.send(13, field(1, "/ext/in"))
        cable.allow(2)
        assert session.answer(first).status == "OK"
        for kind, data in (("tar", plain), ("tar.gz", gzip.compress(plain)), ("ths", letters_only(plain))):
            assert session.save(f"/ext/in/a.{kind}", data) == "OK", kind
            assert (status := unpack(f"in/a.{kind}", f"out {kind}")) == "OK", (kind, status)
            for name, wanted in entries.items():
                assert wanted is None or session.read(f"/ext/out {kind}/{name}") == wanted, (kind, name)

        assert session.save("/ext/in/no.tar", b"no archive" * 200) == "OK"
        assert (status := unpack("in/no.tar", "no")) != "OK", status
        assert (status := unpack("in/none.tar", "no")) == "ERROR_STORAGE_INVALID_PARAMETER", status
        # One that leads out of its folder, and one with letters that no other program could ask for.
        for name in ("../../led.txt", "a/../../led.txt", "caf\u00e9.txt"):
            assert session.save("/ext/in/bad.tar", packed({name: b"bad"})) == "OK"
            assert (status := unpack("in/bad.tar", "bad")) != "OK", (name, status)
            for path in ("/ext/led.txt", "/ext/bad/led.txt", "/led.txt"):
                assert session.ask(24, field(1, path)).status != "OK", (name, path)

        # The cable goes out while the files come.
        many: Entries = {f"{at}.bin": os.urandom(40_000) for at in range(6)}
        assert session.save("/ext/in/many.tar", packed(many)) == "OK"
        session.send(71, field(1, "/ext/in/many.tar") + field(2, "/ext/many"))
        time.sleep(0.7)
        device.cable(False)
    time.sleep(3)
    device.cable(True)
    with port(device) as cable:
        session = Session(cable)
        first = session.send(13, field(1, "/ext/after"))
        cable.allow(2)
        assert session.answer(first).status == "OK"
        found = [fields(entry) for _, content in session.ask(7, field(1, "/ext/many")).contents for entry in content.get(1, [])]
        names = {name.decode() for entry in found for name in entry[2]}
        assert len(names) < len(many), f"it had ended before: {names}"
        for name in names:
            assert session.read(f"/ext/many/{name}") == many.get(name), f"{name} is not whole"
        assert session.ask(71, field(1, "/ext/in/many.tar") + field(2, "/ext/many")).status == "OK", "nor again"
        assert session.read("/ext/many/5.bin") == many["5.bin"]


def radio(device: Device) -> None:
    """`bt`, on a device whose radio stack can test. A phone finds the device again after each way that a test ends."""
    link = device.folder / "ble.sock"
    with port(device) as cable, fe_ble.Central(link, timeout=PATIENCE) as phone:
        assert phone.advertising()["name"] == "Oxi"
        assert re.search(r"Ret: 0, HCI_Version: \d+", said := cable.run("bt hci_info")), said
        assert "hci_info" in (said := cable.run("bt")) and "tx_carrier" not in said, said
        assert "Usage" in (said := cable.run("bt tx_carrier 3 0")), said
        cable.write(b"sysctl debug 1\r")
        cable.allow(1)
        cable.answer()
        assert "tx_carrier" in (said := cable.run("bt")), said

        def is_found() -> None:
            phone.pump(0.2)
            assert phone.advertising()["name"] == "Oxi"

        def begin(line: str) -> str:
            cable.write(f"bt {line}\r".encode())
            said = cable.until(b"Press CTRL+C to stop\r\n")
            end = time.monotonic() + PATIENCE
            while phone.adv or phone.connected:
                phone.pump(0.2)
                assert time.monotonic() < end, "a phone still finds it"
            return said

        phone.connect()
        assert "Receiving carrier at 5 channel" in (said := begin("rx_carrier 5")), said
        cable.until(b"RSSI: ")
        cable.write(b"\x03")
        cable.until(PROMPT)
        is_found()

        assert "Transmitting carrier at 7 channel at 0 dB power" in (said := begin("tx_carrier 7 0")), said
        device.until(lambda report: report.acting == 2)
        device.press("back", 100)
        assert "Back" in (said := cable.until(PROMPT)), said
        device.until(lambda report: report.acting == 0)
        is_found()
        assert "Back" in (said := cable.run("bt tx_carrier 7 0")), f"it went on at once: {said}"
        time.sleep(REFUSED_FOR)

        begin("rx_packet 1 1")
        cable.write(b"\x03")
        assert re.search(r"Received \d+ packets", said := cable.until(PROMPT)), said
        is_found()

        begin("tx_packet 1 0 1")
        device.cable(False)
        is_found()


def updates(device: Device) -> None:
    """The copy of the settings, and a package that only the person can have installed."""
    with port(device) as cable:

        def write(path: str, data: bytes) -> None:
            cable.write(f"storage write_chunk {path} {len(data)}\r".encode())
            if not cable.device.report().acting:
                cable.device.until(lambda report: report.question == 1 or report.acting > 0)
                if cable.device.report().question:
                    cable.allow(1)
            cable.until(b"Ready\r\n")
            cable.write(data)
            cable.until(PROMPT)

        def digest(path: str) -> str:
            return cable.run(f"storage md5 {path}")

        cable.write(b"storage mkdir /ext/kept\r")
        cable.allow(1)
        cable.answer()
        write("/int/own.settings", b"as it was" * 20)
        before = digest("/int/own.settings")
        assert "Result: OK" in (said := cable.run("update backup /ext/kept/a.tar")), said
        cable.run("storage remove /int/own.settings")
        write("/int/own.settings", b"another")
        assert digest("/int/own.settings") != before
        assert "Result: FAIL" in (said := cable.run("update restore /ext/kept/none.tar")), said
        assert "Result: OK" in (said := cable.run("update restore /ext/kept/a.tar")), said
        assert digest("/int/own.settings") == before, "it is not what it was"
        assert "Result: FAIL" in (said := cable.run("update backup /ext/none/a.tar")), said
        assert ".new" not in (said := cable.run("storage list /ext/kept")), said

        said = cable.run("update install /ext/kept/update.fuf")
        assert "Error: " in said and device.report().question == 0, said
        if not PACKAGE:
            return
        install = b"update install /ext/update/new/update.fuf\r"
        cable.write(install)
        # It is trusted by now for all other things, and still they are asked.
        cable.allow(3, "back", patience=300)
        assert "Not allowed on the Flipper" in (said := cable.answer()), said
        cable.write(install)
        device.until(lambda report: report.question == 3, 300)
        cable.write(b"\x03")
        cable.until(PROMPT)
        device.until(lambda report: report.question == 0)
        cable.write(install)
        cable.allow(3, patience=300)
        cable.until(b"Restarting to apply update")
        # Whoever leaves before the device goes does not want it any more.
        time.sleep(3)
    device.until(lambda report: report.presses == 0, 60)


STEPS: dict[str, Callable[[Device], None]] = {
    step.__name__: step
    for step in (commands, files, person, messages, program, pulled_cable, restart, archives, radio, updates)
}
OPTIONS = {"radio": ["--radio-stack", "full"]}
"""Of `flipperemu run`, for a step that needs another device."""
PACKAGE: Path | None = None


def main() -> int:
    global PACKAGE
    given = sys.argv[1:]
    if given[:1] == ["--package"] and len(given) > 1:
        PACKAGE, given = Path(given[1]), given[2:]
    if len(given) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    firmware, card = Path(given[0]), Path(given[1])
    held = True
    for name in given[2:] or STEPS:
        with tempfile.TemporaryDirectory(prefix="oxiflipper-") as folder:
            image = Path(folder) / "card.img"
            shutil.copyfile(card, image)
            if name == "updates" and PACKAGE:
                subprocess.run(["mmd", "-i", image, "::update"], check=True)
                subprocess.run(["mcopy", "-s", "-i", image, PACKAGE, "::update/new"], check=True)
            device = Device(firmware, image, *OPTIONS.get(name, []))
            try:
                device.start()
                STEPS[name](device)
                device.check()
                print(f"  ok  {name}", flush=True)
            except boot.Failure as failure:
                print(f"  BAD {name}: {failure}", flush=True)
                if failure.code != boot.CRASHED:
                    return failure.code
                held = False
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


if __name__ == "__main__":
    sys.exit(main())
