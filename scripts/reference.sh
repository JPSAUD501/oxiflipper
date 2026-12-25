#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Fetches the exact Momentum source we use as a reference, to .reference/momentum or to the folder given. It is only for
# reading, and for the oracle to judge by (tools/oracle).
set -eu

revision=e1784e7418d8b074e971983ceb6fef0f37e52ae4 # mntm-012
folder=${1:-$(dirname "$0")/../.reference/momentum}

mkdir -p "$folder"
cd "$folder"
[ -d .git ] || git init --quiet
git fetch --quiet --depth 1 https://github.com/Next-Flip/Momentum-Firmware.git "$revision"
git checkout --quiet --detach FETCH_HEAD
echo "Momentum is in $(pwd)"
