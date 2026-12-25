// SPDX-License-Identifier: GPL-3.0-only

//! Puts `memory.x` where the linker looks for it.

use std::{env, error::Error, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=memory.x");
    let folder = env::var("OUT_DIR")?;
    let mut memory = fs::read_to_string("memory.x")?;
    if env::var_os("CARGO_FEATURE_EVERYTHING").is_some() {
        // It is only measured, and never runs. `cargo budget` says by how much it is too big, and the linker would not.
        memory = memory.replace("LENGTH = 860K", "LENGTH = 16M");
    }
    fs::write(Path::new(&folder).join("memory.x"), memory)?;
    println!("cargo::rustc-link-search={folder}");
    Ok(())
}
