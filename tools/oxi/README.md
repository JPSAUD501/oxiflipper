# oxi

The program for a computer: it finds a Flipper on its cable, asks it, moves files, and serves it to an agent with `oxi mcp`. `oxi --help` has every command, and `oxi simulate` is a Flipper for who has none at hand: the same screens and the same answers, with no radio.

**There is no release yet.** Until the first one, [build it](#build-it). What follows is how a release is installed. It is the same release as that of [the firmware](../../docs/install.md), with the same version.

## Install a release

1. Take the file for your computer, and `SHA256SUMS`, from the [releases](https://github.com/JPSAUD501/oxiflipper/releases):

   | Computer | File |
   | --- | --- |
   | Linux | `oxi-<version>-linux-x86_64.tar.gz` |
   | Linux on ARM with 64 bits, such as a Raspberry Pi | `oxi-<version>-linux-arm64.tar.gz` |
   | Mac with an Apple chip | `oxi-<version>-macos-apple.tar.gz` |
   | Mac with an Intel chip | `oxi-<version>-macos-intel.tar.gz` |
   | Windows | `oxi-<version>-windows-x86_64.zip` |

2. Check that it came whole. The sum has to be the one that `SHA256SUMS` has for that file.

   ```sh
   sha256sum --check --ignore-missing SHA256SUMS         # Linux
   shasum -a 256 --check --ignore-missing SHA256SUMS     # Mac
   ```

   ```powershell
   Get-FileHash oxi-<version>-windows-x86_64.zip         # Windows
   ```

3. Unpack it, and put the program where your system looks for programs.

   ```sh
   tar -xzf oxi-<version>-linux-x86_64.tar.gz
   sudo install oxi-<version>-linux-x86_64/oxi /usr/local/bin/
   ```

   On Windows, put `oxi.exe` in a folder of your own and add that folder to `Path`.

4. On Linux, let yourself use a Flipper without root:

   ```sh
   oxi udev | sudo tee /etc/udev/rules.d/42-oxiflipper.rules
   sudo udevadm control --reload && sudo udevadm trigger
   ```

5. Connect the Flipper and run `oxi pair`. It asks on the device, once.

Nobody signed the program for Apple or Microsoft. A Mac refuses one that a browser downloaded until you take its mark away with `xattr -d com.apple.quarantine oxi`, and Windows can ask before it starts it the first time.

## Build it

With [rustup](https://rustup.rs), in a clone of this repository:

```sh
cargo install --locked --path tools/oxi
```

## Make a release

The version is the one of the workspace, in `Cargo.toml`. `oxi` has no tag of its own: `v<version>` makes [one release](../../docs/architecture/update.md#a-release) with it and with the firmware. Each file is built by [`scripts/pack-oxi.py`](../../scripts/pack-oxi.py), which runs on your computer too.
