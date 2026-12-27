// SPDX-License-Identifier: GPL-3.0-only

//! Makes the modules, and then the firmware that will load them and nothing else.
//!
//!     cargo modules                          only the modules, with what each takes
//!     cargo modules --example module_test    also this, with their hashes in it. What comes here is for `cargo build`
//!
//! What the compiler calls by itself is not in them, because the firmware lends it. The `manifest` has the names of these
//! functions by their numbers, and `firmware/build.rs` makes the list of their addresses from that.
//!
//! The library of the script engine that is JavaScript comes with them. Each part of it is a file as those of the modules,
//! with code of the engine and not of the chip.
//!
//! They are in `target/modules`, with the `manifest` that `firmware/build.rs` reads. A firmware only gets one from here,
//! right after its modules were made. So it can not have been made with others.

use std::collections::BTreeSet;
use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, header};
use oxiflipper_pack::{Program, Workspace, hex, run};
use oxiflipper_script_library::PARTS;

/// Where each module is linked a second time. For most of its addresses, the lower half carries there. Where none does, a
/// carry that was forgotten or taken from another address would give the same, and nobody would see it.
const ELSEWHERE: u32 = 0x2001_E008;

fn main() -> Result<(), Box<dyn Error>> {
    let workspace = Workspace::find()?;
    let folder = workspace.root.join("target/modules");
    let link = |base: u32| {
        workspace.link(
            "oxiflipper-firmware-modules",
            Path::new("firmware/modules/module.x"),
            &folder,
            &[("_base", base)],
            &[],
        )
    };
    let (here, elsewhere) = (link(0)?, link(ELSEWHERE)?);

    let mut names = Vec::new();
    for file in fs::read_dir(workspace.root.join("firmware/modules/src/bin"))? {
        let path = file?.path();
        names.push(path.file_stem().and_then(|name| name.to_str()).ok_or("a module has no name")?.to_owned());
    }
    names.sort();
    let mut programs = Vec::new();
    for name in &names {
        let read = |folder: &Path, base| -> Result<_, Box<dyn Error>> {
            Ok(Program::read(&fs::read(folder.join(name))?, &[base]).map_err(|why| format!("{name}: {why}"))?)
        };
        programs.push((name, read(&here, 0)?, read(&elsewhere, ELSEWHERE)?));
    }
    // What the firmware has to have for them. What nobody calls is not kept in flash for this.
    let lent: BTreeSet<String> =
        programs.iter().flat_map(|(_, program, _)| program.lent()).map(str::to_owned).collect();
    let mut modules = Vec::new();
    for (name, mut program, mut other) in programs {
        program.number(&lent)?;
        other.number(&lent)?;
        let placed = program.place(&[0], 0)?;
        if program != other || placed.moved(ELSEWHERE)? != program.place(&[0], ELSEWHERE)?.image {
            return Err(format!("{name} is not what the linker makes of it when it is moved").into());
        }
        modules.push((name, program, [&placed.image[..], &placed.moves].concat(), placed));
    }

    let mut bodies: Vec<[u8; 32]> = modules.iter().map(|(_, _, body, _)| sha256(&[body])).collect();
    bodies.extend(PARTS.iter().map(|(_, code)| sha256(&[code])));
    let id = Build::of(&bodies, lent.iter().map(String::as_str));
    let mut manifest = format!("build {}\n", hex(&id.0));
    for name in &lent {
        writeln!(manifest, "lent {name}")?;
    }
    println!("{:16} {:>7} {:>7} {:>7} {:>7} {:>7}", "", "code", "fixed", "data", "zeros", "file");
    for (name, program, body, placed) in &modules {
        let file = [&header(id)[..], body].concat();
        fs::write(folder.join(format!("{name}.mod")), &file)?;
        let (hash, image, zeros) = (hex(&sha256(&[&file])), placed.image.len(), program.pieces[0].zeros);
        writeln!(manifest, "module {name} {hash} {image} {zeros} {}", placed.moves.len())?;
        let [code, fixed, data] = program.pieces[0].sizes;
        println!("{name:16} {code:7} {fixed:7} {data:7} {zeros:7} {:7}", file.len());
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
        run(workspace.build("oxiflipper-firmware").env("OXIFLIPPER_MODULES", &folder).args(more))?;
    }
    Ok(())
}
