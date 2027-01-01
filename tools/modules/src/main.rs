// SPDX-License-Identifier: GPL-3.0-only

//! Makes the parts that are loaded from the card, and then the firmware that will load them and nothing else.
//!
//!     cargo modules                          only the parts, with what each takes
//!     cargo modules ibutton nfc              only those of these areas, to see that: no firmware gets hashes from this
//!     cargo modules --example module_test    also this, with their hashes in it. What comes here is for `cargo build`
//!
//! They are in `target/modules`. A firmware only gets their hashes from here or from `cargo bundle`, right after they were
//! made. So it can not have been made with others.

use std::env;
use std::error::Error;

use oxiflipper_pack::{Workspace, run};

fn main() -> Result<(), Box<dyn Error>> {
    let workspace = Workspace::find()?;
    let mut areas: Vec<String> = env::args().skip(1).collect();
    let more = areas.split_off(areas.iter().position(|word| word.starts_with('-')).unwrap_or(areas.len()));
    if !areas.is_empty() && !more.is_empty() {
        return Err("a firmware is only made with the parts of all areas".into());
    }
    let parts = if areas.is_empty() { workspace.parts()?.all } else { workspace.parts_of(&areas)? };
    println!("{:22} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7}", "", "code", "fixed", "data", "zeros", "file", "work");
    for part in &parts {
        let [code, fixed, data] = part.sizes;
        let (name, zeros, file, work) = (&part.name, part.zeros, part.length(), part.work);
        println!("{name:22} {code:7} {fixed:7} {data:7} {zeros:7} {file:7} {work:7}");
    }

    if !more.is_empty() {
        let modules = workspace.parts_folder();
        run(workspace.build("oxiflipper-firmware").env("OXIFLIPPER_MODULES", modules).args(more))?;
    }
    Ok(())
}
