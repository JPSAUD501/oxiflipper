# SPDX-License-Identifier: GPL-3.0-only
"""The keys of an emulated device, each down until somebody lets go of it.

The monitor presses a key for a time instead, and puts one after the other. Where the time is that of the wall, a busy
computer lets such a key come and go before the firmware has looked once.
"""

import json
import socket
import tempfile
from pathlib import Path

from trial import NoEmulator

KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "ok": "ret", "back": "backspace"}
"""What the emulator calls each."""


class Fingers:
    """`parts` are for the QEMU that has the keys, and `patience` is for how many seconds it may not answer."""

    def __init__(self, patience: float):
        self.patience = patience
        self.folder = tempfile.TemporaryDirectory(prefix="keys-")
        self.place = Path(self.folder.name) / "keys"
        self.parts = "-qmp", f"unix:{self.place},server=on,wait=off"
        self.line: socket.socket | None = None

    def close(self) -> None:
        if self.line:
            self.line.close()
        self.folder.cleanup()

    def put(self, key: str, is_down: bool) -> None:
        """Once the emulator is there."""
        if not self.line:
            self.line = socket.socket(socket.AF_UNIX)
            self.line.settimeout(self.patience)
            self.line.connect(str(self.place))
            self.line.recv(4096)
            self._tell(self.line, "qmp_capabilities")
        event = {"down": is_down, "key": {"type": "qcode", "data": KEYS[key]}}
        self._tell(self.line, "input-send-event", events=[{"type": "key", "data": event}])

    @staticmethod
    def _tell(line: socket.socket, what: str, **given: object) -> None:
        line.sendall(json.dumps({"execute": what, "arguments": given}).encode() + b"\n")
        answer = b""
        # What it tells by itself comes between.
        while not any(said.startswith((b'{"return"', b'{"error"')) for said in answer.splitlines()):
            if not (more := line.recv(4096)):
                raise NoEmulator("the emulator is gone")
            answer += more
        if b'"error"' in answer:
            raise NoEmulator(answer.decode())
