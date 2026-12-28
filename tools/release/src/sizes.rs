// SPDX-License-Identifier: GPL-3.0-only

//! How large each piece of a release is, beside the most that it may have. What `cargo budget` knows comes from it.

use std::fmt::Write as _;

use oxiflipper_oxi::app::Package;
use oxiflipper_rescue::{LARGEST_UPDATER, PAGE, Page, Program};

use crate::{Files, Result};

/// What comes before the flash in `firmware.dfu`: the head of the file, of its target and of its one piece.
const HEAD: usize = 11 + 274 + 8;
/// What comes after it: who the file is for, and its sum.
const TAIL: usize = 16;

pub fn write(package: &Files, apps: &[Package], budget: &str) -> Result<String> {
    let bytes = |name: &str| package.get(name).ok_or_else(|| format!("the package has no {name}"));
    let flash = bytes("firmware.dfu")?;
    let flash = flash.get(HEAD..flash.len().saturating_sub(TAIL)).ok_or("the firmware is cut")?;
    let room = Program::RESIDENT - Program::MARK;
    // Behind its end the flash is as after an erase.
    let resident = flash.iter().take(room).rposition(|byte| *byte != 0xff).map_or(0, |last| last + 1);
    let firmware = usize::from(Page::FIRMWARE) * PAGE;

    let mut sizes = "# How large it is\n\nIn bytes.\n\n\
                     | Beside the firmware | Takes | At most | Left |\n| --- | ---: | ---: | ---: |\n"
        .to_owned();
    for (name, takes, most) in
        [("The part that always stays", resident, room), ("The updater", bytes("updater.bin")?.len(), LARGEST_UPDATER)]
    {
        let left = most.checked_sub(takes).ok_or_else(|| format!("{name} takes {takes} bytes, and may take {most}"))?;
        writeln!(sizes, "| {name} | {takes} | {most} | {left} |")?;
    }
    write!(
        sizes,
        "\nThe firmware is {} bytes in the flash, behind the {firmware} of what stays and of its journal.\n\n{budget}\n\n",
        flash.len().saturating_sub(firmware)
    )?;
    sizes += "## Apps\n\nWhat fits in the memory for them opens. The packer refuses any other.\n\n\
              | App | File | Memory while it is open |\n| --- | ---: | ---: |\n";
    for app in apps {
        writeln!(sizes, "| {} {} | {} | {} |", app.name, app.version, app.content.len(), app.memory)?;
    }
    sizes += "\n## The package\n\n| File | Size |\n| --- | ---: |\n";
    for (name, bytes) in package {
        writeln!(sizes, "| `{name}` | {} |", bytes.len())?;
    }
    Ok(sizes)
}
