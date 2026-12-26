#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes crates/golden/recorded/apps/totp.golden, which our Authenticator is compared with.

    python3 tools/codes/totp/record.py MOMENTUM_APPS crates/golden/recorded/apps

MOMENTUM_APPS is a clone of github.com/Next-Flip/Momentum-Apps at 85b0cdb4e7dec08d16db6ceea3ec3fc5078bedb4, with its
wolfSSL. It needs gcc, and openssl for the AES that the chip does. totp.c says what it asks. The secrets are made up.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).parent
COMMENT = """# Codes, secrets and locks of Authenticator. tools/codes/totp/totp.c says what the secure keys are.
# Made by tools/codes/totp/record.py, from Momentum-Apps 85b0cdb.
"""
HEADERS = ["furi.h", "furi_hal_crypto.h", "furi_hal_random.h", "furi_hal_version.h", "furi/core/string.h"]
SOURCES = ["services/totp/totp.c", "lib/base32/base32.c", "lib/polyfills/memset_s.c"]
SOURCES += [f"services/crypto/crypto_v{version}.c" for version in (1, 2, 3)]
SOURCES += [f"lib/wolfssl/wolfcrypt/src/{name}.c" for name in ("pwdbased", "hmac", "hash", "sha", "sha256", "sha512")]
ALGORITHMS = ["sha1", "sha256", "sha512", "steam"]


def build(app, place):
    for name in HEADERS:
        (place / name).parent.mkdir(parents=True, exist_ok=True)
        (place / name).write_text('#include "firmware.h"\n')
    # The two functions of the worker that turn a number into a code. They are static, and the rest wants threads.
    worker = (app / "workers/generate_totp_code/generate_totp_code.c").read_text()
    code = worker[worker.index("static const char STEAM") : worker.index("static void generate_totp_code(")]
    (place / "code.h").write_text('#include "services/convert/convert.h"\n' + code)
    program = place / "totp"
    folders = [place, HERE, app, app / "lib/polyfills", app / "lib/wolfssl", app / "config/wolfssl"]
    flags = ["-std=gnu11", "-O1", "-w", "-DHAVE_CONFIG_H", "-DTOTP_OBSOLETE_CRYPTO_V1_COMPATIBILITY_ENABLED"]
    files = [HERE / "totp.c", *(app / source for source in SOURCES)]
    subprocess.run(["gcc", *flags, *(f"-I{folder}" for folder in folders), *files, "-lm", "-o", program], check=True)
    return program


def spaced(text):
    return " ".join(text[at : at + 2] for at in range(0, len(text), 2)).upper()


def main(apps, folder):
    rfc = b"12345678901234567890".hex()
    longer = b"1234567890" * 7 + b"longer than a block, so that it is hashed first" + b"1234567890" * 3
    short, block = b"seven!!".hex(), b"sixteen letters!".hex()
    cases = []
    for at, algorithm in enumerate(ALGORITHMS):
        for digits, secret, counter in [(6, rfc, 0), (8, longer.hex(), 5), (5, short, 2**40 + 7)]:
            fields = {"algorithm": algorithm, "digits": digits, "counter": counter, "secret": spaced(secret)}
            cases.append((f"count {algorithm} {digits}", fields, f"count {at} {digits} {counter} {secret}", ["code"]))
    times = [(0, 30, 59), (0, 30, 1_234_567_890), (-3, 30, 1_234_567_890), (5.75, 60, 1_798_209_120), (-3.5, 15, 2**32 - 1)]
    for at, (zone, seconds, time) in enumerate(times):
        fields = {"zone": f"{zone:.6f}", "seconds": seconds, "time": time, "secret": spaced(rfc)}
        cases.append((f"time {at}", fields, f"time 0 8 {seconds} {zone} {time} {rfc}", ["code"]))
    texts = ["JBSWY3DPEHPK3PXP", "jbsw y3dp-ehpk\t3pxp", "O0L1B8", "JBSWY3D", "JBSWY3DP=", "9", "MFRGG9", "A"]
    for text in texts:
        said = text.replace("\t", "\\t")
        cases.append((f"base32 {said}", {"text": f'"{said}"'}, f"base32 {text}", ["secret"]))
    pins = {"no PIN": "-", "a short PIN": "02080b05", "a long PIN": "0208" * 8}
    salt = "5d3a91c4e7720b18f64f8893a1d2067e"
    for scheme, slot in [(1, 2), (2, 12), (3, 12), (3, 40)]:
        for name, pin in pins.items():
            for secret in (short, block, rfc):
                fields = {"scheme": scheme, "slot": slot, "pin": spaced(pin), "salt": spaced(salt), "secret": spaced(secret)}
                case = f"lock {scheme} in {slot} with {name}, {len(secret) // 2} bytes"
                cases.append((case, fields, f"lock {scheme} {slot} {pin} {salt} {secret}", ["mark", "locked"]))

    with tempfile.TemporaryDirectory() as place:
        place = Path(place)
        program = build(apps.resolve() / "totp", place)
        lines = "".join(f"{question}\n" for _, _, question, _ in cases)
        answers = subprocess.run([program], input=lines, capture_output=True, check=True, text=True, cwd=place).stdout
    out = [COMMENT]
    for (name, fields, _, keys), answer in zip(cases, answers.splitlines(), strict=True):
        fields = fields | dict(zip(keys, answer.split("|"), strict=True))
        out.append(f"\n[{name}]\n" + "".join(f"{key}: {value}\n" for key, value in fields.items()))
    (folder / "totp.golden").write_text("".join(out))


if __name__ == "__main__":
    main(*(Path(argument) for argument in sys.argv[1:]))
