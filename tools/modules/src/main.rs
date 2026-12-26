// SPDX-License-Identifier: GPL-3.0-only

//! Makes the modules, and then the firmware that will load them and nothing else.
//!
//!     cargo modules                          only the modules, with what each takes
//!     cargo modules --example module_test    also this, with their hashes in it. What comes here is for `cargo build`
//!
//! They are in `target/modules`, with the `manifest` that `firmware/build.rs` reads. A firmware only gets one from here,
//! right after its modules were made. So it can not have been made with others.

use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, header};
use oxiflipper_pack::{Program, Workspace, hex, run};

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
    let (programs, elsewhere) = (link(0)?, link(ELSEWHERE)?);

    let mut names = Vec::new();
    for file in fs::read_dir(workspace.root.join("firmware/modules/src/bin"))? {
        let path = file?.path();
        names.push(path.file_stem().and_then(|name| name.to_str()).ok_or("a module has no name")?.to_owned());
    }
    names.sort();
    let mut modules = Vec::new();
    for name in &names {
        let read = |folder: &Path, base| -> Result<_, Box<dyn Error>> {
            Ok(Program::read(&fs::read(folder.join(name))?, &[base]).map_err(|why| format!("{name}: {why}"))?)
        };
        let program = read(&programs, 0)?;
        let placed = program.place(&[0], 0)?;
        let other = read(&elsewhere, ELSEWHERE)?;
        if program != other || placed.moved(ELSEWHERE)? != program.place(&[0], ELSEWHERE)?.image {
            return Err(format!("{name} is not what the linker makes of it when it is moved").into());
        }
        modules.push((name, program, [&placed.image[..], &placed.moves].concat(), placed));
    }

    let bodies: Vec<[u8; 32]> = modules.iter().map(|(_, _, body, _)| sha256(&[body])).collect();
    let id = Build::of(&bodies);
    let mut manifest = format!("build {}\n", hex(&id.0));
    println!("{:12} {:>7} {:>7} {:>7} {:>7} {:>7}", "", "code", "fixed", "data", "zeros", "file");
    for (name, program, body, placed) in &modules {
        let file = [&header(id)[..], body].concat();
        fs::write(folder.join(format!("{name}.mod")), &file)?;
        let (hash, image, zeros) = (hex(&sha256(&[&file])), placed.image.len(), program.pieces[0].zeros);
        writeln!(manifest, "module {name} {hash} {image} {zeros} {}", placed.moves.len())?;
        let [code, fixed, data] = program.pieces[0].sizes;
        println!("{name:12} {code:7} {fixed:7} {data:7} {zeros:7} {:7}", file.len());
    }
    fs::write(folder.join("manifest"), manifest)?;

    let more: Vec<_> = env::args_os().skip(1).collect();
    if !more.is_empty() {
        run(workspace.build("oxiflipper-firmware").env("OXIFLIPPER_MODULES", &folder).args(more))?;
    }
    Ok(())
}
