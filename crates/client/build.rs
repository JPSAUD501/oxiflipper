// SPDX-License-Identifier: GPL-3.0-only

//! The definitions as a program reads them while it runs, for the JSON of each message. They are not kept in git, where
//! nobody can merge a file of bytes.

use std::{env, error::Error, fs, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let definitions = Path::new(env!("CARGO_MANIFEST_DIR")).join("../protocol/proto");
    println!("cargo::rerun-if-changed={}", definitions.display());
    let mut compiler = protox::Compiler::new([definitions.join("flipper"), definitions.clone()])?;
    compiler.include_imports(true);
    compiler.open_file(definitions.join("flipper/flipper.proto"))?;
    compiler.open_file(definitions.join("computer.proto"))?;
    fs::write(Path::new(&env::var("OUT_DIR")?).join("definitions.bin"), compiler.encode_file_descriptor_set())?;
    Ok(())
}
