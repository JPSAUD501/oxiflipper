#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Makes the packages of this folder with Momentum's own scripts, for the test that reads them.

    pip install heatshrink2==0.15.0 colorlog pillow
    make.py .reference/momentum/scripts OUT

The firmware and the updater in them are made up, and small. How they are packed is not.
"""

import os
import random
import sys
import tempfile

scripts, out = map(os.path.abspath, sys.argv[1:3])
sys.path.insert(0, scripts)

import assets  # noqa: E402
import bin2dfu  # noqa: E402
import update  # noqa: E402
from flipper.assets.tarball import compress_tree_tarball  # noqa: E402

# It would draw the pictures of the first start, which this package has not.
update.SlideshowMain = lambda **_: lambda _: 0

random.seed(7)
work = tempfile.mkdtemp()


def put(path, data):
    path = os.path.join(work, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as file:
        file.write(data)
    return path


firmware = (0x2003_0000).to_bytes(4, "little") + (0x0800_0201).to_bytes(4, "little") + random.randbytes(9000)
image = put("firmware.bin", firmware)
dfu = os.path.join(work, "firmware.dfu")
bin2dfu.Main(no_exit=True)(["-i", image, "-o", dfu, "-a", "0x08000000", "-l", "Flipper Zero F7"])
stage = put("updater.bin", random.randbytes(700))

put("resources/infrared/assets/tv.ir", b"Filetype: IR library file\nVersion: 1\n# Model\n" * 40)
put("resources/apps/Games/snake.fap", random.randbytes(5000))
put("resources/apps_data/a folder with a name that is long/and one more in it/of thirty letters/empty.txt", b"")
put("resources/nfc/" + "a" * 60 + ".nfc", b"Filetype: Flipper NFC device\n")
resources = os.path.join(work, "resources")
assets.Main(no_exit=True)(["manifest", resources, "--timestamp", "1766620800"])

folder = os.path.join(out, "package")
options = os.path.join(scripts, "ob.data")
code = update.Main(no_exit=True)(
    ["generate", "-d", folder, "-v", "mntm-test", "-t", "f7", "--dfu", dfu, "--stage", stage]
    + ["-r", resources, "--obdata", options]
)
assert code == 0, code
compress_tree_tarball(resources, os.path.join(out, "resources.ths"))
with open(os.path.join(out, "firmware.bin"), "wb") as file:
    file.write(firmware)
