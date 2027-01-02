#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/link_test.rs in the emulator with a card, and uses it with the real `oxi`, as an agent on the
computer at the other end of the cable does.

    cargo build -p oxiflipper-oxi
    OXIFLIPPER_LARGE_EXAMPLE=1 cargo firmware --example link_test
    run.py target/thumbv7em-none-eabihf/release/examples/link_test CARD [STEP...]

CARD is an image with a FAT file system and nothing on it, and stays as it is. Without steps it does all.
The example is larger than the flash, so it is for the emulator alone.

It ends with 0 when all of it was right, 1 when something was not, and with the other codes of scripts/emulator/boot.py,
which it uses. OXIFLIPPER_EMULATOR says which emulator, and OXI which program instead of target/debug/oxi.

No kernel has the emulated cable, so there is no port in /dev. A bridge here opens it as `oxi` does and gives it a socket.
How `oxi` finds a port and opens it is not tried here.
"""

import json
import os
import select
import socket
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable, Iterator
from contextlib import contextmanager, suppress
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "console-test"))
from flipper import (  # noqa: E402
    BACK,
    OUT,
    PATIENCE,
    ROOT,
    Device,
    Port,
    Refused,
    Session,
    port,
    run,
)

OXI = Path(os.environ.get("OXI") or ROOT / "target/debug/oxi")
NAME = "Trial agent"
WORKED, NOT_LET_IN, STOPPED = 0, 4, 5
"""How `oxi` ends."""
KEPT_OUT = 10
"""The seconds after Back in which the program gets nothing."""
FACTORY_RESET = 34
"""The number of that old message."""


class Bridge:
    """Carries the bytes between the cable and whoever connects here, one after the other."""

    def __init__(self, device: Device):
        self.device = device
        self.server = socket.create_server(("127.0.0.1", 0))
        self.address = f"sim:{self.server.getsockname()[1]}"
        self.is_over = False
        self.is_deaf = False
        self.problem = ""
        self.thread = threading.Thread(target=self.serve, daemon=True)
        self.thread.start()

    def serve(self) -> None:
        self.server.settimeout(0.1)
        while not self.is_over:
            with suppress(TimeoutError):
                line, _ = self.server.accept()
                with line:
                    if not self.device.has_cable:
                        continue
                    try:
                        self.carry(line)
                    except (OSError, Refused) as problem:
                        # The cable is out, or the program is gone. An exception has the port in it, and nobody else would
                        # get at the cable for as long as it is kept.
                        self.problem = repr(problem)

    def carry(self, line: socket.socket) -> None:
        with Port(self.device) as port:
            port.greeting()
            port.write(b"start_rpc_session\r")
            port.until(b"\n")
            usb = port.computer
            line.sendall(port.came)
            coming, going = usb.start_read(BACK), set[int]()
            while not self.is_over:
                # With this many on their way the program waits, as it does for a kernel.
                sides = [usb.line.sock] + ([line] if len(going) < 8 else [])
                ready = select.select(sides, [], [], 0.05)[0]
                if usb.line.sock in ready:
                    _, sequence, status, data, _ = usb.line.receive()
                    if status:
                        raise Refused(f"status {status}")
                    if sequence == coming:
                        line.sendall(data)
                        while self.is_deaf and not self.is_over:
                            time.sleep(0.05)
                        coming = usb.start_read(BACK)
                    going.discard(sequence)
                if line in ready:
                    said = line.recv(512)
                    if not said:
                        return
                    going.update(usb.line.submit(OUT, False, data=said[at : at + 64]) for at in range(0, len(said), 64))

    def close(self) -> None:
        self.is_over = True
        self.thread.join()
        self.server.close()


class Agent:
    """The program, with a home folder of its own."""

    def __init__(self, bridge: Bridge, home: Path):
        self.bridge = bridge
        self.home = home

    def start(self, *words: str, sees: int = subprocess.PIPE) -> subprocess.Popen[str]:
        line = [str(OXI), "--device", self.bridge.address, "--json", *words]
        place = {**os.environ, "OXI_HOME": str(self.home)}
        return subprocess.Popen(line, env=place, stdout=subprocess.PIPE, stderr=sees, text=True)

    def end(self, running: subprocess.Popen[str]) -> tuple[int, dict]:
        said, wrong = running.communicate(timeout=120)
        try:
            return running.returncode, json.loads(said.splitlines()[-1])
        except (IndexError, ValueError):
            raise AssertionError(f"{running.args}: {running.returncode} {said!r} {wrong!r}") from None

    def run(self, *words: str) -> tuple[int, dict]:
        return self.end(self.start(*words))

    def gives(self, *words: str) -> dict:
        code, said = self.run(*words)
        assert code == WORKED, f"{words}: {code} {said}"
        return said

    def copies(self, sees: int = subprocess.PIPE) -> subprocess.Popen[str]:
        """Has the device begin the long copy of `fill`. What came before it can still look as if it acts."""
        device = self.bridge.device
        before = device.report().jobs
        copying = self.start("file", "copy", "/ext/many", "/ext/copy", sees=sees)
        device.until(lambda report: report.jobs > before and report.acting == 1)
        return copying

    def pair(self) -> None:
        pairing = self.start("pair", "--name", NAME)
        try:
            self.bridge.device.answers(2, held=1500)
        except AssertionError as problem:
            raise AssertionError(f"{problem} {self.end(pairing)} {self.bridge.problem}") from None
        code, said = self.end(pairing)
        assert code == WORKED, said


@contextmanager
def agent(device: Device, home: Path | None = None) -> Iterator[Agent]:
    bridge = Bridge(device)
    try:
        with tempfile.TemporaryDirectory(prefix="oxi-") as own:
            yield Agent(bridge, home or Path(own))
    finally:
        bridge.close()


def code_of(said: dict) -> str:
    return said["problem"]["code"]


def names(oxi: Agent, folder: str) -> dict[str, int]:
    return {file["name"]: file["size"] for file in oxi.gives("files", "list", folder)["files"]}


def fill(oxi: Agent, times: int = 5) -> int:
    """Makes /ext/many, a folder that takes some seconds to copy. The device doubles it by itself."""
    data = os.urandom(40_000)
    here = oxi.home / "part"
    here.write_bytes(data)
    oxi.gives("files", "folder", "/ext/many")
    oxi.gives("files", "put", str(here), "/ext/many/0")
    for time_ in range(times):
        oxi.gives("file", "copy", "/ext/many", f"/ext/more{time_}")
        oxi.gives("files", "move", f"/ext/more{time_}", f"/ext/many/{time_ + 1}")
    return len(data) << times


def pairs(device: Device) -> None:
    """It is let in by a key and by nothing else, once, and then does what it wants. Another one is another question."""
    with agent(device) as oxi:
        code, said = oxi.run("files", "list", "/ext")
        assert code == NOT_LET_IN, said
        assert oxi.gives("status")["firmware"] == "Oxiflipper", "that needs nobody"
        pairing = oxi.start("pair", "--name", NAME)
        device.answers(2, "back")
        code, said = oxi.end(pairing)
        assert code == NOT_LET_IN, said
        # A no is final until the cable comes out, so nobody is tired into a yes.
        code, said = oxi.run("pair", "--name", NAME)
        assert code == NOT_LET_IN and device.report().question == 0, said
        device.cable(False)
        device.rests(3000)
        device.cable(True)
        oxi.pair()
        assert oxi.gives("files", "list", "/ext")["count"] == 0
        assert device.report().question == 0, "it was asked twice"
        assert [thing["name"] for thing in oxi.gives("connection", "list")["things"]] == [NAME]
        with tempfile.TemporaryDirectory() as other:
            code, said = Agent(oxi.bridge, Path(other)).run("files", "list", "/ext")
            assert code == NOT_LET_IN, said


def job(device: Device) -> None:
    """It opens an area, does something long there, and reads how far it is. The person sees it."""
    with agent(device) as oxi:
        oxi.pair()
        size = fill(oxi)
        # It tells a person how far it is, and only when somebody looks at a terminal.
        screen, side = os.openpty()
        copying = oxi.copies(side)
        os.close(side)
        came = b""
        with suppress(OSError), open(screen, "rb", buffering=0) as terminal:
            while part := terminal.read(200):
                came += part
        assert came.count(b"\rfile.copy") > 2, came
        code, said = oxi.end(copying)
        assert code == WORKED and said["state"] == "DONE" and said["done"] == said["total"], said
        assert said["found"]["file_copy"]["path"] == "/ext/copy", said
        assert said["by"]["program"] == NAME, said
        assert oxi.gives("job", "get", str(said["job"]))["state"] == "DONE"
        done = oxi.gives("history", "read")["entries"]
        assert "file.copy" in [entry["operation"] for entry in done], done
        print(f"     {size} bytes copied, {device.report()}")


def back(device: Device) -> None:
    """It stops at once, leaves nothing by halves, and does nothing more for a while."""
    with agent(device) as oxi:
        oxi.pair()
        fill(oxi)
        copying = oxi.copies()
        time.sleep(0.5)
        pressed = device.report().now
        device.press("back", 100)
        ended = device.until(lambda report: report.acting == 0).now
        code, said = oxi.end(copying)
        assert code == STOPPED, said
        code, said = oxi.run("files", "folder", "/ext/after")
        assert code == STOPPED and code_of(said) == "STOPPED_BY_PERSON", said
        assert set(names(oxi, "/ext")) == {"many"}, "it may still read"
        device.until(lambda report: report.now > ended + KEPT_OUT * 1000)
        end = time.monotonic() + PATIENCE
        while oxi.run("files", "folder", "/ext/after")[0] == STOPPED:
            assert time.monotonic() < end, "it is kept out for ever"
        assert set(names(oxi, "/ext")) == {"many", "after"}, names(oxi, "/ext")
        print(f"     it was over {ended - pressed} ms after the key")


def restart(device: Device) -> None:
    """Who was let in is still in, and nobody has to say that again."""
    with tempfile.TemporaryDirectory() as home:
        with agent(device, Path(home)) as oxi:
            oxi.pair()
        # Nothing is erased in the flash before the keys rested for two seconds, and this is no end that waits for it.
        device.rests(3000)
        device.command("system_reset")
        device.until(lambda report: report.presses == 0 and report.now > 1000)
        with agent(device, Path(home)) as oxi:
            oxi.gives("files", "folder", "/ext/again")
            assert device.report().question == 0


def chooses_yes(device: Device, kind: int = 2) -> None:
    """The no is in front of it."""
    device.until(lambda report: report.question == kind)
    device.rests(1000)
    device.press("down", 100)
    # What erases is held.
    device.answers(kind, held=1500)


def forgets(device: Device) -> None:
    """A program that takes away a pairing has to ask on the display, whatever else it may do."""
    with agent(device) as oxi:
        oxi.pair()
        (thing,) = oxi.gives("connection", "list")["things"]
        words = ("connection", "forget", "--thing", str(thing["thing"]), "--name", thing["name"])
        forgetting = oxi.start(*words)
        # The first answer is the one that changes nothing.
        device.answers(2)
        code, said = oxi.end(forgetting)
        assert code == NOT_LET_IN and code_of(said) == "REFUSED", said
        assert names(oxi, "/ext") == {}
        forgetting = oxi.start(*words)
        chooses_yes(device)
        # Nobody knows the program any more, so it cannot hear that this is done.
        code, said = oxi.end(forgetting)
        assert code == NOT_LET_IN and code_of(said) == "NOT_PAIRED", said
        code, said = oxi.run("files", "list", "/ext")
        assert code == NOT_LET_IN, said


def reset(device: Device) -> None:
    """An old program asks for a new device. The person says so, and then nobody is let in any more."""
    with tempfile.TemporaryDirectory() as home:
        with agent(device, Path(home)) as oxi:
            oxi.pair()
        with port(device) as cable:
            session = Session(cable)
            first = session.send(FACTORY_RESET)
            # It is a program without a name, so first the person says whether it may act at all.
            device.until(lambda report: report.question == 2 and not report.acting)
            device.rests(1000)
            device.press("ok", 100)
            # It may, and only then the next question comes. The first answer of that one is the no.
            device.until(lambda report: report.acting)
            device.answers(2)
            assert (status := session.answer(first).status) != "OK", status
            session.send(FACTORY_RESET)
            erases(device)
        with agent(device, Path(home)) as oxi:
            code, said = oxi.run("files", "list", "/ext")
            assert code == NOT_LET_IN, said
        with port(device) as cable:
            cable.write(b"factory_reset\r")
            erases(device, 1, b"y", cable)


def erases(device: Device, kind: int = 2, says: bytes = b"", cable: Port | None = None) -> None:
    """The person says yes, and the device starts again."""
    chooses_yes(device, kind)
    if cable:
        cable.until(b"(y/n)?")
        cable.write(says)
    device.until(lambda report: report.presses == 0 and report.now > 1000)


def pulled(device: Device) -> None:
    """The cable goes out in the middle, more often than there are places for a program, and what it had is free again. What
    it began gets to its end, as half a copy is worse than one that nobody waits for."""
    with agent(device) as oxi:
        oxi.pair()
        fill(oxi, 4)
        device.until(lambda report: report.acting == 0)
        free = device.report().free
        for time_ in range(3):
            # It locks by itself when nobody touches it for a minute.
            device.press("up", 100)
            copying = oxi.copies()
            number = device.report().jobs
            device.cable(False)
            code, said = oxi.end(copying)
            assert code != WORKED, said
            device.until(lambda report: report.acting == 0)
            # It is only seen to be out when somebody asks the charger.
            device.rests(3000)
            device.cable(True)
            done = oxi.gives("job", "get", str(number))
            assert (done["operation"], done["state"]) == ("file.copy", "DONE"), done
            oxi.gives("files", "move", "/ext/copy", f"/ext/copy{time_}")
        assert set(names(oxi, "/ext")) == {"many", "copy0", "copy1", "copy2"}, names(oxi, "/ext")
        device.until(lambda report: report.free >= free)


def locked(device: Device) -> None:
    """The person locks it in the middle of a file. Nobody gets anything out of it until it is open again."""
    with agent(device) as oxi:
        oxi.pair()
        data = os.urandom(60_000)
        (oxi.home / "a").write_bytes(data)
        oxi.gives("files", "put", str(oxi.home / "a"), "/ext/a")
        free = device.report().free
        getting = oxi.start("files", "get", "/ext/a", str(oxi.home / "b"))
        time.sleep(1)
        # The lock is the first row of the quick panel.
        device.press("back", 1000)
        time.sleep(1.5)
        device.press("ok", 100)
        device.until(lambda report: report.is_locked == 1)
        assert oxi.end(getting)[0] != WORKED and not (oxi.home / "b").exists()
        code, said = oxi.run("files", "list", "/ext")
        assert code != WORKED and "/ext" not in str(said), said
        device.press("back", 1500)
        opened = device.until(lambda report: report.is_locked == 0)
        assert opened.free >= free, opened
        oxi.gives("files", "get", "/ext/a", str(oxi.home / "b"))
        assert (oxi.home / "b").read_bytes() == data


def deaf(device: Device) -> None:
    """A computer that stops reading in the middle of a file holds up neither a key nor the picture."""
    with agent(device) as oxi:
        oxi.pair()
        data = os.urandom(60_000)
        (oxi.home / "a").write_bytes(data)
        oxi.gives("files", "put", str(oxi.home / "a"), "/ext/a")
        getting = oxi.start("files", "get", "/ext/a", str(oxi.home / "b"))
        time.sleep(1)
        oxi.bridge.is_deaf = True
        time.sleep(1)
        before = device.screen()
        started = device.report()
        device.press("right", 100)
        device.until(lambda report: report.presses == started.presses + 1 and report.down == 0)
        end = time.monotonic() + PATIENCE
        while device.screen() == before:
            assert time.monotonic() < end, "the picture stays"
        oxi.bridge.is_deaf = False
        code, said = oxi.end(getting)
        assert code == WORKED, said
        assert (oxi.home / "b").read_bytes() == data


STEPS: dict[str, Callable[[Device], None]] = {
    step.__name__: step for step in (pairs, job, back, restart, forgets, reset, pulled, locked, deaf)
}


if __name__ == "__main__":
    sys.exit(run(STEPS, __doc__))
