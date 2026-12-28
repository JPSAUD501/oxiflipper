#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Records what Momentum's packer of themes makes of a few themes, for the tests of `crates/themes`.

    pip install Pillow==11.3.0 heatshrink2==0.13.0
    tools/oracle/packer.py MOMENTUM [THEMES PACKED]

It runs `pack` of `scripts/asset_packer.py` itself, and writes `crates/golden/recorded/packs/packer.golden`. Every drawing is
made up here, line by line, and nothing of the packs of others is in it. With two more folders it only packs what is in the
first one to the second, for a comparison that stays out of git.
"""

import importlib.util
import pathlib
import struct
import sys
import tempfile
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
RECORDED = ROOT / "crates/golden/recorded/packs"
COMMENT = """\
# The answers of Momentum mntm-012 (e1784e7), GPL-3.0, to themes that were made up by us.
# Made by tools/oracle/packer.py, which runs scripts/asset_packer.py with Pillow 11.3.0 and heatshrink2 0.13.0. Do not edit.
"""

# The kinds of color of a PNG, and how many numbers each dot has.
GRAY, RGB, PALETTE, GRAY_ALPHA, RGBA = 0, 2, 3, 4, 6
NUMBERS = {GRAY: 1, RGB: 3, PALETTE: 1, GRAY_ALPHA: 2, RGBA: 4}


def png(width, height, dot, kind=GRAY, bits=1, palette=None, clear=None):
    """`dot` gives the number of a dot, or its numbers."""
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        row, count = 0, 0
        for x in range(width):
            numbers = dot(x, y)
            for number in numbers if NUMBERS[kind] > 1 else [numbers]:
                row, count = row << bits | number, count + bits
        spare = -count % 8
        rows += (row << spare).to_bytes((count + spare) // 8, "big")

    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    parts = [chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, bits, kind, 0, 0, 0))]
    if palette:
        parts.append(chunk(b"PLTE", bytes(palette)))
    if clear:
        parts.append(chunk(b"tRNS", bytes(clear)))
    parts += [chunk(b"IDAT", zlib.compress(bytes(rows), 9)), chunk(b"IEND", b"")]
    return b"\x89PNG\r\n\x1a\n" + b"".join(parts)


def noise(x, y):
    """A dot that nobody can foresee, and always the same one."""
    return zlib.crc32(bytes([x, y])) >> 7 & 1


def frame(width, height):
    return lambda x, y: 0 if x in (0, width - 1) or y in (0, height - 1) else 1


def bar(at):
    return lambda x, y: 0 if x // 4 == at else 1


def lines(*all_of_them, end="\n"):
    return (end.join(all_of_them) + end).encode()


def as_c(name, font):
    """A font as the tools of u8g2 write it, with every byte that is no letter in octal."""
    plain = set(range(0x20, 0x7F)) - set(b'"\\?0123456789')
    text = "".join(chr(byte) if byte in plain else f"\\{byte:o}" for byte in font)
    # A digit after a short number would be part of it, so those are numbers too. Lines are cut where no number is.
    parts, line = [], ""
    for piece in text.replace("\\", "\n\\").split("\n"):
        if len(line) + len(piece) > 70:
            parts.append(line)
            line = ""
        line += piece
    parts.append(line)
    body = "\n".join(f'  "{part}"' for part in parts)
    head = "/*\n  Fontname: made up\n  Glyphs: 4/4\n*/\n"
    return f'{head}const uint8_t {name}[{len(font) + 1}] U8G2_FONT_SECTION("{name}") = \n{body};\n'.encode()


def font():
    """The small one that the oracle made up."""
    text = (RECORDED / "letters.golden").read_text()
    return bytes.fromhex(next(line[6:] for line in text.splitlines() if line.startswith("font: ")))


def bm(byte, count):
    return bytes([0]) + bytes([byte]) * count


META = [
    "Filetype: Flipper Animation", "Version: 1", "", "Width: 32", "Height: 16", "Passive frames: 2", "Active frames: 1",
    "Frames order: 0 1 2", "Active cycles: 1", "Frame rate: 2", "Duration: 3600", "Active cooldown: 7", "", "Bubble slots: 1",
    "", "Slot: 0", "X: 2", "Y: 3", "Text: Hi", "AlignH: Left", "AlignV: Bottom", "StartFrame: 2", "EndFrame: 2",
]  # fmt: skip


def manifest(*names):
    entry = ["Min butthurt: 0", "Max butthurt: 14", "Min level: 1", "Max level: 30", "Weight: 3"]
    entries = [line for name in names for line in ["", f"Name: {name}", *entry]]
    return ["Filetype: Flipper Animation Manifest", "Version: 1", *entries]


def themes():
    walk = {f"Anims/Walk/frame_{at}.png": png(32, 16, bar(at)) for at in range(3)}
    yield "all that a theme can have", {
        "Anims/manifest.txt": lines(*manifest("Walk", "Deep/Swim", "L1_NoSd_128x49", "Gone"), end="\r\n"),
        "Anims/Walk/meta.txt": lines(*META, end="\r\n"),
        **walk,
        "Anims/Walk/notes.txt": b"for me\n",
        "Anims/Walk/other.png": png(8, 8, noise),
        "Anims/Deep/Swim/meta.txt": lines(*META),
        **{f"Anims/Deep/Swim/frame_{at}.bm": bm(at, 64) for at in range(3)},
        "Anims/Unlisted/meta.txt": lines(*META),
        "Icons/Archive/dir_10px.png": png(10, 10, frame(10, 10)),
        "Icons/Archive/ready.bmx": struct.pack("<II", 8, 2) + bm(0x81, 2),
        "Icons/Archive/both.png": png(8, 2, bar(0)),
        "Icons/Archive/both.bmx": struct.pack("<II", 8, 2) + bm(0xFF, 2),
        "Icons/Archive/two.dots.png": png(9, 3, bar(1)),
        "Icons/Archive/.hidden.png": png(8, 8, noise),
        "Icons/Archive/readme.txt": b"for me\n",
        "Icons/Moving/Turns_8x8/frame_rate": b" 4\n",
        **{f"Icons/Moving/Turns_8x8/frame_{at:02}.png": png(8, 8, bar(at % 2)) for at in range(12)},
        "Icons/Moving/Ready_8x2/meta": struct.pack("<IIII", 8, 2, 3, 2),
        "Icons/Moving/Ready_8x2/frame_00.bm": bm(1, 2),
        "Icons/Moving/Ready_8x2/frame_01.bm": bm(2, 2),
        "Icons/Moving/Mixed_8x2/frame_rate": b"1",
        "Icons/Moving/Mixed_8x2/a.png": png(8, 2, bar(0)),
        "Icons/Moving/Mixed_8x2/a.bm": bm(9, 2),
        "Icons/Moving/Mixed_8x2/b.bm": bm(7, 2),
        "Icons/Moving/Still_8x2/a.png": png(8, 2, bar(0)),
        "Icons/loose.png": png(8, 2, bar(0)),
        "Fonts/Primary.c": as_c("made_up", font()),
        "Fonts/Secondary.u8f": font(),
        "Fonts/Keyboard.c": as_c("made_up", font()).replace(b"\n", b"\r\n"),
        "Fonts/Keyboard.u8f": b"another one",
        "Fonts/readme.txt": b"for me\n",
        "readme.txt": b"for me\n",
    }

    slope = lambda x, y: (x * 9 + y * 3) % 256
    colors = lambda x, y: (x * 8 % 256, y * 16 % 256, (x + y) * 5 % 256)
    palette = [0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 127, 127, 127, 128, 128, 128, 200, 90, 30]
    yield "every kind of color", {
        f"Icons/Colors/{name}.png": picture
        for name, picture in {
            "gray_1": png(29, 13, noise),
            "gray_2": png(29, 13, lambda x, y: (x + y) % 4, bits=2),
            "gray_4": png(29, 13, lambda x, y: (x + y) % 16, bits=4),
            "gray_8": png(32, 16, slope, bits=8),
            "middle": png(5, 3, lambda x, y: 127 + x % 3, bits=8),
            "gray_alpha": png(32, 16, lambda x, y: (slope(x, y), 255 * (x % 2)), GRAY_ALPHA, 8),
            "rgb": png(32, 16, colors, RGB, 8),
            "rgb_16": png(32, 16, lambda x, y: [257 * part for part in colors(x, y)], RGB, 16),
            "rgba": png(32, 16, lambda x, y: (*colors(x, y), 8 * x), RGBA, 8),
            "clear": png(8, 8, lambda x, y: (0, 0, 0, 255 * (x == y)), RGBA, 8),
            "clear_white": png(8, 8, lambda x, y: (0, 0, 0, 255) if x == y else (255, 255, 255, 0), RGBA, 8),
            "palette_1": png(8, 8, lambda x, y: int(x == y), PALETTE, 1, palette[:6]),
            "palette_4": png(29, 13, lambda x, y: (x + y) % 8, PALETTE, 4, palette),
            "palette_8": png(29, 13, lambda x, y: (x + y) % 8, PALETTE, 8, palette, clear=[0, 255, 128]),
        }.items()
    }

    # What is packed and what stays plain, how far back a repeat is looked for, and what comes before the first byte.
    yield "large and small pictures", {
        f"Icons/Sizes/{name}.png": png(width, height, dot)
        for name, width, height, dot in [
            ("noise", 128, 64, noise),
            ("dark", 128, 64, lambda x, y: 0),
            ("light", 128, 64, lambda x, y: 1),
            ("stripes", 128, 64, lambda x, y: y % 3 // 2),
            ("half_noise", 128, 64, lambda x, y: noise(x, y) if x < 64 else 1),
            ("again_after_16_rows", 128, 64, lambda x, y: noise(x, y % 16)),
            ("again_after_17_rows", 128, 64, lambda x, y: noise(x, y % 17)),
            ("light_and_noise", 128, 64, lambda x, y: 1 if y < 20 else noise(x // 2, y // 3)),
            ("circle", 97, 61, lambda x, y: int((x - 48) ** 2 + (y - 30) ** 2 > 700)),
            ("one", 1, 1, lambda x, y: 0),
            ("light_10", 10, 10, lambda x, y: 1),
            ("tall", 1, 64, lambda x, y: 0),
            ("beyond", 200, 90, lambda x, y: int((x + y) % 40 > 3)),
        ]
    }


def hexed(files):
    return "".join(f"{key}: {path} {content.hex().upper()}\n" for key, path, content in files)


def read(folder):
    return {path.relative_to(folder).as_posix(): path.read_bytes() for path in folder.rglob("*") if path.is_file()}


def main():
    momentum = pathlib.Path(sys.argv[1])
    script = momentum / "scripts/asset_packer.py"
    spec = importlib.util.spec_from_file_location("asset_packer", script)
    packer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(packer)
    silent = lambda *_: None
    if len(sys.argv) == 4:
        return packer.pack(sys.argv[2], sys.argv[3], silent)

    text = COMMENT
    for name, files in themes():
        with tempfile.TemporaryDirectory() as folder:
            folder = pathlib.Path(folder)
            for path, content in files.items():
                path = folder / "in/Made" / path
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content)
            packer.pack(folder / "in", folder / "out", silent)
            packed = read(folder / "out/Made")
            # What it made is a theme too, and stays as it is.
            packer.pack(folder / "out", folder / "again", silent)
            assert read(folder / "again/Made") == packed, name
        text += f"\n[{name}]\n" + hexed(("file", *file) for file in sorted(files.items()))
        text += hexed(("packed", *file) for file in sorted(packed.items()))
    (RECORDED / "packer.golden").write_text(text)


main()
