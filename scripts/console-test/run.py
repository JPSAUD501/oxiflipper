#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/link_test.rs in the emulator with a card, and plays the computer at the other end of its
cable: a person who types commands, and a program that sends every old message in crates/protocol/tests/old_messages.txt.

    OXIFLIPPER_LARGE_EXAMPLE=1 cargo modules --example link_test
    run.py [--package FOLDER] target/thumbv7em-none-eabihf/release/examples/link_test CARD [STEP...]

CARD is an image with a FAT file system and nothing on it, and stays as it is. Without steps it does all.
--package is what `cargo bundle` made. Then `updates` also has it installed, until the device starts again for the updater.
The parts that commands are in come from target/modules, and their drivers from beside the program. Both need mtools.
It ends with 0 when every answer was right, 1 when one was not, and with the other codes of scripts/emulator/boot.py,
which it uses. OXIFLIPPER_EMULATOR says which emulator.
"""

import gzip
import hashlib
import io
import os
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
import time
from collections.abc import Callable
from pathlib import Path

from flipper import (
    INFO,
    PATIENCE,
    POWER,
    PROMPT,
    Device,
    Port,
    Session,
    asked,
    boot,
    dots,
    field,
    fields,
    port,
    run,
)

sys.path.insert(0, str(boot.EMULATOR / "scripts"))
import fe_ble  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
MODULES = ROOT / "target/modules"
TAG = ROOT / "protocols/ultralight/samples/Rickroll.nfc"
REMOTE = """Filetype: IR library file
Version: 1
#
name: Power
type: parsed
protocol: NEC
address: 04 00 00 00
command: 08 00 00 00
#
name: Power
type: raw
frequency: 38000
duty_cycle: 0.330000
data: 9000 4500 560 560 560 1690 560
#
name: Mute
type: parsed
protocol: NEC
address: 04 00 00 00
command: 09 00 00 00
"""
"""One for many devices, with a signal that has no protocol."""
PRESS = [pulse for bit in f"{0xAABBCC:024b}" for pulse in ((1200, -400) if bit == "1" else (400, -1200))]
RECORDING = f"""Filetype: Flipper SubGhz RAW File
Version: 1
Frequency: 433920000
Preset: FuriHalSubGhzPresetOok650Async
Protocol: RAW
RAW_Data: {" ".join(map(str, [*PRESS, 400, -12000] * 3))}
"""
"""A remote with the simplest of all codes, three times."""
REFUSED_FOR = 11_000  # milliseconds after Back, with a second more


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
        device.shows({"led": '"ff0000"', "backlight": "0"})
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
    device.rests(3000)
    device.cable(True)
    with port(device) as cable:
        cable.write(b"storage write /ext/half.txt\r")
        cable.allow(1)
        device.until(lambda report: report.acting == 1)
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
    # The example has no area for NFC, and none that a program leads is open.
    "app_start_request": "ERROR_INVALID_PARAMETERS",
    "app_lock_status_request": "OK",
    "app_get_error_request": "OK",
    "app_exit_request": "ERROR_APP_NOT_RUNNING",
    "app_load_file_request": "ERROR_APP_NOT_RUNNING",
    "app_button_press_request": "ERROR_APP_NOT_RUNNING",
    "app_button_release_request": "ERROR_APP_NOT_RUNNING",
    "app_button_press_release_request": "ERROR_APP_NOT_RUNNING",
    "app_data_exchange_request": "ERROR_APP_NOT_RUNNING",
    # One byte is no picture.
    "gui_start_virtual_display_request": "ERROR_INVALID_PARAMETERS",
    "gui_stop_virtual_display_request": "ERROR_VIRTUAL_DISPLAY_NOT_STARTED",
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
            # These end the session, or the device.
            if name in ("stop_session", "system_reboot_request", "system_factory_reset_request"):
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
        # The first one can be from before the key, and the next one that differs is the key on its way down.
        was = sum(dots(session.picture()))
        while sum(dots(session.picture())) == was:
            pass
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
        device.until(lambda report: report.down == 0)


def pulled_cable(device: Device) -> None:
    """In the middle of what a program sends, and then another one can be at the other end."""
    with port(device) as cable:
        session = Session(cable)
        first = session.send(13, field(1, "/ext/pulled"))
        cable.allow(2)
        assert session.answer(first).status == "OK"
        session.send(11, field(1, "/ext/pulled/a") + field(2, field(4, bytes(512))), True)
        device.cable(False)
    device.rests(3000)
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
    device.rests(3000)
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
        device.until(lambda report: report.acting == 1)
        device.press("back", 100)
        assert "Back" in (said := cable.until(PROMPT)), said
        device.until(lambda report: report.acting == 0)
        is_found()
        assert "Back" in (said := cable.run("bt tx_carrier 7 0")), f"it went on at once: {said}"
        device.rests(REFUSED_FOR)

        begin("rx_packet 1 1")
        cable.write(b"\x03")
        assert re.search(r"Received \d+ packets", said := cable.until(PROMPT)), said
        is_found()

        begin("tx_packet 1 0 1")
        device.cable(False)
        is_found()


# Until the commands that left for a work are there again, in milliseconds.
COMES_BACK = 300


def goes_on(cable: Port, line: str, says: bytes = b"to abort\r\n") -> None:
    """A command that listens or acts until Ctrl+C. The first time brings its code, which stays while nobody needs the
    memory, and the second one shows that all else is given back."""
    device = cable.device
    rests = 0
    for _ in range(2):
        cable.write(f"{line}\r".encode())
        if says:
            cable.until(says)
        device.until(lambda report: (says or report.acting) and (not rests or report.free < rests))
        cable.write(b"\x03")
        cable.until(PROMPT)
        if not rests:
            device.rests(COMES_BACK)
            rests = device.report().free
        device.until(lambda report: report.free == rests)


def infrared(device: Device) -> None:
    """The commands of infrared, which are on the card and only there while one of them runs."""
    with port(device) as cable:
        cable.write(b"ir\r")
        cable.allow(1)
        assert "NEC" in (said := cable.answer()) and said.endswith("remotes: tv"), said
        assert "Mute" in (said := cable.run("ir universal list tv")) and said.count("Power") == 1, said
        assert "Invalid remote name" in (said := cable.run("ir universal list car")), said
        assert "Wrong arguments" in (said := cable.run("ir tx NEC 100 1")), said
        said = cable.run("ir decode /ext/infrared/assets/tv.ir")
        assert "Skipping" in said and said.endswith("File successfully decoded."), said
        assert cable.run("ir tx NEC 04 08") == "", "it did not go out"
        assert "100% complete." in (said := cable.run("ir universal tv Power")), said
        goes_on(cable, "ir rx")

        device.card(False)
        time.sleep(1)
        assert "SD card" in (said := cable.run("ir universal list tv")), said
        device.card(True)
        time.sleep(1)
        assert "Mute" in (said := cable.run("ir universal list tv")), said
        cable.run("storage remove /ext/oxiflipper/parts/buzzer-commands.mod")
        assert "not on the SD card" in (said := cable.run("buzzer")), said
        cable.write(b"ir rx raw\r")
        cable.until(b"to abort\r\n")
        device.press("back", 100)
        assert "Back" in (said := cable.until(PROMPT)), said


def radios(device: Device) -> None:
    """The other commands that are on the card. Nothing is near, so each only has to begin, and to end with its memory.

    `ikey` and `onewire` are not here: their part needs 5 KB more than this example leaves beside its screens.
    """
    with port(device) as cable:
        assert "needs to be 5 bytes" in (said := cable.run("rfid emulate EM4100 01")), said
        cable.write(b"rfid read\r")
        cable.allow(1)
        cable.until(b"to abort\r\n")
        cable.write(b"\x03")
        cable.until(PROMPT)
        for line in (
            "rfid read",
            "rfid emulate EM4100 0102030405",
        ):
            goes_on(cable, line)
        goes_on(cable, "rfid raw_read ask /ext/tag.raw", says=b"")
        assert cable.run("buzzer freq 440 100ms") == "", "the speaker"
        assert "0 1 2 3" in (said := cable.run("i2c")), said
        assert "is now" in (said := cable.run("gpio mode PA7 0")), said
        assert "PA7 <=" in (said := cable.run("gpio read PA7")), said
        assert "NFC" in (said := cable.run("nfc")), said
        assert "ard not present" in (said := cable.run("mfu info")) or "No card" in said, said
        assert "rror" in (said := cable.run("raw -p 14a -d 26")), said
        cable.run("exit")


def cards(device: Device) -> None:
    """What reads a card into a file and is the card of a file. Each of their works is in a part of its own, and the
    commands leave for as long as it is there."""
    with port(device) as cable:
        cable.write(b"storage stat /ext/nfc/tag.nfc\r")
        cable.allow(1)
        assert "File" in (said := cable.answer()), said
        assert "NFC" in (said := cable.run("nfc")), said
        assert "timeout" in (said := cable.run("dump -t 500")), said
        for kind in ("14_3a", "14_4a", "mfu", "15", "felica"):
            assert "card not present" in (said := cable.run(f"dump -p {kind} -t 500")), f"{kind}: {said}"
        goes_on(cable, "emulate -f /ext/nfc/tag.nfc", says=b"Emulating")
        cable.run("exit")


def subghz(device: Device) -> None:
    """The commands of the radio for remotes. What they send goes nowhere: the emulator has no antenna."""
    with port(device) as cable:
        assert "tx_from_file" in (said := cable.run("subghz")), said
        cable.write(b"subghz decode_raw /ext/subghz/remote.sub\r")
        cable.allow(1)
        assert "Princeton" in (said := cable.answer()), said
        assert "AABBCC" in said, said
        assert "Error open file" in (said := cable.run("subghz decode_raw /ext/none.sub")), said
        goes_on(cable, "subghz rx 433920000 0", says=b"to stop")
        goes_on(cable, "subghz rx_raw 433920000", says=b"to stop")
        assert "key aabbcc" in (said := cable.run("subghz tx AABBCC 433920000 400 1 0")), said
        assert "Protocol=RAW" in (said := cable.run("subghz tx_from_file /ext/subghz/remote.sub 1 0")), said
        assert "usage: subghz tx" in (said := cable.run("subghz tx 1")), said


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
    for step in (
        commands,
        files,
        person,
        messages,
        program,
        pulled_cable,
        restart,
        archives,
        radio,
        infrared,
        radios,
        cards,
        subghz,
        updates,
    )
}
OPTIONS = {"radio": ["--radio-stack", "full"]}
"""Of `flipperemu run`, for a step that needs another device."""
PACKAGE: Path | None = None


def put_files(name: str, image: Path) -> None:
    def tool(name: str, *arguments: str | Path) -> None:
        subprocess.run([name, "-i", image, *arguments], check=True)

    if name in ("messages", "radio", "infrared", "radios", "cards", "subghz", "archives", "updates"):
        tool("mmd", "::oxiflipper", "::oxiflipper/parts")
        pieces = Path(f"{sys.argv[1]}.pieces").glob("*.piece")
        tool("mcopy", *MODULES.glob("*-commands.mod"), *pieces, "::oxiflipper/parts/")
    if name == "infrared":
        tool("mmd", "::infrared", "::infrared/assets")
        with tempfile.NamedTemporaryFile("w", suffix=".ir") as remote:
            remote.write(REMOTE)
            remote.flush()
            tool("mcopy", remote.name, "::infrared/assets/tv.ir")
    if name == "cards":
        tool("mcopy", *MODULES.glob("nfc-*-work.mod"), "::oxiflipper/parts/")
        tool("mmd", "::nfc")
        tool("mcopy", TAG, "::nfc/tag.nfc")
    if name == "subghz":
        tool("mmd", "::subghz")
        with tempfile.NamedTemporaryFile("w", suffix=".sub") as recording:
            recording.write(RECORDING)
            recording.flush()
            tool("mcopy", recording.name, "::subghz/remote.sub")
    if name == "updates" and PACKAGE:
        tool("mmd", "::update")
        tool("mcopy", "-s", PACKAGE, "::update/new")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--package"] and len(sys.argv) > 2:
        PACKAGE = Path(sys.argv[2])
        del sys.argv[1:3]
    sys.exit(run(STEPS, __doc__, OPTIONS, put_files))
