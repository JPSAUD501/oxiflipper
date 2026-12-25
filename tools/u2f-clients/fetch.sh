#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Puts in target/u2f-clients the programs that talk with our key, at their pinned commits. Installs nothing.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
folder=$root/target/u2f-clients
mkdir -p "$folder"
cd "$folder"

clone() {
  [ -d "$1" ] || git init --quiet "$1"
  git -C "$1" fetch --quiet --depth 1 "$2" "$3"
  git -C "$1" checkout --quiet FETCH_HEAD
}

clone u2f-ref-code https://github.com/google/u2f-ref-code f1990925a33ac6dcbbc2929f0f636d838d40b902
clone python-fido2 https://github.com/Yubico/python-fido2 5a743ad9d3fe749cbe5db16a7a40ee773283af76

# What Google's tests check signatures with. The tag is the one that their README asks for.
android=https://android.googlesource.com/platform/system/core/+archive/refs/tags/android-5.0.0_r1
mkdir -p core/libmincrypt core/include/mincrypt
curl -sSfL "$android/libmincrypt.tar.gz" | tar xz -C core/libmincrypt
curl -sSfL "$android/include/mincrypt.tar.gz" | tar xz -C core/include/mincrypt

[ -d python ] || python3 -m venv python
python/bin/pip install --quiet ./python-fido2
