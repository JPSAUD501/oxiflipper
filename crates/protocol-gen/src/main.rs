// SPDX-License-Identifier: GPL-3.0-only

//! Makes the types of the device, those of a computer and the schema of each operation. All of it comes from the `.proto`
//! files in `crates/protocol/proto`, so none of them can say something else.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use prost_reflect::prost::Message as _;

mod definitions;
mod device;
mod host;
mod schema;

use definitions::Definitions;

fn main() -> Result<(), Box<dyn Error>> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").canonicalize()?;
    let definitions = Definitions::read(&crates.join("protocol/proto"))?;

    let device = crates.join("protocol/src/messages.rs");
    fs::write(&device, device::types(&definitions)?)?;
    let mut sources = vec![device];

    // Made from nothing each time, so what lost its definition does not stay behind.
    let client = crates.join("client/src/generated");
    if client.exists() {
        fs::remove_dir_all(&client)?;
    }
    fs::create_dir_all(client.join("schemas"))?;
    for (name, source) in host::types(&definitions)? {
        let path = client.join(name);
        fs::write(&path, source)?;
        sources.push(path);
    }
    for (name, schema) in schema::all(&definitions)? {
        fs::write(client.join("schemas").join(name), schema)?;
    }
    fs::write(client.join("definitions.bin"), definitions.for_programs().encode_to_vec())?;
    format(&sources)
}

/// Has them pass `cargo fmt --check`, as what is written by hand does.
fn format(sources: &[PathBuf]) -> Result<(), Box<dyn Error>> {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rustfmt.toml");
    let status =
        Command::new("rustfmt").args(["--edition", "2024", "--config-path"]).arg(config).args(sources).status()?;
    if status.success() { Ok(()) } else { Err("rustfmt refused what was made".into()) }
}
