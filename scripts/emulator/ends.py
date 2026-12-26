# SPDX-License-Identifier: GPL-3.0-only
"""Starts an emulator that ends with the script that started it, however that one ends."""

import ctypes
import signal
import subprocess
import sys
from pathlib import Path
from typing import NoReturn

LIBC = ctypes.CDLL(None)
PR_SET_PDEATHSIG = 1


def _hear_of_the_end() -> None:
    # A script that is killed cleans up nothing. The launcher passes this one on to the emulator.
    if sys.platform == "linux":
        LIBC.prctl(PR_SET_PDEATHSIG, signal.SIGTERM)


def _stop(number: int, _: object) -> NoReturn:
    signal.signal(number, signal.SIG_IGN)  # `timeout` sends it twice, and the second would cut the end short.
    sys.exit(128 + number)


def launch(call: list[str], said: Path) -> subprocess.Popen[bytes]:
    """In a session of its own, with what it says in `said`. From here on, a script that is asked to stop leaves through
    its `with` and `finally`, where it ends the emulator."""
    for number in (signal.SIGTERM, signal.SIGHUP):
        if signal.getsignal(number) != signal.SIG_IGN:  # `nohup` asks to outlive the terminal.
            signal.signal(number, _stop)
    with said.open("wb") as output:
        return subprocess.Popen(
            call,
            stdin=subprocess.DEVNULL,
            stdout=output,
            stderr=output,
            start_new_session=True,
            preexec_fn=_hear_of_the_end,
        )
