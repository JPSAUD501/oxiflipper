#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
# Runs the programs of fetch.sh against our key, one after the other, and records what they said.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
tools=$root/tools/u2f-clients
folder=$root/target/u2f-clients
recorded=$root/protocols/u2f/tests/clients
work=$(mktemp -d)
child=
# A key whose program failed is still waiting on its pipes.
trap '[ -z "$child" ] || kill "$child" 2>/dev/null; rm -rf "$work"' EXIT
mkdir -p "$recorded"

cargo build --quiet --locked --package oxiflipper-u2f --example key --manifest-path "$root/Cargo.toml"
key=$root/target/debug/examples/key

# Starts a key with an empty card on the pipes $work/key-in and $work/key-out, and holds them open.
start() {
  rm -rf "$work"/*
  mkfifo "$work/key-in" "$work/key-out"
  exec 8<>"$work/key-in" 9<>"$work/key-out"
  "$key" "$work/card" "$@" <"$work/key-in" 8>&- 9>&- >"$work/key-out" 2>"$work/heard" &
  child=$!
}

# The key ends, and writes what it recorded, when nobody has the pipes any more.
stop() {
  exec 8>&- 9>&-
  wait "$child"
  child=
}

cd "$folder"
google=u2f-ref-code/u2f-tests/HID
flags=(-w -O1 -D__OS_LINUX -I"$tools/stubs" -Icore/include)
for file in dsa_sig p256 p256_ec p256_ecdsa sha256; do
  gcc "${flags[@]}" -c "core/libmincrypt/$file.c" -o "$file.o"
done
gcc "${flags[@]}" -c "$tools/stubs/stubs.c" -o stubs.o
for test in HIDTest U2FTest; do
  g++ "${flags[@]}" "$google/$test.cc" "$google/u2f_util.cc" "$google/dev.cc" ./*.o -o "$test"
  # Google's touch comes over the pipes, so nobody agrees by the clock.
  start 86400000
  "./$test" "$work/key-" -a 2>&1 | sed 's/\x1b\[[0-9;]*m//g' | tee "$test.said"
  stop
done
# The last check of U2FTest wants "wrong length" for the handle of another key, if that one is shorter than ours. The
# specification wants "wrong data" for any handle of another key, and programs take both for the same.
failed=$(grep -h 'fail at' HIDTest.said U2FTest.said || true)
if [ "$(wc -l <<<"$failed")" != 1 ] || [[ $failed != *test_Sign*expectedSW12* ]] || ! grep -q 'test_Sign(0x6700' U2FTest.said; then
  echo "Google's tests found something: $failed" >&2
  exit 1
fi

start 60 "$recorded/python-fido2"
python/bin/python -I "$tools/python_fido2.py" "$work/key"
stop

gcc -Wall -Wextra -Werror -shared -fPIC "$tools/preload.c" -o preload.so -l:libfido2.so.1 -ldl
start 60 "$recorded/ssh-keygen"
export OXI_KEY=$work/key
helper() { LD_PRELOAD=$folder/preload.so ssh-keygen "$@"; }
helper -q -t ecdsa-sk -N '' -C test -f "$work/id"
echo "signed" >"$work/text"
helper -Y sign -f "$work/id" -n test "$work/text"
helper -Y sign -f "$work/id" -n test - <"$work/text" >"$work/second.sig"
echo "person $(cat "$work/id.pub")" >"$work/allowed"
for signature in "$work/text.sig" "$work/second.sig"; do
  ssh-keygen -Y verify -f "$work/allowed" -I person -n test -s "$signature" <"$work/text"
done
stop
