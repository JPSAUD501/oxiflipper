// SPDX-License-Identifier: GPL-3.0-only

//! `cargo firmware-any-size`, which takes what `cargo build` does. `cargo firmware` is tools/cut.

use std::env;
use std::error::Error;
use std::path::Path;
use std::process::{Command, ExitCode};

use oxiflipper_compiler::for_chip;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/compiler")?;
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()));
    for_chip(&mut cargo, root, "build");
    let status = cargo.args(["--package", "oxiflipper-firmware"]).args(env::args_os().skip(1)).status()?;
    Ok(if status.success() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
