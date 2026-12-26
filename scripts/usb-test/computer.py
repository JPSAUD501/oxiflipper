#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""The computer at the other end of the cable of an emulated Flipper.

    computer.py PORT      what a computer reads when the cable goes in, as crates/usb/tests/upstream has it

PORT is the one that the emulator got as `run --usbip PORT`. scripts/usb-test/run.py uses the rest.
"""

import os
import struct
import sys
import time
from pathlib import Path

CACHE = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
EMULATOR = Path(os.environ.get("OXIFLIPPER_EMULATOR") or CACHE / "oxiflipper/emulator").absolute()
sys.path.insert(0, str(EMULATOR / "scripts"))
import fe_usbip  # noqa: E402

DEVICE, CONFIGURATION, STRING, HID, REPORT = 1, 2, 3, 0x21, 0x22
ENGLISH = 0x0409


class Refused(Exception):
    pass


class Computer:
    """Asks what a kernel asks, one request at a time or several that wait."""

    def __init__(self, port: int, patience: float = 10):
        end = time.monotonic() + patience
        while True:
            try:
                self.line = fe_usbip.UsbipClient(port=port, timeout=20)
                break
            except OSError:
                if time.monotonic() > end:
                    raise
                time.sleep(0.05)
        self.answers = dict[int, tuple[int, bytes]]()

    def __enter__(self) -> "Computer":
        return self

    def __exit__(self, *_: object) -> None:
        self.line.close()

    def wait(self, request: int) -> bytes:
        while request not in self.answers:
            _, sequence, status, data, _ = self.line.receive()
            self.answers[sequence] = (status, data)
        status, data = self.answers.pop(request)
        if status:
            raise Refused(f"status {status}")
        return data

    def ask(self, kind: int, request: int, value: int, index: int, length: int) -> bytes:
        setup = struct.pack("<BBHHH", kind, request, value, index, length)
        return self.wait(self.line.submit_in(0, length, setup=setup))

    def tell(self, kind: int, request: int, value: int, index: int, data: bytes = b"") -> None:
        setup = struct.pack("<BBHHH", kind, request, value, index, len(data))
        self.wait(self.line.submit(0, False, data=data, setup=setup))

    def start_read(self, endpoint: int, length: int = 64) -> int:
        return self.line.submit_in(endpoint & 0xF, length)

    def read(self, endpoint: int, length: int = 64) -> bytes:
        return self.wait(self.start_read(endpoint, length))

    def write(self, endpoint: int, data: bytes) -> None:
        self.wait(self.line.submit(endpoint, False, data=data))

    def descriptor(self, kind: int, number: int = 0, index: int = 0, length: int = 255) -> bytes:
        return self.ask(0x81 if kind >= HID else 0x80, 6, kind << 8 | number, index, length)

    def configure(self) -> None:
        self.tell(0x00, 9, 1, 0)

    def describe(self) -> dict[str, bytes]:
        """All that says what the device is, under the names of the files in crates/usb/tests/upstream."""
        device = self.descriptor(DEVICE, length=18)
        head = self.descriptor(CONFIGURATION, length=9)
        whole = self.descriptor(CONFIGURATION, length=struct.unpack_from("<H", head, 2)[0])
        found = {"device": device, "configuration": whole, "languages": self.descriptor(STRING)}
        for name, index in zip(("manufacturer", "product", "serial"), device[14:17]):
            if index:
                found[name] = self.descriptor(STRING, index, ENGLISH)
        self.configure()
        at = interface = 0
        while at < len(whole):
            length, kind = whole[at : at + 2]
            if kind == 4:
                interface = whole[at + 2]
            # A card reader has one of the same kind, and it is longer.
            elif kind == HID and length == 9:
                size = struct.unpack_from("<H", whole, at + 7)[0]
                found["report map"] = self.descriptor(REPORT, 0, interface, size)
            at += length
        return found


def text(found: dict[str, bytes]) -> str:
    return "".join(f"{name}: {data.hex()}\n" for name, data in found.items())


if __name__ == "__main__":
    with Computer(int(sys.argv[1])) as computer:
        print(text(computer.describe()), end="")
