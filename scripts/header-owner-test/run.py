#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Asks in the emulator who has the pins of the header and its 5 V, with firmware/examples/header_owner.rs.

    cargo firmware --example header_owner
    run.py target/thumbv7em-none-eabihf/release/examples/header_owner EMULATOR

EMULATOR is a folder that scripts/emulator/setup.sh made. What the pins do is what the emulator says of them. A short
circuit is the one thing that it does not have, so there the example says what the charger would.

It ends with 0 when all was as expected, 1 when something was not, and 4 when the emulator did not run it.
"""

import argparse
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "header-test"))
sys.path.insert(0, str(Path(__file__).parent.parent / "emulator"))
from run import PATIENCE, Console
from trial import NoEmulator


class Owner(Console):
    def plug_in(self) -> None:
        self.usart, self.lpuart = (self.connect(port) for port in self.ports)
        for _ in range(PATIENCE):
            self.usart.say(b"rest\n")
            if self.usart.until(b"ok\n", 2):
                return self.usart.forget()
        raise NoEmulator(f"it does not answer.\n{self.said.read_text(errors='replace')}")

    def uses(self, expected: str) -> None:
        """The holes that are not free. The console has 13 and 14."""
        said = self.tell("uses")
        self.judge("uses", " ".join(said.replace("13:InUse 14:InUse", "").split()), expected)

    def soon(self, line: str, expected: str) -> None:
        """Asks until it is so, for what the device does by itself a little later."""
        limit, got = time.monotonic() + PATIENCE / 2, ""
        while time.monotonic() < limit and not re.fullmatch(expected, got):
            got = self.tell(line)
            time.sleep(0.1)
        self.judge(line, got, expected)


def pins(trial: Owner) -> None:
    print("The pins of one job")
    trial.expect("take 2 3 4 5", "ok")
    trial.expect("high 3", "ok")
    trial.expect("low 5", "ok")
    trial.judge("the emulator sees it", trial.pin("PA6"), r".*output.*high.*")
    trial.expect("is 3", "high")
    trial.uses("1:Off 2:InUse 3:High 4:InUse 5:Low 9:On")
    trial.expect("user", r'Some\("front"\)')
    trial.expect("low 3", "ok")
    trial.expect("is 3", "low")
    trial.expect("high 3", "ok")
    trial.expect("wave 4 1000 25", "ok")
    trial.uses("1:Off 2:InUse 3:High 4:Wave 5:Low 9:On")
    trial.expect("wave 4 2000 50", "ok")
    trial.judge("the emulator sees the wave", trial.pin("PA4"), r".* 2 kHz, high 50 %.*")
    trial.expect("radio", "ok")
    trial.judge("a pin stays high beside a radio", trial.pin("PA6"), r".*output.*high.*")
    trial.expect("rest", "ok")
    trial.judge("and rests with its job", trial.pin("PA6"), r".*analog.*")
    trial.uses("1:Off 9:On")
    trial.expect("user", r'Some\("console"\)')
    # These are the bench's and the speaker's.
    for pin in [17, 19, 20]:
        trial.expect(f"take {pin}", 'taken by ""')


def listening(trial: Owner) -> None:
    print("Listening")
    trial.expect("take 4 5 7 15", "ok")
    trial.expect("listen 4 down", "ok")
    trial.expect("listen 5 up", "ok")
    trial.expect("is 5", "high")
    for level in ["high", "low", "high"]:
        trial.emu("gpio", "PA4", level)
    trial.expect("is 4", "high")
    trial.expect("changes 4", "3")
    trial.expect("stays 4", r"\[\d+, \d+, \d+\]")
    trial.expect("stays 4", r"\[\]")
    trial.expect("listen 4 down", "ok")
    for level in ["low", "high"]:
        trial.emu("gpio", "PA4", level)
        time.sleep(0.2)
    trial.expect("changes 4", "2")
    said = trial.tell("stays 4")
    trial.judge("stays 4", said, r"\[\d+, \d+\]")
    trial.judge("the second one took a while", str(int(re.findall(r"\d+", said)[-1]) > 100_000), "True")
    trial.expect("stays 4", r"\[\]")
    trial.emu("gpio", "PB3", "low")
    trial.expect("changes 5", "1")
    trial.expect("stays 5", r"\[\]")
    trial.emu("gpio", "PC3", "1.5V")
    trial.expect("volts 7", r"Ok\(Some\(150\)\)")
    trial.expect("volts 5", r"Ok\(None\)")
    trial.expect("volts 7", r"Ok\(Some\(150\)\)")
    trial.emu("gpio", "free")
    # The line of A7 is the one of RX, where the console is. It is free, because only a module calls on it.
    trial.expect("take 2", "ok")
    trial.expect("listen 2 down", "ok")
    trial.emu("gpio", "PA7", "high")
    trial.expect("changes 2", "1")
    trial.expect("stays 2", r"\[\d+\]")
    trial.emu("gpio", "free")
    trial.expect("rest", "ok")


def others(trial: Owner) -> None:
    print("Two jobs that want the same")
    trial.judge("a module may call", trial.pin("PC0"), r".*input, pull-up, interrupt when it falls.*")
    trial.uses("1:Off 9:On")
    # A port that only waits makes room by itself.
    trial.expect("take 16", "ok")
    trial.expect("high 16", "ok")
    trial.uses("1:Off 9:On 16:High")
    trial.expect("rest", "ok")
    trial.wait(lambda: "interrupt when it falls" in trial.pin("PC0"))
    trial.judge("and waits again", trial.pin("PC0"), r".*input, pull-up, interrupt when it falls.*")

    trial.expect("take 3 5", "ok")
    trial.expect("high 3", "ok")
    trial.expect("other 3", 'taken by "front"')
    trial.expect("other 4", "ok Off")
    trial.expect("take 3 4", 'taken by "other"')
    trial.expect("user", r'Some\("other"\)')
    trial.expect("take 3 5", "ok")
    trial.expect("high 3", "ok")
    # The job in front asks for nothing meanwhile, and lets go all the same.
    trial.expect("other 3 over", "ok Off")
    trial.judge("the pin was let go", trial.pin("PA6"), r".*analog.*")
    trial.expect("lost", 'taken by "other"')
    trial.expect("is 3", "low")
    trial.expect("take 3 over", "ok")
    trial.expect("lost", "none")
    trial.expect("other-is", r"false Some\(TakenAway\)")
    trial.expect("rest", "ok")
    trial.expect("other-ends", "ok")


def power(trial: Owner) -> None:
    print("5 V and 3.3 V")
    trial.expect("supply", "Off None mark false")
    trial.expect("on", r"Ok\(Ok\(\(\)\)\)")
    trial.expect("supply", r"On Some\(500\) mark true")
    trial.expect("guest-on", r"Ok\(Ok\(\(\)\)\)")
    trial.expect("guest-ends", "ok")
    trial.expect("supply", r"On Some\(500\) mark true")
    # The area that they were turned on in goes.
    trial.expect("bench", "ok")
    trial.expect("supply", r"On Some\(500\) mark true")
    trial.uses("1:On 9:On")
    trial.expect("off", "ok")
    trial.expect("supply", "Off None mark false")
    trial.expect("guest-on", r"Ok\(Ok\(\(\)\)\)")
    trial.expect("supply", r"On Some\(500\) mark false")
    trial.expect("guest-ends", "ok")
    trial.expect("supply", "Off None mark false")
    trial.expect("hurry", "ok")
    trial.expect("supply", "Off None mark false")

    trial.expect("other 4 fed", "ok FromBattery")
    trial.expect("take 3", "ok")
    trial.expect("high 3", "ok")
    trial.expect("short", "ok")
    trial.expect("other-is", r"false Some\(NoPower\(TooMuchCurrent\)\)")
    trial.expect("supply", r"Failed\(TooMuchCurrent\) None mark false")
    trial.judge("a pin that needs no 5 V stays", trial.pin("PA6"), r".*output.*high.*")
    trial.expect("on", r"Ok\(Ok\(\(\)\)\)")
    trial.expect("other 4 fed", "ok FromBattery")
    trial.expect("other-ends", "ok")
    trial.expect("off", "ok")

    trial.emu("usb", "plug")
    trial.expect("other 4 fed", "ok FromCable")
    trial.emu("usb", "unplug")
    trial.soon("supply", r"On Some\(500\) mark false")
    trial.expect("other-is", "true None")
    trial.expect("other-ends", "ok")

    trial.expect("rail-off", "true needs false")
    trial.uses("1:Off 3:High 9:Off")
    trial.expect("rail-on", "true needs false")
    trial.expect("guest-on", r"Ok\(Ok\(\(\)\)\)")
    trial.expect("guest-ends", "ok")
    trial.expect("rest", "ok")


def with_the_bench(trial: Owner) -> None:
    print("A job that has the bench and the speaker")
    trial.expect("take 2 6 17 19 20", "ok")
    trial.expect("wave 2 1000 50", "ok")
    trial.judge("the emulator sees the wave", trial.pin("PA7"), r".* 1 kHz, high 50 %.*")
    trial.expect("listen 6 down", "ok")
    trial.emu("gpio", "PB2", "high")
    trial.expect("changes 6", "1")
    trial.expect("stays 6", r"\[\d+\]")
    trial.emu("gpio", "free")
    for pin in [17, 19, 20]:
        trial.expect(f"high {pin}", "ok")
        trial.expect(f"is {pin}", "high")
        trial.expect(f"low {pin}", "ok")
    trial.expect("rest", "ok")
    trial.uses("1:Off 9:On")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("firmware", type=Path)
    parser.add_argument("emulator", type=Path)
    given = parser.parse_args()
    try:
        with Owner(given.firmware.absolute(), given.emulator.absolute()) as trial:
            trial.plug_in()
            for part in [pins, listening, others, power, with_the_bench]:
                part(trial)
    except NoEmulator as failure:
        print(failure, file=sys.stderr)
        return 4
    print(f"{trial.count} asked, {'all as expected' if trial.held else 'and not all as expected'}")
    return 0 if trial.held else 1


if __name__ == "__main__":
    sys.exit(main())
