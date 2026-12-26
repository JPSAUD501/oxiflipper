// SPDX-License-Identifier: GPL-3.0-only

//! Makes the modules, and then the firmware that will load them and nothing else.
//!
//!     cargo modules                          only the modules, with what each takes
//!     cargo modules --example module_test    also this, with their hashes in it. What comes here is for `cargo build`
//!
//! Each is linked twice, at two addresses. The first is packed, and moved to the second it has to be what the linker made
//! there. So nobody has to trust that every address in it was found.
//!
//! What the compiler calls by itself is not in them, because the firmware lends it. The `manifest` has the names of these
//! functions by their numbers, and `firmware/build.rs` makes the list of their addresses from that.
//!
//! The library of the script engine that is JavaScript comes with them. Each part of it is a file as those of the modules,
//! with code of the engine and not of the chip.
//!
//! They are in `target/modules`, with the `manifest` that `firmware/build.rs` reads. A firmware only gets one from here,
//! right after its modules were made. So it can not have been made with others.

mod pack;

use std::collections::BTreeSet;
use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, Mover, header};
use oxiflipper_script_library::PARTS;

use crate::pack::Packed;

const TARGET: &str = "thumbv7em-none-eabihf";
/// Where each module is linked a second time. For most of its addresses, the lower half carries there. Where none does, a
/// carry that was forgotten or taken from another address would give the same, and nobody would see it.
const ELSEWHERE: u32 = 0x2001_E008;

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/modules")?;
    let folder = root.join("target/modules");
    let build = |package: &str| {
        let mut cargo = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()));
        cargo.current_dir(root).args(["build", "--locked", "--release", "--target", TARGET, "--package", package]);
        cargo
    };

    let script = root.join("firmware/modules/module.x");
    // Where the programs are, linked at this address.
    let link = |base: u32| {
        let target = folder.join(format!("at-{base:x}"));
        // These take the place of the ones in .cargo/config.toml, which are for the firmware.
        let flags = [format!("-T{}", script.display()), format!("--defsym=_base={base}"), "--emit-relocs".to_owned()];
        let flags = flags.map(|flag| format!("-Clink-arg={flag}")).join("\x1f");
        run(build("oxiflipper-firmware-modules")
            .env("CARGO_ENCODED_RUSTFLAGS", flags)
            .arg("--target-dir")
            .arg(&target))?;
        Ok::<_, Box<dyn Error>>(target.join(TARGET).join("release"))
    };
    let (programs, elsewhere) = (link(0)?, link(ELSEWHERE)?);

    let mut names = Vec::new();
    for file in fs::read_dir(root.join("firmware/modules/src/bin"))? {
        let path = file?.path();
        names.push(path.file_stem().and_then(|name| name.to_str()).ok_or("a module has no name")?.to_owned());
    }
    names.sort();
    let mut modules = Vec::new();
    for name in &names {
        let pack = |folder: &Path, base| -> Result<_, Box<dyn Error>> {
            Ok(Packed::new(&fs::read(folder.join(name))?, base).map_err(|why| format!("{name}: {why}"))?)
        };
        modules.push((name, pack(&programs, 0)?, pack(&elsewhere, ELSEWHERE)?));
    }
    // What the firmware has to have for them. What nobody calls is not kept in flash for this.
    let wanted = modules.iter().flat_map(|(_, packed, _)| &packed.lent);
    let lent: BTreeSet<String> = wanted.map(|(_, name)| name.clone()).collect();
    for (name, packed, other) in &mut modules {
        packed.number(&lent);
        other.number(&lent);
        if moved(packed, ELSEWHERE)? != other.image {
            return Err(format!("{name} is not what the linker makes of it when it is moved").into());
        }
    }

    let mut bodies: Vec<[u8; 32]> = modules.iter().map(|(_, packed, _)| sha256(&[&packed.body()])).collect();
    bodies.extend(PARTS.iter().map(|(_, code)| sha256(&[code])));
    let id = Build::of(&bodies, lent.iter().map(String::as_str));
    let mut manifest = format!("build {}\n", hex(&id.0));
    for name in &lent {
        writeln!(manifest, "lent {name}")?;
    }
    println!("{:16} {:>7} {:>7} {:>7} {:>7} {:>7}", "", "code", "fixed", "data", "zeros", "file");
    for (name, packed, _) in &modules {
        let file = [&header(id)[..], &packed.body()].concat();
        fs::write(folder.join(format!("{name}.mod")), &file)?;
        let (hash, image) = (hex(&sha256(&[&file])), packed.image.len());
        writeln!(manifest, "module {name} {hash} {image} {} {}", packed.zeros, packed.moves.len())?;
        let [code, fixed, data] = packed.sizes;
        println!("{name:16} {code:7} {fixed:7} {data:7} {:7} {:7}", packed.zeros, file.len());
    }
    for (name, code) in PARTS {
        let file = [&header(id)[..], code].concat();
        fs::write(folder.join(format!("{name}.mod")), &file)?;
        writeln!(manifest, "module {name} {} {} 0 0", hex(&sha256(&[&file])), code.len())?;
        println!("{name:16} {:>39}", file.len());
    }
    fs::write(folder.join("manifest"), manifest)?;

    let more: Vec<_> = env::args_os().skip(1).collect();
    if !more.is_empty() {
        run(build("oxiflipper-firmware").env("OXIFLIPPER_MODULES", &folder).args(more))?;
    }
    Ok(())
}

/// The image as the loader leaves it at this address, but for the functions of the firmware, whose numbers stay.
fn moved(packed: &Packed, base: u32) -> Result<Vec<u8>, String> {
    let mut image = packed.image.clone();
    let mut mover = Mover::new(base, Some);
    for word in packed.moves.as_chunks().0 {
        mover.feed(u16::from_le_bytes(*word), &mut image).map_err(|_| "it has moves that the loader cannot read")?;
    }
    Ok(image)
}

fn run(command: &mut Command) -> Result<(), Box<dyn Error>> {
    let status = command.status()?;
    if status.success() { Ok(()) } else { Err(format!("cargo: {status}").into()) }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
