// SPDX-License-Identifier: GPL-3.0-only

//! Says where in our code the addresses of a crash are.
//!
//! ```sh
//! cargo crash < LOG            # with the firmware that `cargo firmware` made
//! cargo crash ELF < LOG        # with this one, such as the `firmware-elf` that CI keeps of each run
//! ```
//!
//! It writes the log as it came, and below each line what its addresses are. The ELF has to be the one that crashed: with
//! another build the answers are wrong and look right. An address in memory is of an app or of a part that came from the
//! card, and this does not know them.

use std::{
    env,
    error::Error,
    fs,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};

use addr2line::{
    Context,
    gimli::{Dwarf, EndianSlice, LittleEndian},
};
use object::{Object, ObjectSection, SectionKind, SymbolMap, SymbolMapName};

/// Where `cargo firmware` leaves the firmware.
const FIRMWARE: &str = "target/thumbv7em-none-eabihf/release/oxiflipper";

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/crash")?;
    let mut arguments = env::args_os().skip(1);
    let path = arguments.next().map_or_else(|| root.join(FIRMWARE), PathBuf::from);
    if arguments.next().is_some() {
        return Err("usage: cargo crash [ELF] < LOG".into());
    }
    let bytes = fs::read(&path).map_err(|why| format!("{}: {why}. `cargo firmware` makes it", path.display()))?;
    let firmware = Firmware::read(&bytes, root)?;
    if io::stdin().is_terminal() {
        eprintln!("Paste the lines of the crash, and then press Ctrl+D.");
    }
    for line in io::stdin().lines() {
        let line = line?;
        println!("{line}");
        for address in addresses(&line) {
            for place in firmware.places(address)? {
                println!("    {place}");
            }
        }
    }
    Ok(())
}

/// The numbers with eight digits in base 16, which is how the firmware writes an address.
fn addresses(line: &str) -> impl Iterator<Item = u64> {
    line.split(|letter: char| !letter.is_ascii_alphanumeric()).filter_map(|word| {
        let digits = word.strip_prefix("0x").unwrap_or(word);
        (digits.len() == 8).then(|| u64::from_str_radix(digits, 16).ok())?
    })
}

struct Firmware<'a> {
    file: object::File<'a>,
    lines: Context<EndianSlice<'a, LittleEndian>>,
    functions: SymbolMap<SymbolMapName<'a>>,
    root: &'a Path,
}

impl<'a> Firmware<'a> {
    fn read(bytes: &'a [u8], root: &'a Path) -> Result<Self, Box<dyn Error>> {
        let file = object::File::parse(bytes)?;
        let dwarf = Dwarf::load(|id| -> Result<_, object::Error> {
            let data = file.section_by_name(id.name()).map_or(Ok(&[][..]), |section| section.data())?;
            Ok(EndianSlice::new(data, LittleEndian))
        })?;
        Ok(Self { lines: Context::from_dwarf(dwarf)?, functions: file.symbol_map(), file, root })
    }

    /// The function at this address, and below it each one that it was put into. Nothing when there is no code of ours.
    fn places(&self, address: u64) -> Result<Vec<String>, Box<dyn Error>> {
        let is_code = |section: &object::Section<'_, '_>| {
            section.kind() == SectionKind::Text
                && (section.address()..section.address() + section.size()).contains(&address)
        };
        if !self.file.sections().any(|section| is_code(&section)) {
            return Ok(Vec::new());
        }
        // An odd one is where a call goes back to, and the call stands before it. Or it is the function itself.
        let starts =
            self.functions.before(address & !1).is_some_and(|function| function.address() & !1 == address & !1);
        let at = if address & 1 == 1 && !starts { (address & !1) - 2 } else { address & !1 };

        let mut places = Vec::new();
        let mut frames = self.lines.find_frames(at).skip_all_loads()?;
        while let Some(frame) = frames.next()? {
            let function = match &frame.function {
                Some(function) => function.demangle()?.into_owned(),
                None => continue,
            };
            let place = frame.location.and_then(|location| {
                let file = Path::new(location.file?);
                Some(format!(", {}:{}", file.strip_prefix(self.root).unwrap_or(file).display(), location.line?))
            });
            places.push(function + &place.unwrap_or_default());
        }
        if places.is_empty()
            && let Some(function) = self.functions.before(at)
        {
            places.push(format!("{:#}", rustc_demangle::demangle(function.name())));
        }
        for (index, place) in places.iter_mut().enumerate() {
            *place = if index == 0 { format!("{address:08x} {place}") } else { format!("         in {place}") };
        }
        Ok(places)
    }
}
