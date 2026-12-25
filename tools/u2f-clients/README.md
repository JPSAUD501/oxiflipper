# Programs that talk with our security key

[`protocols/u2f`](../../protocols/u2f/src/lib.rs) is a key without hardware. Here, programs that others wrote use it: they register, sign in, and check every signature. No USB device is made and nothing is installed. A small program stands for the key and talks over two pipes, with a folder as its SD card.

```sh
tools/u2f-clients/fetch.sh   # once: the programs at their pinned commits, in target/u2f-clients
tools/u2f-clients/run.sh     # runs all of them, and records what two of them said
```

It needs Linux with gcc, Python 3 and `ssh-keygen`, which brings libfido2.

| Program | What it checks |
| --- | --- |
| `HIDTest` of [google/u2f-ref-code](https://github.com/google/u2f-ref-code) | Channels, order, limits, times, locks |
| `U2FTest`, from there too | Register and sign in, with and without a touch, and what a key refuses |
| [python-fido2](https://github.com/Yubico/python-fido2) | A site and a browser: register, refuse to register twice, sign in twice |
| `ssh-keygen -t ecdsa-sk` | A key for SSH, and two signatures that `ssh-keygen` checks without the key |

The last check of `U2FTest` fails, and that is meant. It sends the handle of another key, shorter than ours, and wants "wrong length" (0x6700). The specification asks for "wrong data" (0x6A80) for any handle that is not of this key, and libfido2 and Chromium take both for the same. `run.sh` stops if anything else fails.

What python-fido2 and `ssh-keygen` said is recorded in [`protocols/u2f/tests/clients`](../../protocols/u2f/tests/clients), and `cargo test` says it again. So the tests need none of these programs. Record again when an answer changes on purpose.

- **[`stubs`](stubs)**: Google's tests build against hidapi and libudev, and use neither with an emulated key.
- **[`preload.c`](preload.c)**: puts the pipes in place of a USB device in the libfido2 of `ssh-keygen`.
