// SPDX-License-Identifier: GPL-3.0-only

//! Takes the pages of each thing from where the linker has them, so that nobody has to write them down twice.

use std::{env, error::Error, fmt::Write as _, fs, ops::Range, path::Path};

const MAP: &str = "../../firmware/memory.x";
const FLASH: usize = 0x0800_0000;
const PAGE: usize = 4096;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={MAP}");
    let map = fs::read_to_string(MAP)?;
    let mut pages = String::new();
    for name in ["RESIDENT", "JOURNAL", "FLASH", "THEME", "STORE"] {
        let region = region(&map, name).ok_or_else(|| format!("{MAP} does not say which pages {name} has"))?;
        writeln!(pages, "pub const {name}: core::ops::Range<u8> = {region:?};")?;
    }
    fs::write(Path::new(&env::var("OUT_DIR")?).join("map.rs"), pages)?;
    Ok(())
}

/// The numbers of the pages in a line such as `THEME : ORIGIN = 0x080D0000, LENGTH = 8K`.
fn region(map: &str, name: &str) -> Option<Range<usize>> {
    let start = format!("{name} : ORIGIN = 0x");
    let (origin, length) = map.lines().find_map(|line| line.trim().strip_prefix(&start))?.split_once(", LENGTH = ")?;
    let from = usize::from_str_radix(origin, 16).ok()?.checked_sub(FLASH)?;
    let bytes = length.strip_suffix('K')?.parse::<usize>().ok()? * 1024;
    let is_whole = from.is_multiple_of(PAGE) && bytes.is_multiple_of(PAGE);
    is_whole.then_some(from / PAGE..(from + bytes) / PAGE)
}
