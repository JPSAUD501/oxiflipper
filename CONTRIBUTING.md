# Contributing to Oxiflipper

[AGENTS.md](AGENTS.md) is written for people and agents alike: what the project holds to, how to check a change, what a test is for and what a pull request contains. For anything larger than a small fix, open an issue first, so the approach can be agreed before you spend time on it.

## Set up

Install [rustup](https://rustup.rs). [`rust-toolchain.toml`](rust-toolchain.toml) names the release, the components and the chip's target, and rustup fetches them on the first command. The checks are in [Verifying](AGENTS.md#verifying).

`cargo doc --no-deps --open` makes the pages of every crate, from what is written beside its code.

To read Momentum's source next to ours, run `scripts/reference.sh`.

## Help without code

A recording of a remote or a card that Oxiflipper does not know is worth as much as code. [Recordings](docs/product/recordings.md) says how to make one, and what must never be in it.

## Code from elsewhere

Oxiflipper is GPL 3.0. Every source file starts with `SPDX-License-Identifier: GPL-3.0-only`. Code that follows another project closely needs a license that allows it here, and keeps its authors' notice.

Drawings, sounds and animations are our own. Nothing comes from Flipper Devices' art or from an asset pack ([Brand](docs/design/brand.md#what-is-not-ours)).

## Changes made with AI

They are welcome and follow every rule above. Whoever submits one has read it and stands behind it. Momentum does not accept them, so nothing made here is sent there.
