# SPDX-License-Identifier: GPL-3.0-only
"""Runs a program that tests a part of the firmware by itself, and reads what it found out of its memory.

The emulator counts instructions here, 16 ns for each, so what a program finds does not depend on how busy this computer
is. Only a program that somebody outside talks to runs by the clock on the wall."""

import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from contextlib import suppress
from pathlib import Path

RAM, RAM_SIZE = 0x2000_0000, 192 * 1024
PATIENCE = 60
"""For how many seconds here a program may find nothing new."""
COUNTED = "--", "-icount", "shift=4,sleep=off"


class NoEmulator(Exception):
    pass


class Trial:
    """A program that runs, for as long as this is open. `emulator` is a folder that scripts/emulator/setup.sh made."""

    def __init__(self, firmware: Path, emulator: Path, *options: str):
        sys.path.insert(0, str(emulator / "scripts"))
        # Short, because the path of a socket has at most 107 bytes.
        name = f"trial-{os.getpid()}"
        self.emulator = emulator
        self.device = emulator / "devices" / name
        shutil.rmtree(self.device, ignore_errors=True)
        self.scratch = tempfile.TemporaryDirectory(prefix="trial-")
        self.said = Path(self.scratch.name) / "said"
        self.monitor = None
        call = [sys.executable, str(emulator / "flipperemu"), "--device", name, "run", "--firmware", str(firmware)]
        call += ["--headless", "--audio", "none", "--no-sd", *(options or COUNTED)]
        with self.said.open("wb") as output:
            self.process = subprocess.Popen(
                call, stdin=subprocess.DEVNULL, stdout=output, stderr=output, start_new_session=True
            )

    def __enter__(self) -> "Trial":
        return self

    def __exit__(self, *_) -> None:
        if self.monitor:
            self.monitor.close()
        # An emulator that hangs does not end when it is asked to.
        with suppress(ProcessLookupError):
            os.killpg(self.process.pid, signal.SIGKILL)
        self.process.wait()
        shutil.rmtree(self.device, ignore_errors=True)
        self.scratch.cleanup()

    def after(self, mark: bytes) -> bytes | None:
        """What is in memory behind this mark, or nothing while it is not there."""
        found = self.find(mark)
        return found and found[1]

    def find(self, mark: bytes) -> tuple[int, bytes] | None:
        """The same, with its address before it."""
        memory = Path(self.scratch.name) / "ram"
        if self._try(f'pmemsave {RAM} {RAM_SIZE} "{memory}"') is None:
            return None
        ram = memory.read_bytes()
        # Linux writes a file that is replaced to the disk at once, and the emulator would stand still for as long.
        memory.unlink()
        at = ram.find(mark)
        end = at + len(mark)
        return (RAM + end, ram[end:]) if at >= 0 else None

    def fault(self) -> str:
        """What stopped the chip, or nothing. A panic is one too."""
        return json.loads(self.ask("qom-get /machine/soc/armv7m/nvic last-fault"))

    def ask(self, line: str) -> str:
        """The emulator itself."""
        until = time.monotonic() + PATIENCE
        while time.monotonic() < until:
            answer = self._try(line)
            if answer is not None:
                return answer
            time.sleep(0.2)
        raise NoEmulator(f"{self.emulator} did not answer.")

    def _try(self, line: str) -> str | None:
        """Nothing when it is not there yet, or when this computer was so busy that the answer came too late."""
        from fe_monitor import Monitor

        if self.process.poll() is not None:
            raise NoEmulator(f"{self.emulator} did not run it.\n{self.said.read_text(errors='replace')}")
        try:
            self.monitor = self.monitor or Monitor(str(self.device / "monitor.sock"))
            return self.monitor.cmd(line)
        except OSError:
            # A late answer would be taken for that of the next question.
            if self.monitor:
                self.monitor.close()
            self.monitor = None
            return None
