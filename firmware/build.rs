// SPDX-License-Identifier: GPL-3.0-only

//! Puts `memory.x` where the linker looks for it.

use std::{env, error::Error, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=memory.x");
    let folder = env::var("OUT_DIR")?;
    fs::copy("memory.x", Path::new(&folder).join("memory.x"))?;
    println!("cargo::rustc-link-search={folder}");
    Ok(())
}
