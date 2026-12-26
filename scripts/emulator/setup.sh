#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Fetches FlipperZeroEmu at the revision we have read, adds our patches and builds it. It is somebody else's code, so it
# stays out of this repository, in ~/.cache/oxiflipper/emulator or where OXIFLIPPER_EMULATOR says. Run it again after a
# change to the revision or to a patch. See docs/architecture/emulator.md.
#
# --unassumed builds a second one beside it, without the patch that assumes how the timer of the clock behaves. What holds
# in one and not in the other rests on that patch. Its name is short because the path of a socket has at most 107 bytes.
set -eu

revision=e641edb824730869cb2c494fa1c8d831a11a5979 # 2026-12-23
patches=$(cd "$(dirname "$0")/patches" && pwd)
folder=${OXIFLIPPER_EMULATOR:-${XDG_CACHE_HOME:-$HOME/.cache}/oxiflipper/emulator}
case ${1-} in
  '') left_out=none ;;
  --unassumed) left_out=0002 folder=$folder-unassumed ;;
  *) echo "usage: setup.sh [--unassumed]" >&2; exit 2 ;;
esac

missing=
for tool in git curl cc flex bison ninja patch pkg-config python3 xz; do
  command -v "$tool" >/dev/null || missing="$missing $tool"
done
python3 -c 'import ensurepip' 2>/dev/null || missing="$missing python3-venv"
for library in glib-2.0 pixman-1; do
  pkg-config --exists "$library" 2>/dev/null || missing="$missing $library"
done
if [ -n "$missing" ]; then
  echo "The emulator needs what this computer does not have:$missing" >&2
  echo "On Ubuntu: sudo apt-get install bison curl flex gcc git libglib2.0-dev libpixman-1-dev ninja-build patch \\" >&2
  echo "  pkg-config python3-venv xz-utils" >&2
  exit 1
fi

mkdir -p "$folder"
cd "$folder"
rm -f our-patches # It is nobody's until it is built.
[ -d .git ] || git init --quiet
git fetch --quiet --depth 1 https://github.com/KaraZajac/FlipperZeroEmu.git "$revision"
git checkout --quiet --force --detach FETCH_HEAD
git clean --quiet --force -d qemu scripts
for patch in "$patches"/*.patch; do
  case ${patch##*/} in "$left_out"-*) ;; *) git apply "$patch" ;; esac
done
rm -f build/qemu/build.ninja # Without it QEMU is configured again, as a change to the patches may ask.
scripts/setup_qemu.sh
# For built.py. The one left out is in it too: whoever asked for this folder knows that.
(cd "$patches" && sha256sum -- *.patch) >our-patches
echo "The emulator is in $folder"
