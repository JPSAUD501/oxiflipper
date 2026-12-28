#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Writes the two sounds that come with WAV Player. They are made here, out of nothing but sines, so they are ours.

    python3 tools/codes/wav_samples.py apps/wav-player/files
"""

import math
import sys
import wave
from pathlib import Path

RATE = 8_000
# How high each part of a bell is, how loud, and in how many seconds it falls to a third.
BELL = [(1.0, 0.6, 0.30), (2.0, 0.25, 0.18), (2.76, 0.15, 0.08)]


def bell(pitch, at):
    return sum(loud * math.exp(-at / fades) * math.sin(math.tau * pitch * part * at) for part, loud, fades in BELL)


def ding_dong(at):
    return 0.7 * sum(bell(pitch, at - begins) for pitch, begins in [(1318.5, 0.0), (1046.5, 0.4)] if at >= begins)


def bip_bip(at):
    at %= 0.25
    # It begins and ends softly, or each end would be a click.
    edge = min(at, 0.12 - at) / 0.005
    return 0.8 * min(edge, 1.0) * math.sin(math.tau * 2000 * at) if edge > 0 else 0.0


def write(path, seconds, sound):
    count = round(RATE * seconds)
    # The last tenth of a second goes down to silence.
    heights = [sound(at / RATE) * min(1.0, (count - at) / (RATE * 0.1)) for at in range(count)]
    with wave.open(str(path), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(1)
        file.setframerate(RATE)
        file.writeframes(bytes(128 + round(max(-1.0, min(1.0, height)) * 127) for height in heights))


folder = Path(sys.argv[1])
write(folder / "Ding dong.wav", 1.2, ding_dong)
write(folder / "Bip bip.wav", 0.4, bip_bip)
