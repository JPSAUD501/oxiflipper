#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# run.sh KB FILE...: counts the instructions of each script or session, with so much memory for it. src/main.rs says how to
# build the program. It needs the QEMU of the emulator, whose version has the Flipper.
set -eu

cd "$(dirname "$0")/../.."
size=$1
shift
for file in "$@"; do
    # An instruction takes 8 ns of the time that the timer sees, so that it does not go round too often.
    "${QEMU:-$HOME/.cache/oxiflipper/emulator/build/qemu/qemu-system-arm}" -M flipper-zero -icount shift=3 \
        -semihosting-config "enable=on,target=native,arg=script-count,arg=$size,arg=$file" \
        -display none -serial none -audio none -monitor none \
        -kernel target/script-count/thumbv7em-none-eabihf/release/script-count
done
