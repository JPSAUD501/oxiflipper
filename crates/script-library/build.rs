// SPDX-License-Identifier: GPL-3.0-only

//! Compiles each part of the library with the reader of the engine.

use std::{env, error::Error, fmt::Write as _, fs, path::Path};

use oxiflipper_script::{Part, compile};

const SOURCES: &str = "../script/library";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={SOURCES}");
    let folder = env::var("OUT_DIR")?;
    let mut parts = String::new();
    for part in Part::ALL {
        let name = part.file();
        let source = fs::read(Path::new(SOURCES).join(name))?;
        let (mut block, mut scratch) = (vec![0; 256 * 1024], vec![0; 64 * 1024]);
        let code = compile(part, &source, &mut block, &mut scratch)
            .map_err(|(fault, line)| format!("{name}:{line}: {fault:?}"))?;
        let path = Path::new(&folder).join(name).with_extension("code");
        fs::write(&path, code)?;
        write!(parts, "({name:?}, include_bytes!({path:?})),")?;
    }
    fs::write(Path::new(&folder).join("parts.rs"), format!("&[{parts}]"))?;
    Ok(())
}
