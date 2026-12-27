// SPDX-License-Identifier: GPL-3.0-only

//! Gives each program the memory that it has. The flags in `.cargo/config.toml` also ask for the script of `defmt`, which
//! nothing here uses.

use std::{env, error::Error, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    // Functions that came out the same are one. The library of the compiler alone has a few of them twice.
    println!("cargo::rustc-link-arg-bins=--icf=all");
    let folder = env::var("OUT_DIR")?;
    for program in ["resident", "updater"] {
        let script = format!("{program}.x");
        println!("cargo::rerun-if-changed={script}");
        let own = Path::new(&folder).join(program);
        fs::create_dir_all(&own)?;
        fs::copy(script, own.join("memory.x"))?;
        fs::write(own.join("defmt.x"), "")?;
        println!("cargo::rustc-link-arg-bin={program}=-L{}", own.display());
    }
    Ok(())
}
