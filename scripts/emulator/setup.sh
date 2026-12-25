#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Fetches FlipperZeroEmu at the revision we have read, adds our patches and builds it. It is somebody else's code, so it
# stays out of this repository, in ~/.cache/oxiflipper/emulator or where OXIFLIPPER_EMULATOR says. Run it again after a
# change to the revision or to a patch. See docs/architecture/emulator.md.
#
# --unpatched builds a second one beside it, with only the patch that makes the build short. What holds in one and not in
# the other rests on what we assume about the chip.
set -eu

revision=e641edb824730869cb2c494fa1c8d831a11a5979 # 2026-12-23
patches=$(cd "$(dirname "$0")/patches" && pwd)
folder=${OXIFLIPPER_EMULATOR:-${XDG_CACHE_HOME:-$HOME/.cache}/oxiflipper/emulator}
case ${1-} in
  '') wanted='*' ;;
  --unpatched) wanted='0001-*' folder=$folder-unpatched ;;
  *) echo "usage: setup.sh [--unpatched]" >&2; exit 2 ;;
esac

missing=
for tool in curl flex bison ninja patch pkg-config python3 xz; do
  command -v "$tool" >/dev/null || missing="$missing $tool"
done
for library in glib-2.0 pixman-1; do
  pkg-config --exists "$library" 2>/dev/null || missing="$missing $library"
done
if [ -n "$missing" ]; then
  echo "The emulator needs what this computer does not have:$missing" >&2
  echo "On Ubuntu: sudo apt-get install bison flex libglib2.0-dev libpixman-1-dev ninja-build python3-venv" >&2
  exit 1
fi

mkdir -p "$folder"
cd "$folder"
[ -d .git ] || git init --quiet
git fetch --quiet --depth 1 https://github.com/KaraZajac/FlipperZeroEmu.git "$revision"
git checkout --quiet --force --detach FETCH_HEAD
git clean --quiet --force -d qemu scripts
git apply "$patches"/$wanted.patch
scripts/setup_qemu.sh
echo "The emulator is in $folder"
