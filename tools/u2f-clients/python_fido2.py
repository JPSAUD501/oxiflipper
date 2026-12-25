# SPDX-License-Identifier: GPL-3.0-only
"""Registers with our key and signs in, as a site and a browser with python-fido2 do."""

import os
import struct
import sys
import time
from dataclasses import dataclass

from fido2.client import ClientError, DefaultClientDataCollector, Fido2Client
from fido2.ctap1 import Ctap1
from fido2.hid import CTAPHID, CtapHidDevice
from fido2.hid.base import CtapHidConnection, HidDescriptor
from fido2.server import Fido2Server


@dataclass
class Pipes(CtapHidConnection):
    to: int
    source: int

    def write_packet(self, data):
        os.write(self.to, struct.pack("<II", 4, 64) + data)

    def read_packet(self):
        while True:
            os.write(self.to, struct.pack("<II", 5, 0))
            _, length = struct.unpack("<II", os.read(self.source, 8))
            if length:
                return os.read(self.source, length)
            time.sleep(0.001)

    def close(self):
        pass


def main(key):
    pipes = Pipes(os.open(key + "-in", os.O_RDWR), os.open(key + "-out", os.O_RDWR))
    descriptor = HidDescriptor(key, 0x0483, 0x5741, 64, 64, "U2F Token", None)
    device = CtapHidDevice(descriptor, pipes)
    device.call(CTAPHID.WINK)
    assert device.ping(bytes(range(256)) * 20) == bytes(range(256)) * 20
    assert Ctap1(device).get_version() == "U2F_V2"

    origin = "https://github.com"
    client = Fido2Client(device, DefaultClientDataCollector(origin))
    server = Fido2Server({"id": "github.com", "name": "Test"}, attestation="direct")
    user = {"id": b"person", "name": "A person"}

    options, state = server.register_begin(user, user_verification="discouraged")
    registered = server.register_complete(state, client.make_credential(options.public_key))
    credentials = [registered.credential_data]

    # The same one a second time is refused, after a touch.
    options, _ = server.register_begin(user, credentials, user_verification="discouraged")
    try:
        client.make_credential(options.public_key)
        sys.exit("it registered twice")
    except ClientError as error:
        assert error.code == ClientError.ERR.DEVICE_INELIGIBLE, error

    for count in 1, 2:
        options, state = server.authenticate_begin(credentials, user_verification="discouraged")
        answer = client.get_assertion(options.public_key).get_response(0)
        server.authenticate_complete(state, credentials, answer)
        assert answer.response.authenticator_data.counter == count
    print("python-fido2 is content")


main(sys.argv[1])
