#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes the bytes in crates/protocol/tests/old_messages.txt, with the definitions of Momentum and not with ours.

    git clone https://github.com/Next-Flip/flipperzero-protobuf definitions
    git -C definitions checkout ea4f185f5eaa265955c520eae2832887ee6aa5e4   # what mntm-012 pins
    scripts/old-messages.py definitions

It needs `protoc`, or a `PROTOC` that runs it.
"""

import os
import pathlib
import re
import shlex
import subprocess
import sys

MESSAGES = pathlib.Path(__file__).resolve().parent.parent / "crates/protocol/tests/old_messages.txt"


def main() -> None:
    definitions = pathlib.Path(sys.argv[1])
    protoc = shlex.split(os.environ.get("PROTOC", "protoc"))
    command = [*protoc, f"--proto_path={definitions}", "--encode=PB.Main", str(definitions / "flipper.proto")]

    lines, message = [], None
    seen = set()
    for line in MESSAGES.read_text().splitlines():
        if line.startswith("=") and message is not None:
            encoded = subprocess.run(command, input=message.encode(), capture_output=True, check=True).stdout
            lines.append(f"= {(length(len(encoded)) + encoded).hex()}")
            message = None
            continue
        if line and not line.startswith("#"):
            message = line
            seen.update(re.findall(r"\b([a-z0-9_]+) \{", line.split("{")[0] + "{"))
        lines.append(line)

    content = re.search(r"oneof content \{(.*?)\n    \}", (definitions / "flipper.proto").read_text(), re.S)
    known = set(re.findall(r"([a-z0-9_]+) = \d+;", content.group(1)))
    if missing := known - seen:
        sys.exit(f"no message for {', '.join(sorted(missing))}")
    MESSAGES.write_text("\n".join(lines) + "\n")


def length(number: int) -> bytes:
    """As a varint: seven bits in each byte."""
    encoded = bytearray()
    while number >= 0x80:
        encoded.append(number & 0x7F | 0x80)
        number >>= 7
    return bytes([*encoded, number])


main()
