<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-on-dark.svg">
  <img src="assets/brand/logo.svg" alt="Oxiflipper" width="336">
</picture>

A firmware for the Flipper Zero, written from scratch in Rust.

Oxiflipper takes [Momentum](https://github.com/Next-Flip/Momentum-Firmware) as its reference for what a Flipper can do, and aims to match it or do better, in features and in how it feels to use.

| | | |
| --- | --- | --- |
| ![Home, on the favorites](docs/screens/home/favorites.landscape.en.png) | ![The settings](docs/screens/settings/first.landscape.en.png) | ![About](docs/screens/settings/about.landscape.pt-BR.png) |

## Status

**In the making, and never run on a device.** Do not install it on a Flipper you use. [Installing](docs/install.md) says how it will go, how to get back to Momentum or the original firmware, and what does not work yet.

The firmware builds for the chip, drives the display and reads the keys. A person can open the menu, choose between English and Portuguese, and see the version. The screens above come from the simulator, which runs the same code.

More is written and tested on a computer, but nobody can use it on the device yet: infrared, 125 kHz cards, the Sub-GHz remotes with fixed codes, the base of NFC, the script engine, and the first [apps and games](docs/screens/apps). What comes next is in the [milestones](https://github.com/JPSAUD501/oxiflipper/milestones).

## Try it

You need [rustup](https://rustup.rs). It installs the right Rust by itself.

```sh
cargo screens    # draws every screen into docs/screens, also what is only begun
cargo gallery    # draws the design system into docs/design/gallery
cargo sounds     # writes what the device sounds like into target/sounds
cargo test
cargo firmware   # builds for the Flipper, without installing anything
cargo oxi simulate   # a Flipper with no hardware, for programs and agents to talk to
```

[oxi](tools/oxi/README.md) is the program for a computer, and that page says how to install it.

## Read next

- [What Oxiflipper holds to](AGENTS.md#what-oxiflipper-holds-to), and what it will not become
- [Parity](docs/product/parity.md): what there is to build, and when it counts as done
- [Interface](docs/design/interface.md) and [Brand](docs/design/brand.md)
- [All the documentation](docs/README.md)

## License

[GNU General Public License, version 3](LICENSE), the same as Momentum.

Oxiflipper is an independent project. It is not affiliated with, endorsed by or supported by Flipper Devices Inc. or the Momentum team. "Flipper" and "Flipper Zero" are trademarks of Flipper Devices Inc.
