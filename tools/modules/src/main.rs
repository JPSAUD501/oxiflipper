// SPDX-License-Identifier: GPL-3.0-only

//! Makes the parts that are loaded from the card, and then the firmware that will load them and nothing else.
//!
//!     cargo modules                          only the parts, with what each takes
//!     cargo modules --example module_test    also this, with their hashes in it. What comes here is for `cargo build`
//!
//! They are in `target/modules`. A firmware only gets their hashes from here or from `cargo bundle`, right after they were
//! made. So it can not have been made with others.

use std::env;
use std::error::Error;

use oxiflipper_pack::{Workspace, run};

fn main() -> Result<(), Box<dyn Error>> {
    let workspace = Workspace::find()?;
    let parts = workspace.parts()?;
    println!("{:20} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7}", "", "code", "fixed", "data", "zeros", "file", "work");
    for part in &parts.all {
        let [code, fixed, data] = part.sizes;
        let (name, zeros, file, work) = (&part.name, part.zeros, part.file.len(), part.work);
        println!("{name:20} {code:7} {fixed:7} {data:7} {zeros:7} {file:7} {work:7}");
    }

    let more: Vec<_> = env::args_os().skip(1).collect();
    if !more.is_empty() {
        let modules = workspace.parts_folder();
        run(workspace.build("oxiflipper-firmware").env("OXIFLIPPER_MODULES", modules).args(more))?;
    }
    Ok(())
}
