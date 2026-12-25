#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Puts in target/oracle what the oracle is built from: Momentum, the six libraries that it pins, and, on a machine
# without gcc-multilib, Ubuntu's 32-bit libc. Installs nothing.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
folder=$root/target/oracle
mkdir -p "$folder"

"$root/scripts/reference.sh" "$folder/momentum"
git -C "$folder/momentum" submodule update --quiet --init --depth 1 lib/mlib lib/mbedtls lib/libusb_stm32 \
  lib/stm32wb_copro lib/heatshrink lib/uzlib

if ! echo '#include <stdio.h>' | gcc -m32 -x c -fsyntax-only - 2>/dev/null; then
  mkdir -p "$folder/packages"
  cd "$folder/packages"
  version=$(gcc -dumpversion | cut -d. -f1)
  apt-get download "gcc-$version-multilib" "lib32gcc-$version-dev" libc6-dev-i386 libc6-dev linux-libc-dev
  for package in *.deb; do
    dpkg -x "$package" "$folder/libc32"
  done
fi
