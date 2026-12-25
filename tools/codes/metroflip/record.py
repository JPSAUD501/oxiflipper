#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes what Metroflip says of a card to crates/golden/recorded/apps, for the tests of protocols/cards.

    make -C tools/oracle -f ../codes/metroflip/Makefile METROFLIP=$APPS/metroflip metroflip
    python3 -I tools/codes/metroflip/record.py target/oracle/metroflip $APPS/metroflip crates/golden/recorded/apps

APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, with full paths. The
oracle (tools/oracle) has to be built before.

The cards are made up here, as nobody gives away the ones that they have, but for the two of Rennes and the one of Japan
that come with Metroflip. What they say is all from its C, run as it is.
"""

import os
import random
import re
import subprocess
import sys
from pathlib import Path

PROGRAM, METROFLIP, FOLDER = sys.argv[1:]
COMMENT = "# {what}\n# Made by tools/codes/metroflip/record.py, from Metroflip in Momentum-Apps 85b0cdb.\n"
CRASHED = "it crashed"


def quote(data):
    """As crates/golden reads it."""
    plain = {ord("\n"): "\\n", ord('"'): '\\"', ord("\\"): "\\\\"}
    return '"' + "".join(plain.get(byte) or (chr(byte) if 32 <= byte < 127 else f"\\x{byte:02X}") for byte in data) + '"'


def ask(*words, file=None):
    """The texts that it shows. None is a crash."""
    if file is not None:
        path = Path(FOLDER, ".card")
        path.write_text(file)
        words = (*words, path)
    try:
        environment = {**os.environ, "METROFLIP": METROFLIP}
        answer = subprocess.run([PROGRAM, *map(str, words)], capture_output=True, env=environment)
    finally:
        if file is not None:
            path.unlink()
    if answer.returncode < 0:
        return None
    assert answer.returncode == 0, (words, answer.stderr)
    return answer.stdout.split(b"\0")[:-1]


class Golden:
    def __init__(self, what):
        self.text = COMMENT.format(what=what)
        self.file = None

    def add(self, name, **fields):
        self.text += f"\n[{name}]\n" + "".join(f"{key}: {value}\n" for key, value in fields.items())

    def card(self, name, question, file, key="text", before=()):
        """Of a file that is almost the last one, only the lines that are not the same are written. Before are the keys of
        the texts that are not shown."""
        texts = ask(question, file=file)
        shown = {key: CRASHED}
        if texts is not None:
            shown = {other: quote(text) for other, text in zip(before, texts)}
            shown[key] = quote(b"\x0c".join(texts[len(before) :]))
        old, now = (self.file or "").splitlines(), file.splitlines()
        if len(old) == len(now) and [line.split(": ")[0] for line in old] == [line.split(": ")[0] for line in now]:
            self.text += f"\n[{name}]\n"
            self.text += "".join(f"with: {new}\n" for line, new in zip(old, now) if line != new)
            self.text += "".join(f"{key}: {value}\n" for key, value in shown.items())
        else:
            self.file = file
            self.add(name, file=quote(file.encode()), **shown)

    def write(self, name):
        Path(FOLDER, name + ".golden").write_text(self.text)


# Records, written with the bits of the standards that the three networks follow.


def number(value, bits):
    assert 0 <= value < 1 << bits, (value, bits)
    return f"{value:0{bits}b}"


def marks(count, fields):
    """Which of so many fields are there, with the first in the last bit, and then those."""
    return number(sum(1 << at for at in fields), count) + "".join(fields[at] for at in sorted(fields))


def record(bits):
    assert len(bits) <= 29 * 8, len(bits)
    return int(bits.ljust(29 * 8, "0"), 2).to_bytes(29, "big").hex(" ").upper()


def decimal(value, digits):
    return number(int(f"{value:0{digits}d}", 16), digits * 4)


def calypso(chip, environment, contracts, counters="", events=(), special=(), purse=None):
    """A file as Metroflip keeps it, with all that it asks for."""
    records = [("0002", 1, "0" * 128 + number(chip, 32)), ("2001", 1, environment)]
    records += [("2020", at + 1, contracts[at] if at < len(contracts) else "") for at in range(4)]
    records += [("2069", 1, counters)]
    records += [("2010", at + 1, events[at] if at < len(events) else "") for at in range(3)]
    records += [("2040", at + 1, special[at] if at < len(special) else "") for at in range(3)]
    if purse is not None:
        records += [("202A", 1, number(purse, 24))]
    head = "Filetype: Flipper Metroflip File\nVersion: 1\nDevice Type: Calypso\nCard Type: calypso\n"
    return head + "".join(f"AID {file} FID {at:02X}: {record(bits)}\n" for file, at, bits in records)


def intercode_environment(version=0b001_010, country=250, network=901, ends=11000, holder=0b0010):
    return (
        number(version, 6)
        + marks(7, {0: decimal(country, 3) + decimal(network, 3), 1: number(5, 8), 2: number(ends, 14)})
        + marks(8, {7: marks(12, {0: number(holder, 4), 1: number(3, 4)})})
    )


def intercode_contract(
    tariff=0, serial=None, pay=None, price=None, starts=9862, ends=None, zones=None, trips=None, sold=9861, seller=3,
    device=1234, status=1, code=4321, more=False,
):
    times = {0: number(starts, 14)}
    if ends is not None:
        times[2] = number(ends, 14)
    if zones is not None:
        times[6] = number(zones, 8)
    if trips is not None:
        times[7] = number(trips, 16)
    fields = {2: number(tariff, 16), 13: marks(9, times)}
    if serial is not None:
        fields[3] = number(serial, 32)
    if more:
        fields[1] = number(9, 8)
        fields[6] = number(33, 6)
    if pay is not None:
        fields[8] = number(pay, 11)
    if price is not None:
        fields[10] = number(price, 16)
    fields[15] = marks(4, {0: number(sold, 14), 2: number(seller, 8), 3: number(device, 16)})
    fields[16] = number(status, 8)
    fields[18] = number(code, 16)
    return marks(20, fields)


def intercode_event(
    day=10000, minute=615, transport=3, action=1, result=None, provider=3, place=(1, 4, 0), gate=None, device=None,
    line=None, mission=None, vehicle=None, contract=1,
):
    group, station, part = place
    fields = {2: number(transport << 4 | action, 8), 4: number(provider, 8)}
    fields[8] = number(group << 9 | station << 4 | part, 16)
    for at, value, bits in [
        (3, result, 8), (9, gate, 8), (10, device, 16), (11, line, 16), (13, mission, 16), (14, vehicle, 16), (25, contract, 5),
    ]:
        if value is not None:
            fields[at] = number(value, bits)
    return number(day, 14) + number(minute, 11) + marks(28, fields)


def navigo(golden):
    def card(name, contracts, events, counters="", special=(), question="saved", **environment):
        file = calypso(1234567890, intercode_environment(**environment), contracts, counters, events, special)
        golden.card(f"navigo: {name}", question, file, "pages", ["saved", "asked"] if question == "card" else [])

    month = intercode_contract(0x0000, serial=123456789, pay=0xB3, price=8640, ends=9891, zones=0b00011111)
    tickets = intercode_contract(0x5000, trips=2 << 11 | 10, pay=0x90, price=1690)
    counters = "".join(number(left << 18 | began, 24) for left, began in [(0, 0), (7, 70001), (5, 3), (63, 262143)])
    metro = intercode_event(line=1, gate=5, device=300, contract=1)
    train = intercode_event(transport=5, provider=2, place=(30, 5, 0), line=16, device=0x1234, mission=77, vehicle=4096)
    bus = intercode_event(transport=1, provider=4, place=(6, 9, 2), line=183, device=0x0300, minute=1439, contract=2)
    inspection = intercode_event(transport=3, action=4, result=0x32, line=103, device=7)
    whole = ([month, tickets], [metro, train, bus], counters, [inspection])

    # The same card three times: by radio, as Metroflip saves it, and opened again.
    card("a card in the air", *whole, question="card")
    card("a saved card", *whole)

    holders = [(0, 0b0000), (0b000_111, 0b0001), (0b001_001, 0b0010), (0b111_000, 0b0011), (9, 0b0111)]
    for version, holder in holders:
        card(f"version {version}, holder {holder}", *whole, version=version, holder=holder, ends=9000 + holder)
    first = 0b00010000
    zones = [0, *(first >> at for at in range(5)), *(first >> a | first >> b for a in range(5) for b in range(a + 1, 5))]
    for at in range(0, 16, 4):
        some = [intercode_contract(1, ends=9870 + zone, zones=zone, more=at == 4) for zone in zones[at : at + 4]]
        card(f"zones {', '.join(f'{zone:05b}' for zone in zones[at : at + 4])}", some, [metro], counters)
    pays = [0x30, 0x80, 0x90, 0xA0, 0xA4, 0xA5, 0xB3, 0xB7, 0xD0, 0xD7, 0xD9, 0x7FF]
    states = [0x00, 0x01, 0x03, 0x0D, 0x13, 0x3F, 0x58, 0x7F, 0xFF, 0x02, 0x04, 0x05]
    for at in range(0, 12, 4):
        some = [
            intercode_contract(0x1000, pay=pay, status=status, price=pay, seller=status, sold=9000 + pay, code=pay * 3)
            for pay, status in zip(pays[at : at + 4], states[at : at + 4])
        ]
        card(f"payments and states {at // 4 + 1}", some, [metro], counters)
    some = [intercode_contract(0x5000, trips=structure << 11 | left) for structure, left in [(1, 0), (2, 255), (31, 1), (0, 9)]]
    card("four counters", some, [metro], counters)

    actions = [1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 13, 15, 8, 12, 14]
    for at, transport in enumerate(range(1, 16)):
        some = [
            intercode_event(transport=transport, action=actions[at], place=(12, 3, at), line=20, device=0x0100 + at, minute=at),
            intercode_event(transport=transport, action=actions[-at], place=(0, 0, 0), provider=at, vehicle=at, gate=at),
            intercode_event(transport=transport, provider=2, place=(66, 1, 0), device=0xFFFF, mission=at, day=10000 + at),
        ]
        results = [0x00, 0x07, 0x08, 0x09, 0x0A, 0x30, 0x31, 0x32, 0x33, 0x34, 0x01, 0x10, 0x20, 0x40, 0xFF]
        special = [
            intercode_event(transport=transport, action=actions[at], result=results[at], place=(23, at, 1), line=17),
            intercode_event(transport=transport, result=results[-at], provider=2, place=(31, 2, 0), device=0x0101),
        ]
        card(f"transport {transport}", [month, tickets], some, counters, special)
    lines = [(3, 103), (3, 14), (4, 1), (4, 9), (4, 13), (4, 16), (4, 18), (4, 4), (5, 16), (5, 17), (5, 20), (2, 999)]
    for at in range(0, 12, 3):
        some = [intercode_event(transport=transport, line=line) for transport, line in lines[at : at + 3]]
        card(f"lines {', '.join(str(line) for _, line in lines[at : at + 3])}", [month], some, counters)

    # One field less in each, as a card has only those that it wants.
    bare = number(9999, 14) + number(60, 11) + marks(28, {2: number(0x31, 8), 25: number(1, 5)})
    without = intercode_event()
    card("an event with little", [marks(20, {2: number(3, 16), 15: marks(4, {0: number(9000, 14), 2: number(4, 8)})})], [bare, without])


def opus_environment(ends=11000, issuer=1, status=0, used=1, birthday=19870612, version=0b000_011):
    network = decimal(124, 3) + decimal(1, 3)
    data = marks(4, {0: number(status, 1), 2: number(used, 1)})
    return (
        number(version, 6)
        + marks(7, {0: network, 1: number(issuer, 8), 2: number(ends, 14), 3: data})
        + marks(8, {0: marks(2, {0: decimal(birthday, 8)})})
    )


def opus_contract(provider=1, tariff=0xB1, starts=9862, ends=9891, seller=4, sold=(9861, 754), inhibited=0, used=1):
    day, minute = sold
    data = {0: number(seller, 8), 2: number(day, 14), 3: number(minute, 11), 7: number(inhibited, 1), 8: number(used, 1)}
    period = marks(2, {0: number(starts, 14), 1: number(ends, 14)})
    return marks(7, {0: number(provider, 8), 1: number(tariff, 16), 2: period, 3: marks(9, data)})


def opus_event(day=10000, minute=615, result=0, provider=1, place=0xC9, line=2, contract=1, first=(10000, 600), simulated=0):
    data = {0: number(first[0], 14), 1: number(first[1], 11), 2: number(simulated, 1), 3: number(2, 4)}
    fields = {1: number(result, 8), 2: number(provider, 8), 3: number(place, 16), 4: number(line, 16), 7: number(contract, 5)}
    return number(day, 14) + number(minute, 11) + number(0, 19) + marks(9, {**fields, 8: marks(7, data)})


def opus(golden):
    def card(name, contracts, events, **environment):
        file = calypso(987654321, opus_environment(**environment), contracts, "", events)
        golden.card(f"opus: {name}", "saved", file, key="pages")

    whole = ([opus_contract()], [opus_event(), opus_event(place=0x65, line=13), opus_event(place=0x1234, line=511)])
    card("a card", *whole)
    card("another holder", *whole, ends=8000, issuer=200, status=1, used=0, birthday=20011231, version=0b111_111)
    for at, tariffs in enumerate([(0xB1, 0xB2, 0xC9, 0x1C7), (0xA34, 0xA3E, 0, 0xFFFF)]):
        some = [
            opus_contract(provider, tariff, 9000 + provider, 9100 + tariff % 256, 6 - provider, (9000, provider * 60), at, 1 - at)
            for provider, tariff in enumerate(tariffs, 1)
        ]
        some_events = [
            opus_event(9100, 1439, 255, provider, 0x65, provider, provider, (9099, 1438), 1) for provider in [2, 3, 4]
        ]
        card(f"four tickets, the {['first', 'others'][at]}", some, some_events)


def ravkav_contract(starts=9862, issuer=3, tariff=5, sold=9861, device=1234, sale=567, changes=0, version=1, more=None):
    fields = number(version, 3) + number(starts ^ 0x3FFF, 14) + number(issuer, 8) + number(tariff, 11)
    return fields + number(sold, 14) + number(device, 12) + number(sale, 10) + number(changes, 1) + marks(9, more or {})


def ravkav_event(at=864000000 // 1000, issuer=3, contract=1, area=2, kind=1, change=0, version=1, place=None, paid=None):
    fields = number(version, 3) + number(issuer, 8) + number(contract, 4) + number(area, 4) + number(kind, 4)
    fields += number(at, 30) + number(change, 1) + number(at - 60, 30) + number(0, 32)
    return fields + marks(7, place or {}) + marks(3, {0: number(0, 10) + number(9, 8) + number(paid, 16)} if paid else {})


def ravkav(golden):
    def card(name, contracts, events, purse=0, chip=87654321, issued=9000, ends=11000, version=2, number_=1000, pay=1):
        environment = number(version, 3) + decimal(376, 3) + number(3, 8) + number(number_, 26) + number(issued, 14)
        environment += number(ends, 14) + number(pay, 3) + decimal(19870612, 8)
        golden.card(f"ravkav: {name}", "saved", calypso(chip, environment, contracts, "", events, (), purse), key="pages")

    # On a whole day, as Metroflip loses up to a minute of any other time.
    day = 86400
    events = [ravkav_event(9000 * day), ravkav_event(9001 * day, 15, 2, 15, 9, 1, 7), ravkav_event(9002 * day, 25)]
    card("a card", [ravkav_contract()], events, 1500)
    card("without a name", [ravkav_contract()], events, 0, 0, 8000, 9000, 7, 67108863, 7)
    for restriction, steps in [(16, 18), (5, 63), (31, 0)]:
        more = {0: number(1, 5), 1: number(restriction, 5), 2: number(steps, 6), 3: number(9900 + steps, 14)}
        some = ravkav_contract(9000 + steps, restriction, 2047, 9001, 4095, 1023, 1, 7, more)
        card(f"with restriction {restriction}", [some], events, 16777215)
    place = {0: number(1234, 16), 1: number(480, 16), 2: number(7, 8)}
    card("with a place and a price", [ravkav_contract()], [ravkav_event(9000 * day, place=place, paid=550), *events[1:]], 5)


def networks(golden):
    known = [(56, 1), (131, 0), (131, 999), (250, 0), (250, 64), (250, 149), (250, 502), (250, 908), (250, 916), (250, 920)]
    for country, network in [*known, (250, 921), (250, 902), (56, 2), (124, 2), (724, 1)]:
        file = calypso(42, number(8, 6) + marks(7, {0: decimal(country, 3) + decimal(network, 3)}), [])
        golden.card(f"network {country}-{network}", "saved", file, key="pages")


# The tickets with a chip of ST25TB.


def intertic(golden):
    for name in ["star_example(intertic)", "star_example2(intertic)"]:
        file = Path(METROFLIP, "example_file", name + ".nfc").read_text()
        golden.card(f"intertic: {name.split('(')[0]}", "intertic", file)

    def ticket(name, authority, provider, product=0x19, uses=None, trips=7, last=0, country=0x250, nature=None):
        generator = random.Random(name)
        # Uses with a random rest, but the times are ones.
        parts = []
        for length in [128, 128] if product != 0x10 else [160, 160]:
            bits = [str(generator.getrandbits(1)) for _ in range(length)]
            for at in [10] + ([uses] if uses else []):
                bits[at : at + 11] = number(generator.randrange(1440), 11)
            if nature is not None:
                bits[30:34] = number(nature, 4)
            parts.append("".join(bits))
        sold = number(country, 12) + number(authority, 12) + number(9, 6) + number(provider, 8)
        sold = (sold + number(0, 16) + number(10500, 14)).ljust(88, "0")
        middle = number(0xFF, 8) + number(trips, 24) + number(last, 32)
        head = number(0xD0, 24) + number(0, 3) + number(product, 5)
        if product == 0x10:
            head = sold[64:88] + number(0, 3) + number(product, 5)
            bits = head + sold[:64] + parts[0][:64] + middle + parts[0][64:] + parts[1]
        else:
            bits = head + sold.ljust(128, "0") + middle + parts[0] + parts[1]
        data = int(bits.ljust(512, "0"), 2).to_bytes(64, "big")
        lines = "".join(f"Block {at}: {data[at * 4 : at * 4 + 4][::-1].hex(' ').upper()}\n" for at in range(16))
        head = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: ST25TB\nUID: D0 02 33 7B AA FB 4F 28\nST25TB Type: 512AT\n"
        golden.card(f"intertic: {name}", "intertic", head + lines + "System OTP Block: FF FF FF FF\n")

    ticket("Lyon", 0x057, 1, uses=86)
    for product in [0x10, 0x19]:
        ticket(f"Lille {product:02X}", 0x000, 5, product, 86)
        ticket(f"Reims {product:02X}", 0x078, 4, product, 85, last=1)
        ticket(f"Annecy {product:02X}", 0x502, 83, product, 70)
        ticket(f"Strasbourg {product:02X}", 0x091, 1, product, 84, trips=0xFFFFFF)
        ticket(f"Nîmes {product:02X}".replace("î", "i"), 0x913, 3, product, 48, last=1)
    ticket("a tram in Angers", 0x917, 4, uses=85, nature=1)
    ticket("a bus in Angers", 0x917, 4, uses=85, nature=4)
    ticket("Amiens", 0x006, 1, uses=86)
    ticket("a city that nobody knows", 0x999, 1)
    ticket("the other product of the same shape", 0x908, 1, 0x11, 70)
    ticket("another product", 0x908, 1, 0x01, 70)
    ticket("another country", 0x908, 1, uses=70, country=0x056)


# FeliCa.


def felica(systems):
    """Systems, each with its code and with blocks: a service, a number and 16 bytes."""
    text = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa\nUID: 01 01 0A 10 2F 1D 6C 05\nData format version: 2\n"
    text += "Manufacture id: 01 01 0A 10 2F 1D 6C 05\nManufacture parameter: 05 31 43 45 46 82 B7 FF\nIC Type: FeliCa Standard\n"
    text += f"System found: {len(systems)}\n"
    for at, (code, blocks) in enumerate(systems):
        services = sorted({service for service, _, _ in blocks})
        text += f"\n\nSystem {at:02d}: {code:04X}\n\nArea found: 1\nArea 000: | Code 0000 | Services #000-#{len(services) - 1:03d} |\n\n"
        text += f"Service found: {len(services)}\n"
        for index, service in enumerate(services):
            text += f"Service {index:03d}: | Code {service:04X} | Attrib. 0F | Public  | Random | Read Only  |\n"
        text += f"\nPublic blocks read: {len(blocks)}\n"
        for index, (service, block, data) in enumerate(blocks):
            text += f"Block {index:04X}: | Service code {service:04X} | Block index {block:02X} | Data: {data.hex(' ').upper()} |\n"
    return text


def japan(golden):
    def history(name, blocks):
        file = felica([(0x0003, [(0x090F, at, data) for at, data in enumerate(blocks)])])
        texts = ask("japan", file=file)
        assert len(texts) == len(blocks), (name, len(texts))
        golden.text += f"\n[japan: {name}]\n"
        for block, text in zip(blocks, texts):
            golden.text += f"block: {block.hex().upper()}\nis: {quote(text)}\n"

    def entry(machine, process, day=(24, 5, 6), codes=(0, 0, 0, 0), balance=1000, exit_=0, areas=0):
        year, month, date = day
        packed = year << 9 | month << 5 | date
        head = bytes([machine, process, 0, exit_]) + packed.to_bytes(2, "big") + bytes(codes)
        return head + balance.to_bytes(2, "little") + bytes([0, 0, exit_, areas])

    old = Path(METROFLIP, "example_file", "suica_example.nfc").read_text()
    golden.add("japan: a file of the time before", file=quote(old.encode()), text=quote(b"\x0c".join(ask("japan", file=old))))

    machines = [0x03, 0x04, 0x05, 0x07, 0x08, 0x09, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1C, 0x1D, 0x1F]
    machines += [0x20, 0x21, 0x22, 0x24, 0x34, 0x35, 0x36, 0xC7, 0xC8]
    codes = (0x25, 0x01, 0xE3, 0x03)
    history("machines", [entry(machine, 0x01, (at, at % 12 + 1, at + 1), codes, at * 999) for at, machine in enumerate(machines)])
    processes = [0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x0D, 0x0F, 0x11, 0x13, 0x14, 0x1F, 0x23, 0x46, 0x48, 0x49, 0x4A, 0x4B]
    history("processes", [entry(machine, process, codes=codes) for process in processes for machine in [0x16, 0xC8]])
    some = [entry(0x16, 0x01, codes=codes, exit_=1), entry(0xC7, 0x46, codes=(0xBF, 0x7F, 0xAB, 0xCD), balance=65535)]
    history("one end, and the ends of numbers", some)

    # Stations out of all lists, two to a trip, and some that are on none.
    generator = random.Random(3)
    stations = []
    for path in sorted(Path(METROFLIP, "files/suica").rglob("line_*.txt")):
        area = int(re.search(r"Area(\d)", str(path)).group(1))
        lines = [line.split(",") for line in path.read_text().splitlines() if line.startswith("0x")]
        for line in generator.sample(lines, min(3, len(lines))):
            stations.append((area, int(line[0], 16), int(line[1], 16)))
        stations.append((area, int(path.stem[-2:], 16), 0xFE))
    generator.shuffle(stations)
    for start in range(0, len(stations) - 1, 40):
        some = stations[start : start + 40]
        trips = [
            entry(0x16, 0x01, codes=(*a[1:], *b[1:]), areas=a[0] << 6 | b[0] << 4) for a, b in zip(some[::2], some[1::2])
        ]
        history(f"stations {start // 40 + 1}", trips)


def octopus(golden):
    for balance in [0, 349, 350, 351, 499, 500, 1234, 65535]:
        block = bytes(2) + balance.to_bytes(2, "big") + bytes(12)
        golden.card(f"octopus: {balance}", "octopus", felica([(0x8008, [(0x0117, 0, block)])]))


# Cards of ISO14443-4.


def others(golden):
    def desfire(name, data):
        head = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: Mifare DESFire\nUID: 04 11 22 33 44 55 80\nATQA: 03 44\nSAK: 20\n"
        head += "T0: 75\nTA(1): 77\nTB(1): 81\nTC(1): 02\nT1...Tk: 80\n"
        head += "PICC Version: 04 01 01 01 00 18 05 04 01 01 02 01 11 05 04 11 22 33 44 55 80 00 11 22 33 44 01 21\n"
        head += "PICC Free Memory: 7424\nPICC Change Key ID: 00\nPICC Config Changeable: true\nPICC Free Create Delete: false\n"
        head += "PICC Free Directory List: true\nPICC Key Changeable: true\nPICC Flags: 00\nPICC Max Keys: 01\nPICC Key 0 Version: 00\n"
        head += "Application Count: 2\nApplication IDs: 00 40 78 FF FF FF\n"
        keys = [
            "Change Key ID: 00", "Config Changeable: false", "Free Create Delete: false", "Free Directory List: true",
            "Key Changeable: false", "Flags: 00", "Max Keys: 01", "Key 0 Version: 00",
        ]
        content = [
            "File IDs: 08", "File 8 Type: 00", "File 8 Communication Settings: 00", "File 8 Access Rights: 0F EE",
            f"File 8 Size: {len(data)}", f"File 8: {data.hex(' ').upper()}",
        ]
        head += "".join(f"Application 004078 {line}\n" for line in keys)
        head += "".join(f"Application ffffff {line}\n" for line in keys + content)
        golden.card(f"nol: {name}", "nol", head)

    generator = random.Random(5)
    desfire("a file that is too short", bytes(63))
    for name, serial in [("a card", 1234567890), ("the smallest", 0), ("the largest", 4294967295), ("another", 30200400)]:
        bits = number(generator.getrandbits(61), 61) + number(serial, 32) + number(generator.getrandbits(419), 419)
        desfire(name, int(bits, 2).to_bytes(64, "big"))

    for name, history in [("a card", "2A 26 01 02 03 04 11 22 33 44"), ("a large number", "2A 26 FF FF FF FE")]:
        length = 2 + 3 + len(history.split())
        text = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: ISO14443-4A\nUID: 04 11 22 33\nATQA: 00 04\nSAK: 20\n"
        text += f"T0: 75\nTA(1): 77\nTB(1): 81\nTC(1): 02\nT1...Tk: {history}\n"
        assert length < 20
        golden.card(f"tmobilitat: {name}", "tmobilitat", text)

    for name, answers in [
        ("a card", ["9000", "000030399000"]),
        ("a full card", ["9000", "0007A1209000"]),
        ("a select with an answer", ["6F0084009000", "000000009000"]),
        ("another card", ["6A82"]),
        ("no balance", ["9000", "6D00"]),
        ("a short balance", ["9000", "30399000"]),
    ]:
        asked, text = ask("tmoney", *answers)
        golden.add(f"tmoney: {name}", asked=asked.decode(), answers=" ".join(answers), text=quote(text))


def tables(golden):
    for table in ["opus-provider", "opus-line", "navigo-provider", "navigo-tariff", "ravkav-issuer", "city", "system"]:
        golden.add(table, text=quote(b"\n".join(ask("names", table))))

    # Stations out of all lists, and some that are on none.
    generator = random.Random(4)
    for kind, transport in [("metro", 3), ("tram", 4), ("train", 5)]:
        places = []
        for path in sorted(Path(METROFLIP, "files/navigo/stations", kind).iterdir()):
            group = int(path.stem.split("_")[1])
            if group > 127:
                continue
            lines = [line.split(",") for line in path.read_text().splitlines() if line.count(",") >= (1 if kind == "metro" else 2)]
            for line in generator.sample(lines, min(3, len(lines))):
                part = 0 if kind == "metro" else int(line[1])
                if int(line[0]) < 32 and part < 16:
                    places.append((group, int(line[0]), part))
        places += [(generator.randrange(80), generator.randrange(32), generator.randrange(16)) for _ in range(20)]
        words = [str(number_) for place in places for number_ in (transport, *place)]
        names = ask("stations", *words)
        assert len(names) == len(places)
        text = b"\n".join("{} {} {} ".format(*place).encode() + name for place, name in zip(places, names))
        golden.add(f"{kind}-station", text=quote(text))


golden = Golden("What Metroflip shows of cards of Calypso, page by page.")
navigo(golden)
opus(golden)
ravkav(golden)
networks(golden)
golden.write("metroflip-calypso")

golden = Golden("What Metroflip shows of all other cards.")
intertic(golden)
japan(golden)
octopus(golden)
others(golden)
golden.write("metroflip")

golden = Golden("The names that Metroflip has for numbers: all of the short tables, and some of the stations.")
tables(golden)
golden.write("metroflip-names")
