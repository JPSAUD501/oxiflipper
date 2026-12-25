#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Takes what the Icon Editor types on this computer, and writes the files.

    receive.py text NAME      C code or an XBM, to the file NAME
    receive.py bin [NAME]     one picture, a PNG or a BMX
    receive.py anim [NAME]    an animation: the folder NAME, with a PNG for each frame and their speed

Start it, keep its window in front, and then type from the Flipper. Without a NAME, type the name from the Flipper
first. A file or a folder that is there already is never replaced. It needs nothing but Python 3.
"""

import contextlib
import pathlib
import re
import struct
import sys
import zlib

try:
    import termios
except ImportError:
    # Windows has none.
    termios = None

PNG = b"\x89PNG\r\n\x1a\n"


class Refused(Exception):
    """What came is not what was asked for. Its text is for the person."""


@contextlib.contextmanager
def long_lines():
    """A terminal hands over 4,096 letters at most when it edits a line by itself, and shows all that is typed."""
    if termios is None or not sys.stdin.isatty():
        yield
        return
    before, now = termios.tcgetattr(sys.stdin), termios.tcgetattr(sys.stdin)
    now[3] &= ~(termios.ICANON | termios.ECHO)
    termios.tcsetattr(sys.stdin, termios.TCSADRAIN, now)
    try:
        yield
    finally:
        termios.tcsetattr(sys.stdin, termios.TCSADRAIN, before)


def part(lines):
    """The lines up to an empty one. Those that are empty before the first do not count."""
    found = []
    for line in lines:
        line = line.rstrip("\r\n")
        if line:
            found.append(line)
        elif found:
            return found
    if not found:
        raise Refused("Nothing more was typed.")
    return found


def name_from(lines, given):
    name = given or "".join(part(lines)).strip()
    if not name or name in (".", "..") or re.search(r'[/\\:*?"<>|\x00-\x1f]', name):
        raise Refused(f"This is not a name for a file: {name!r}")
    return name


def bytes_from(lines):
    text = "".join(part(lines))
    try:
        return bytes.fromhex(text)
    except ValueError:
        raise Refused("This is not a picture. Is the keyboard of this computer set to English (US)?") from None


def check_png(picture):
    """Each piece of it has a sum, so a letter that was lost is found."""
    at = len(PNG)
    kind = b""
    while at < len(picture) and kind != b"IEND":
        length = int.from_bytes(picture[at : at + 4], "big")
        kind, end = picture[at + 4 : at + 8], at + 8 + length
        if zlib.crc32(picture[at + 4 : end]).to_bytes(4, "big") != picture[end : end + 4]:
            break
        at = end + 4
    else:
        if kind == b"IEND" and at == len(picture):
            return
    raise Refused("Some of the picture was lost on the way. Type it again.")


def ending_of(picture):
    if picture.startswith(PNG):
        check_png(picture)
        return ".png"
    if len(picture) > 9:
        width, height = struct.unpack("<II", picture[:8])
        rows = (width + 7) // 8 * height
        packed = picture[8] == 1 and int.from_bytes(picture[10:12], "little") == len(picture) - 12
        if packed or (picture[8] == 0 and rows == len(picture) - 9):
            return ".bmx"
    raise Refused("This is neither a PNG nor a BMX, or some of it was lost on the way. Type it again.")


def write(path, content):
    try:
        with open(path, "xb") as file:
            file.write(content)
    except FileExistsError:
        raise Refused(f"{path} is there already. Move it away, or give another name.") from None
    print(f"{path}: {len(content)} bytes")


def receive_text(lines, given):
    if not given:
        raise Refused("C code and XBM need a name for the file: receive.py text NAME")
    name = name_from(lines, given)
    print("Type the picture now.", flush=True)
    write(pathlib.Path(name), ("\n".join(part(lines)) + "\n").encode())


def receive_bin(lines, given):
    print("Type the picture now." if given else "Type its name, and then the picture.", flush=True)
    name = name_from(lines, given)
    picture = bytes_from(lines)
    ending = ending_of(picture)
    write(pathlib.Path(name if name.lower().endswith(ending) else name + ending), picture)


def receive_anim(lines, given):
    print("Type the picture now." if given else "Type its name, and then the picture.", flush=True)
    name = name_from(lines, given)
    frames = []
    while (piece := part(lines)) != ["frame_rate"]:
        frames.append(bytes_from(piece))
        if ending_of(frames[-1]) != ".png":
            raise Refused("An animation comes as PNG.")
    # Whatever puts each digit on a line of its own means the same number.
    rate = "".join(part(lines))
    if not frames or not rate.isdecimal():
        raise Refused("Some of the animation was lost on the way. Type it again.")
    folder = pathlib.Path(name)
    try:
        folder.mkdir()
    except FileExistsError:
        raise Refused(f"{folder} is there already. Move it away, or give another name.") from None
    digits = len(str(len(frames)))
    for number, frame in enumerate(frames):
        write(folder / f"A_{name}_{number:0{digits}}.png", frame)
    write(folder / "frame_rate", rate.encode())


def main():
    ways = {"text": receive_text, "bin": receive_bin, "anim": receive_anim}
    if len(sys.argv) not in (2, 3) or sys.argv[1] not in ways:
        sys.exit(__doc__.strip())
    try:
        with long_lines():
            ways[sys.argv[1]](iter(sys.stdin.readline, ""), sys.argv[2] if len(sys.argv) == 3 else None)
    except Refused as why:
        sys.exit(str(why))
    except KeyboardInterrupt:
        sys.exit("\nNothing was written.")


if __name__ == "__main__":
    main()
