#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Fetches whoever judges our script engine into target/judges, each at one version, and builds QuickJS. Nothing of it is
# ever committed.
set -eu

folder="$(cd "$(dirname "$0")/../.." && pwd)/target/judges"
mkdir -p "$folder"
cd "$folder"

# fetch NAME URL SHA256: unpacks an archive into a folder of its own, unless this version is already there.
fetch() {
    if [ "$(cat "$1/.version" 2>/dev/null)" = "$3" ]; then
        return
    fi
    rm -rf "$1"
    mkdir "$1"
    curl --fail --location --silent --show-error --output "$1.archive" "$2"
    echo "$3  $1.archive" | sha256sum --check --quiet
    tar --extract --file "$1.archive" --directory "$1" --strip-components 1
    rm "$1.archive"
    if [ "$1" = quickjs ]; then
        make -C quickjs -j2 CONFIG_LTO= qjs >/dev/null
    fi
    echo "$3" >"$1/.version"
}

fetch node https://nodejs.org/dist/v24.24.0/node-v24.24.0-linux-x64.tar.xz \
    e18f625c59096773a08eabc889e41a9b44a265478ca3ad36441b66f8216dde17
fetch quickjs https://bellard.org/quickjs/quickjs-2026-06-04.tar.xz \
    b376e839b322978313d929fd20663b11ba58b75df5a46c126dd19ea2fa70ad2a
fetch typescript https://registry.npmjs.org/typescript/-/typescript-5.8.3.tgz \
    72e75dbeb92c2e6eb9a34cb59d74fab5c2ee6f32a0324a89405f6165d5a08374

# At one commit, and without its history.
commit=3bdf15a6e251c469fea90cc613486b84272785a7
if [ "$(git -C test262 rev-parse HEAD 2>/dev/null)" != "$commit" ]; then
    rm -rf test262
    git init --quiet test262
    git -C test262 fetch --quiet --depth 1 https://github.com/tc39/test262.git "$commit"
    git -C test262 checkout --quiet FETCH_HEAD
fi
