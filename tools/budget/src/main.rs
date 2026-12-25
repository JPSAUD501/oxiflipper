// SPDX-License-Identifier: GPL-3.0-only

//! Says what each crate takes on the chip, alone and in one image with all the others, and fails when a limit is passed
//! or when a crate offers something that was not measured.
//!
//! ```sh
//! cargo budget                      # the table
//! cargo budget --base ../before     # and what changed since that checkout
//! ```
//!
//! The sizes are those of real programs, linked as the firmware is. `crates/everything` calls what each crate offers.

mod checkout;
mod measure;
mod offers;
mod program;
mod stack;
mod table;

use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use checkout::Checkout;
use measure::Measure;
use table::number;

/// Flash for the image with everything. The linker stops at the 860 KB that the radio stack leaves, and what is between
/// is for what is not written yet.
const FLASH_LIMIT: u64 = 800 * 1024;
/// Memory outside of the arena that areas and modules share: what is static, and the stack.
const MEMORY_LIMIT: u64 = 52 * 1024;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let base = match (arguments.next().as_deref(), arguments.next(), arguments.next()) {
        (None, ..) => None,
        (Some("--base"), Some(folder), None) => Some(PathBuf::from(folder)),
        _ => return Err("usage: cargo budget [--base <another checkout>]".into()),
    };

    let checkout = Checkout::open(Path::new("."))?.ok_or("this is not a checkout with crates/everything")?;
    let mut wrong = Vec::new();
    for name in checkout.not_measured()? {
        wrong.push(format!("`{name}` runs on the device and is not in crates/everything"));
    }
    for one in &checkout.crates {
        for offer in checkout.not_called(one)? {
            wrong.push(format!("crates/everything/src/{}.rs does not call `{offer}`", one.name));
        }
    }

    let before = match &base {
        Some(folder) => Checkout::open(folder)?.map(|base| Measure::of(&base)).transpose()?,
        None => None,
    };
    let now = Measure::of(&checkout)?;
    println!("{}", table::write(&now, before.as_ref()));
    if base.is_some() && before.is_none() {
        println!("\nThe base has no `crates/everything`, so there is nothing to compare with.");
    }

    let (flash, memory) = (now.together.size.flash(), now.together.memory());
    for (what, takes, limit) in [("flash", flash, FLASH_LIMIT), ("memory", memory, MEMORY_LIMIT)] {
        if takes > limit {
            wrong.push(format!(
                "all of it together takes {} bytes of {what} more than the limit of {}",
                number(takes - limit),
                number(limit)
            ));
        }
    }
    if wrong.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    println!("\n### Not right\n");
    for one in &wrong {
        println!("- {one}");
    }
    Ok(ExitCode::FAILURE)
}
