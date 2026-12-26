#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Runs firmware/examples/link_test.rs in the emulator with a card, and plays the computer at the other end of its
cable: a person who types commands, and a program that sends every old message in crates/protocol/tests/old_messages.txt.

    OXIFLIPPER_BORDER=124 cargo firmware --example link_test --config 'profile.release.opt-level="z"'
    run.py target/thumbv7em-none-eabihf/release/examples/link_test CARD [STEP...]

CARD is an image with a FAT file system and nothing on it, and stays as it is. Without steps it does all.
It ends with 0 when every answer was right, 1 when one was not, and with the other codes of scripts/emulator/boot.py,
which it uses. OXIFLIPPER_EMULATOR says which emulator.
"""

import hashlib
import os
import re
import sys
import time
from collections.abc import Callable

from flipper import INFO, PATIENCE, POWER, PROMPT, SCREEN, WIDTH, Device, Port, Session, asked, dots, field, fields, port, run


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
    time.sleep(3)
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
        # A key that is down when it starts again would count there.
        time.sleep(1)
        # A script that does not wait for an answer.
        cable.write(b"power reboot\r")
    device.until(lambda report: report.presses == 0)


STEPS: dict[str, Callable[[Device], None]] = {
    step.__name__: step for step in (commands, files, person, messages, program, pulled_cable, restart)
}


if __name__ == "__main__":
    sys.exit(run(STEPS, __doc__))
