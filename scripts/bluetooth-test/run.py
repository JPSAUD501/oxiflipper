#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/bluetooth_test.rs in the emulator, plays the phone and the computer, and says what held.

    cargo firmware --example bluetooth_test
    run.py [--known FILE] [--keep FILE] target/thumbv7em-none-eabihf/release/examples/bluetooth_test EMULATOR [TRIAL...]

EMULATOR is a folder that scripts/emulator/setup.sh made. Its second core is a model of ST's, and not ST's: see
docs/architecture/emulator.md for what that proves.

--known gives the firmware a .bt.keys that another one wrote, and `known` tries that the phone in it needs no code.
--keep writes the one that ours made, for another firmware to open.

It ends with 0 when all held, 1 when something did not, and 4 when the emulator did not run.
"""

import argparse
import json
import random
import re
import socket
import struct
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "emulator"))
from trial import PATIENCE as EMULATOR_PATIENCE
from trial import NoEmulator
from trial import Trial as Program

MARK = b"oxi bluetooth t1"
KEYS = {"up": "up", "down": "down", "left": "left", "right": "right", "ok": "ret", "back": "backspace"}
PATIENCE = 20
SEALED = b"what comes first", b"two blocks, each after the other"

STARTING, RESTING, ALONE, CONNECTED, SHOWS_CODE, COMPARES_CODES, PAIRED, BROKEN = range(8)
GONE, NOT_PAIRED, ASKED, OVERRUN, RESTART, SILENT = range(1, 7)
LIGHT, FULL = 3, 1
ROOM = 1024
WRONG_CODE, OTHER_CODE = 4, 12
"""Why a pairing fails, as Bluetooth numbers it."""


class Report(NamedTuple):
    """The one of the firmware, in its order."""

    state: int
    why: int
    code: int
    version: int
    kind: int
    received: int
    sum: int
    lamps: int
    trials: int
    flash_faults: int
    key_faults: int
    has_own_key: int
    sealed: bytes
    random: bytes
    file_length: int


REPORT = struct.Struct("<12I32s16sI")
LONGEST_FILE = 40 + 507 * 4


class Flipper(Program):
    """The example, on a device that is made for it and goes with it. The phone lives by the clock on the wall."""

    def __init__(self, firmware: Path, emulator: Path, stack: str = "1.20.0"):
        super().__init__(firmware, emulator, "--radio-stack", stack, counts=False)

    def memory(self) -> tuple[int, bytes]:
        """Where the report is after its mark, and all from there on."""
        end = time.monotonic() + EMULATOR_PATIENCE
        while (found := self.find(MARK)) is None:
            if time.monotonic() > end:
                raise NoEmulator(f"{self.emulator} did not start it.")
            time.sleep(0.05)
        return found

    def report(self) -> Report:
        _, there = self.memory()
        return Report(*REPORT.unpack_from(there))

    def file(self) -> bytes:
        """The pairings as our firmware keeps them."""
        return self.files()[0]

    def files(self) -> tuple[bytes, bytes]:
        """The pairings of the phones and those of the remote."""
        _, there = self.memory()
        starts = REPORT.size, REPORT.size + LONGEST_FILE + 4
        phones, remote = (there[at : at + int.from_bytes(there[at - 4 : at], "little")] for at in starts)
        return phones, remote

    def give_file(self, data: bytes) -> None:
        """Leaves the pairings of another firmware for ours, which puts them in its store."""
        at, _ = self.memory()
        at += 2 * (LONGEST_FILE + 4)
        path = Path(self.scratch.name) / "gdb"
        self.ask(f'gdbserver "unix:{path},server=on,wait=off"')
        with socket.socket(socket.AF_UNIX) as debugger:
            debugger.settimeout(PATIENCE)
            debugger.connect(str(path))
            pieces = [(at + REPORT.size + start, data[start : start + 256]) for start in range(0, len(data), 256)]
            pieces.append((at + REPORT.size - 4, len(data).to_bytes(4, "little")))
            for text in [f"M{where:x},{len(piece):x}:{piece.hex()}" for where, piece in pieces] + ["D"]:
                debugger.sendall(f"${text}#{sum(text.encode()) % 256:02x}".encode())
                answer = b""
                while not re.search(rb"\$.*#..", answer):
                    answer += debugger.recv(4096)
                if b"$OK#" not in answer:
                    raise NoEmulator(f"the debugger of the emulator said {answer}")
                debugger.sendall(b"+")
        self.ask("gdbserver none")
        self.ask("cont")
        self.wait(lambda _: self.file() == data)

    def second_core(self) -> dict:
        """What the model says of itself."""
        return json.loads(json.loads(self.ask("qom-get /machine/soc/ipcc ble")))

    def press(self, key: str) -> None:
        self.ask(f"sendkey {KEYS[key]} 150")
        time.sleep(0.4)

    def wait(self, is_so: Callable[[Report], bool], seconds: float = PATIENCE) -> Report:
        """The report when it is so, or the last one."""
        end = time.monotonic() + seconds
        while not is_so(report := self.report()) and time.monotonic() < end:
            time.sleep(0.05)
        return report

    def phone(self) -> "fe_ble.Central":
        self.memory()  # The link is there once the firmware runs.
        return fe_ble.Central(self.device / "ble.sock", timeout=PATIENCE)

    def shown_code(self) -> str:
        return f"{self.wait(lambda now: now.state == SHOWS_CODE).code:06}"


class Trial:
    def __init__(self, given: argparse.Namespace):
        self.firmware, self.emulator = given.firmware.absolute(), given.emulator.absolute()
        self.known, self.keep = given.known, given.keep
        self.held = True

    def flipper(self, *stack: str) -> Flipper:
        return Flipper(self.firmware, self.emulator, *stack)

    def check(self, what: str, is_so: bool, seen: object = "") -> None:
        self.held &= bool(is_so)
        print(f"  {'ok ' if is_so else 'BAD'} {what}" + ("" if is_so else f": {seen}"), flush=True)


class Serial:
    """The phone's end of the bytes, which sends only what it was told that there is room for."""

    def __init__(self, phone: "fe_ble.Central"):
        self.phone = phone
        self.back, self.rooms = b"", 0
        self.to, self.of, self.room = map(phone.char, (fe_ble.SERIAL_RX, fe_ble.SERIAL_TX, fe_ble.SERIAL_FLOW))
        phone.subscribe(self.of, indicate=True)
        phone.subscribe(self.room)
        self.left = int.from_bytes(phone.read(self.room), "big")
        # What it was told before that is older.
        phone.notes.clear()

    def listen(self, seconds: float) -> None:
        self.phone.pump(seconds)
        for _, handle, data in self.phone.notes:
            if handle == self.of.value:
                self.back += data
            elif handle == self.room.value:
                self.left = int.from_bytes(data, "big")
                self.rooms += 1
        self.phone.notes.clear()

    def exchange(self, data: bytes, seconds: float = 60) -> bytes:
        """Sends all of it, and gives what came back."""
        self.back, at, end = b"", 0, time.monotonic() + seconds
        while len(self.back) < len(data) and time.monotonic() < end:
            if at < len(data) and self.left > 0:
                length = min(len(data) - at, self.left, self.phone.agreed_mtu - 3)
                self.phone.write(self.to, data[at : at + length], response=False)
                self.left -= length
                at += length
            else:
                self.listen(0.05)
        return self.back


def pair(flipper: Flipper, phone: "fe_ble.Central") -> dict:
    phone.connect()
    return phone.pair(pin=flipper.shown_code)


def failed(phone: "fe_ble.Central", **how: object) -> int | None:
    """Why the pairing failed, or None when it did not."""
    try:
        phone.pair(**how)
    except fe_ble.PairingFailed as failure:
        return failure.reason
    return None


def some_bytes(length: int) -> bytes:
    return random.Random(length).randbytes(length)


def phone(trial: Trial) -> None:
    check = trial.check
    with trial.flipper() as flipper:
        now = flipper.wait(lambda now: now.state == RESTING)
        check("the second core runs 1.20.0, the light one", (now.version, now.kind) == (0x0114_0000, LIGHT), now)
        check("its random numbers are not all the same", len(set(now.random)) > 8, now)
        time.sleep(3)
        core = flipper.second_core()
        check("nothing is in the air before a key", not core.get("advertising") and not core.get("beacon"), core)

        flipper.press("up")
        with flipper.phone() as phone:
            seen = phone.advertising()
            address = seen["addr"]
            check("a phone finds it, by its name and as a Flipper", (seen["name"], seen["uuids"]) == ("Oxi", ["3080"]), seen)
            check("its address is one that ST gives to Flippers", address.startswith("80:E1:2"), seen)

            phone.connect()
            check("the device knows that somebody is there", flipper.wait(lambda now: now.state == CONNECTED).state == CONNECTED)
            try:
                phone.read(phone.char(fe_ble.SERIAL_FLOW))
                refused = None
            except fe_ble.LinkError as error:
                refused = error.code
            check("nobody reads anything before pairing", refused == 5, refused)

            wrong = lambda: f"{(int(flipper.shown_code()) + 1) % 1_000_000:06}"
            check("a wrong code pairs nothing", (why := failed(phone, pin=wrong)) == WRONG_CODE, why)
            ended = phone.wait_disconnected()
            now = flipper.wait(lambda now: now.state == ALONE)
            check("and ends the link", (ended[0], now.why) == ("flipper", NOT_PAIRED), (ended, now))
            before = now.code

            words = pair(flipper, phone)
            now = flipper.wait(lambda now: now.state == PAIRED)
            wanted = {"authenticated": "1", "bonded": "1", "sc": "1"}
            check("the code that it shows pairs", words == wanted and now.state == PAIRED, (words, now))
            check("each code is another one", now.code != before, now)

            check("a message has the most bytes that the stack takes", phone.mtu(517) == 414, phone.agreed_mtu)
            found = {service.uuid for service in phone.gatt()}
            check("it has the services that the phone apps use", found == {"1800", "1801", "180a", "180f", fe_ble.SERIAL}, found)
            about = [phone.read(phone.char(part)).decode() for part in ("2a29", "2a28", "03f6666d-ae5e-47c8-8e1a-5d873eb5a933")]
            check("it says who made it, its version, and that of the protocol", all(about) and about[2] == "0.25", about)
            level = phone.read(phone.char("2a19"))
            check("and how full its battery is", level == bytes([42]), level)

            line = Serial(phone)
            check("it says how much it has room for", line.left == ROOM, line.left)
            data = some_bytes(20_000)
            back = line.exchange(data)
            check("20,000 bytes go there and come back whole", back == data, f"{len(back)} came back")
            check("and it said each time that there is room again", line.rooms >= len(data) // ROOM, line.rooms)
            now = flipper.report()
            check("the device got the same ones", (now.received, now.sum) == (len(data), sum(data) % 2**32), now)

            # A write for each 400, so all are on their way before the device can answer the first.
            for _ in range(8):
                phone.write(line.to, bytes(400), response=False)
            ended = phone.wait_disconnected()
            now = flipper.wait(lambda now: now.state == ALONE)
            check("more bytes than it has room for end the session", (ended[0], now.why) == ("flipper", OVERRUN), (ended, now))

            phone.connect()
            words = phone.encrypt()
            now = flipper.wait(lambda now: now.state == PAIRED)
            check("a phone that it knows needs no code", words == wanted and now.state == PAIRED, (words, now))
            phone.mtu(517)
            line = Serial(phone)
            back = line.exchange(some_bytes(3_000))
            check("and starts with all the room again", back == some_bytes(3_000), f"{len(back)} came back")

            flipper.press("ok")
            data = some_bytes(100_000)
            back = line.exchange(data)
            now = flipper.wait(lambda now: now.trials == 1)
            check("100,000 bytes come back while the flash and the keys are used", back == data and now.trials == 1, (len(back), now))
            check("the flash of the first core holds what was written", now.flash_faults == 0, now)
            check("the keys of the factory make what upstream expects, and undo what they did", now.key_faults == 0, now)
            sealed = fe_enclave.cbc_encrypt(fe_enclave.default_key(1), *SEALED)
            check("and what Python makes with the same key", now.sealed == sealed, (now, sealed))

            phone.disconnect()
            now = flipper.wait(lambda now: now.state == ALONE)
            check("it hears that the phone left", now.why == GONE, now)

            words = pair(flipper, phone)
            now = flipper.wait(lambda now: now.state == PAIRED)
            check("a phone that forgot it pairs again, with a code", words == wanted and now.state == PAIRED, (words, now))
            phone.write(phone.char(fe_ble.SERIAL_STATUS), bytes(4))
            ended = phone.wait_disconnected()
            now = flipper.wait(lambda now: now.state == ALONE)
            check("a phone that asks for another session is let go", (ended[0], now.why) == ("flipper", RESTART), (ended, now))

            phone.connect()
            before = now.code
            phone.say("pair")
            code = flipper.wait(lambda now: now.state == SHOWS_CODE and now.code != before)
            flipper.press("back")
            ended = phone.wait_disconnected()
            now = flipper.wait(lambda now: now.state == ALONE)
            check("Back ends it while a code is shown", (code.state, ended[0], now.why) == (SHOWS_CODE, "flipper", ASKED), (code, ended, now))

        with flipper.phone() as phone:
            phone.connect()
        now = flipper.wait(lambda now: now.why == GONE)
        check("it hears that a phone went too far away", (now.state, now.why) == (ALONE, GONE), now)

        flipper.press("left")
        now = flipper.wait(lambda now: now.state == RESTING)
        time.sleep(1)
        core = flipper.second_core()
        check("Left makes it rest, and nobody finds it", now.state == RESTING and not core.get("advertising"), (now, core))

        flipper.press("up")
        with flipper.phone() as phone:
            phone.connect()
            words = phone.encrypt()
            check("the phone is still known after the second core started over", words.get("bonded") == "1", words)
        if trial.keep:
            trial.keep.write_bytes(flipper.file())


def keyboard(trial: Trial) -> None:
    check = trial.check
    with trial.flipper() as flipper, flipper.phone() as computer:
        flipper.wait(lambda now: now.state == RESTING)
        flipper.press("down")
        seen = computer.advertising()
        check("a computer finds a keyboard", seen["name"] == "Control Oxi" and seen["uuids"] == ["1812"], seen)

        def compare(answer: str, is_right: bool) -> Callable[[str], bool]:
            def confirm(value: str) -> bool:
                now = flipper.wait(lambda now: now.state == COMPARES_CODES)
                check("both show the same code", f"{now.code:06}" == value, (now, value))
                flipper.press(answer)
                return is_right

            return confirm

        computer.connect()
        why = failed(computer, confirm=compare("back", True), io="yesno")
        now = flipper.wait(lambda now: now.state == ALONE)
        check("Back says that the codes are not the same", why == OTHER_CODE and now.state == ALONE, (why, now))

        computer.connect()
        words = computer.pair(confirm=compare("ok", True), io="yesno")
        now = flipper.wait(lambda now: now.state == PAIRED)
        check("OK says that they are", words.get("authenticated") == "1" and now.state == PAIRED, (words, now))

        computer.gatt()
        human = next(service for service in computer.services if service.uuid == "1812")
        reports = [char for char in human.chars if char.uuid == "2a4d"]
        types = [char for char in reports if char.props & 0x10]
        for char in types:
            computer.subscribe(char)
        computer.notes.clear()
        flipper.press("ok")
        typed = [computer.take()[2], computer.take()[2]]
        # The modifiers, a byte that is always 0, then the keys. The letter a is 4.
        check("OK types a letter and lets it go", typed == [bytes([0, 0, 4, 0, 0, 0, 0, 0]), bytes(8)], typed)

        lamps = next(char for char in reports if char.props & 0x08)
        computer.write(lamps, bytes([2]))
        now = flipper.wait(lambda now: now.lamps == 2)
        check("the lamp of Caps Lock comes to the device", now.lamps == 2, now)

        flipper.press("up")
        ended = computer.wait_disconnected()
        seen = computer.advertising()
        check("it stops to be a keyboard before it is for phones", ended[0] == "flipper" and seen["name"] == "Oxi", (ended, seen))
        found = {service.uuid for service in (computer.connect(), computer.gatt())[1]}
        check("and nothing of the keyboard is left", "1812" not in found, found)


def beacon(trial: Trial) -> None:
    check = trial.check
    with trial.flipper() as flipper:
        flipper.wait(lambda now: now.state == RESTING)
        flipper.press("right")
        time.sleep(1)
        core = flipper.second_core()
        check("a beacon goes out alone, and nobody finds the device", core.get("beacon") and not core.get("advertising"), core)
        flipper.press("up")
        flipper.wait(lambda now: now.state == ALONE)
        time.sleep(1)
        core = flipper.second_core()
        check("it is on beside the role", core.get("beacon") and core.get("advertising"), core)
        with flipper.phone() as phone:
            pair(flipper, phone)
            core = flipper.second_core()
            check("and beside a phone", core.get("beacon") and core.get("connection"), core)
            flipper.press("down")
            flipper.wait(lambda now: now.state == ALONE)
            time.sleep(1)
            core = flipper.second_core()
            check("the next role has it too", core.get("beacon") and phone.advertising()["name"] == "Control Oxi", core)
        flipper.press("right")
        time.sleep(1)
        core = flipper.second_core()
        check("and it ends alone", not core.get("beacon") and core.get("advertising"), core)
        flipper.press("right")
        time.sleep(1)
        flipper.press("left")
        flipper.wait(lambda now: now.state == RESTING)
        time.sleep(1)
        core = flipper.second_core()
        check("nothing is in the air while it rests", not core.get("beacon") and not core.get("advertising"), core)


def owner(trial: Trial) -> None:
    check = trial.check
    with trial.flipper() as flipper, flipper.phone() as other:
        flipper.wait(lambda now: now.state == RESTING)

        def find(name: str) -> None:
            end = time.monotonic() + PATIENCE
            while ((seen := other.adv) is None or seen["name"] != name) and time.monotonic() < end:
                other.pump(0.05)
            check(f"it is {name} again", seen is not None and seen["name"] == name, seen)

        def is_known() -> bool:
            other.connect()
            try:
                return other.encrypt().get("bonded") == "1"
            except fe_ble.EncryptionFailed:
                other.wait_disconnected()
                return False

        flipper.press("up")
        pair(flipper, other)
        flipper.wait(lambda now: now.state == PAIRED)
        flipper.press("down")
        check("whoever takes the radio ends the session of the phone", other.wait_disconnected()[0] == "flipper")
        find("Control Oxi")
        check("the remote does not know the phone", not is_known())
        other.connect()

        def confirm(_: str) -> bool:
            flipper.wait(lambda now: now.state == COMPARES_CODES)
            flipper.press("ok")
            return True

        other.pair(confirm=confirm, io="yesno")
        flipper.wait(lambda now: now.state == PAIRED)
        flipper.press("up")
        other.wait_disconnected()
        find("Oxi")
        check("the phone needs no code after the remote", is_known())
        flipper.press("down")
        other.wait_disconnected()
        find("Control Oxi")
        check("nor the computer after the phone", is_known())
        flipper.press("up")
        other.wait_disconnected()
        find("Oxi")

        phones, remote = flipper.files()
        check("each has a file with keys of its own", len(phones) == len(remote) and phones[8:40] != remote[8:40], (phones[:40], remote[:40]))
        both = [sum(file[8:]) % 256 == file[2] and file[:2] == bytes([0x18, 1]) for file in (phones, remote)]
        check("and both are files that Momentum takes", all(both), both)

        for key in ("down", "up") * 3 + ("down",):
            flipper.ask(f"sendkey {KEYS[key]} 40")
            time.sleep(0.08)
        find("Control Oxi")
        time.sleep(2)
        other.pump()
        seen, now = other.adv, flipper.report()
        check("after many changes in a row it is what was wanted last", seen and seen["name"] == "Control Oxi" and now.state == ALONE, (seen, now))

        flipper.press("back")
        find("Control Oxi")
        flipper.wait(lambda _: flipper.files()[1][8:40] not in (b"", remote[8:40]))
        check("nobody is known after all were forgotten", not is_known())
        flipper.press("up")
        find("Oxi")
        check("nor by the phones' side", not is_known())
        after = flipper.files()
        check("the keys are new", after[0][8:40] != phones[8:40] and after[1][8:40] != remote[8:40], after)


def stacks(trial: Trial) -> None:
    check = trial.check
    for stack, version, kind, is_good in [
        ("none", 0, 0, False),
        ("1.11.0", 0x010B_0000, LIGHT, False),
        ("1.12.0", 0x010C_0000, LIGHT, True),
        ("full", 0x0114_0000, FULL, True),
        ("full-ext", 0, 0, False),
    ]:
        with trial.flipper(stack) as flipper:
            now = flipper.wait(lambda now: now.state in (RESTING, BROKEN), 60)
            check(f"{stack}: {'it is taken' if is_good else 'there is no Bluetooth, and it says so'}",
                  now.state == (RESTING if is_good else BROKEN) and (not version or (now.version, now.kind) == (version, kind)), now)
            flipper.press("ok")
            now = flipper.wait(lambda now: now.trials == 1)
            check(f"{stack}: the flash is written", (now.trials, now.flash_faults) == (1, 0), now)
            # The extended one leaves too little of the shared memory, so nobody can ask it for a key.
            is_asked = stack != "full-ext"
            check(f"{stack}: the keys are {'used' if is_asked else 'out of reach'}", (now.key_faults == 0) == is_asked, now)
            flipper.press("up")
            if is_good:
                with flipper.phone() as phone:
                    words = pair(flipper, phone)
                    phone.mtu(517)
                    back = Serial(phone).exchange(some_bytes(5_000))
                    check(f"{stack}: a phone pairs, and 5,000 bytes come back", back == some_bytes(5_000), (words, len(back)))


def known(trial: Trial) -> None:
    check = trial.check
    if not trial.known:
        print("  --  no --known, so nothing is tried")
        return
    file = trial.known.read_bytes()
    with trial.flipper() as flipper:
        flipper.wait(lambda now: now.state == RESTING)
        flipper.give_file(file)
        check("the file is where the firmware looks", flipper.file() == file)
        flipper.press("up")
        with flipper.phone() as phone:
            phone.connect()
            try:
                words = phone.encrypt()
            except fe_ble.EncryptionFailed as error:
                words = {"error": str(error)}
            now = flipper.wait(lambda now: now.state == PAIRED)
            check("the phone that the other firmware knew needs no code", now.state == PAIRED, (words, now))
        after = flipper.file()
        same = len(after) >= 40 and after[:4] == file[:4] and after[8:40] == file[8:40]
        check("the keys that all its pairings come from stay the same", same, (file[:40].hex(), after[:40].hex()))


TRIALS = {trial.__name__: trial for trial in (phone, keyboard, beacon, owner, stacks, known)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path, metavar="EMULATOR")
    parser.add_argument("trials", nargs="*", metavar="TRIAL", help=", ".join(TRIALS))
    parser.add_argument("--known", type=Path, metavar="FILE", help="a .bt.keys of another firmware")
    parser.add_argument("--keep", type=Path, metavar="FILE", help="where `phone` writes ours")
    given = parser.parse_intermixed_args()
    if unknown := set(given.trials) - set(TRIALS):
        parser.error(f"there is no trial {', '.join(unknown)}")

    global fe_ble, fe_enclave
    sys.path.insert(0, str(given.emulator.absolute() / "scripts"))
    import fe_ble
    import fe_enclave

    trial = Trial(given)
    for name in given.trials or TRIALS:
        print(name, flush=True)
        try:
            TRIALS[name](trial)
        except NoEmulator as failure:
            print(failure, file=sys.stderr)
            return 4
        except (fe_ble.LinkError, fe_ble.PairingFailed, fe_ble.EncryptionFailed, TimeoutError, EOFError) as failure:
            trial.check("it goes on to the end", False, repr(failure))
    return 0 if trial.held else 1


if __name__ == "__main__":
    sys.exit(main())
