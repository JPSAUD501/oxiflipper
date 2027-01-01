// SPDX-License-Identifier: GPL-3.0-only

//! A program for the chip, and which line each address in it comes from.

use std::{collections::HashMap, error::Error, fs, path::Path};

use addr2line::{
    Context,
    gimli::{Dwarf, EndianSlice, LittleEndian},
};
use object::{Object, ObjectSection, ObjectSymbol, SymbolKind};

pub struct Program {
    bytes: Vec<u8>,
}

impl Program {
    pub fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
        let bytes = fs::read(path).map_err(|why| format!("{}: {why}", path.display()))?;
        object::File::parse(&*bytes).map_err(|why| format!("{} is no program: {why}", path.display()))?;
        Ok(Self { bytes })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The first eight digits of the number that the linker gave it, as the device shows them.
    pub fn build(&self) -> Result<Option<String>, Box<dyn Error>> {
        let id = object::File::parse(&*self.bytes)?.build_id()?;
        Ok(id.and_then(|id| id.first_chunk::<4>()).map(|first| format!("{:08x}", u32::from_be_bytes(*first))))
    }

    /// What was written at each address: the function and the line, and below them those that it became a part of.
    pub fn lines(&self, places: &[u32], root: &Path) -> Result<HashMap<u32, Vec<String>>, Box<dyn Error>> {
        let file = object::File::parse(&*self.bytes)?;
        let dwarf = Dwarf::load(|id| -> Result<_, object::Error> {
            let data = file.section_by_name(id.name()).map_or(Ok(&[][..]), |section| section.data())?;
            Ok(EndianSlice::new(data, LittleEndian))
        })?;
        let context = Context::from_dwarf(dwarf)?;
        let mut found = HashMap::new();
        for place in places {
            let mut lines = Vec::new();
            let mut frames = context.find_frames((*place).into()).skip_all_loads()?;
            while let Some(frame) = frames.next()? {
                let name = frame.function.as_ref().map(|function| function.demangle()).transpose()?;
                let name = name.map_or_else(|| function(&file, *place), |name| Some(name.into_owned()));
                let source = frame.location.and_then(|at| {
                    let path = Path::new(at.file?);
                    let path = path.strip_prefix(root).unwrap_or(path).display();
                    // The compiler makes one call of those that do the same, such as two panics, and keeps the line of none.
                    let lost = || format!("{path}, one of several lines");
                    Some(at.line.map_or_else(lost, |line| format!("{path}:{line}")))
                });
                lines.extend(name.into_iter().chain(source).reduce(|name, source| format!("{name}, {source}")));
            }
            if lines.is_empty() {
                // An app has only the names.
                lines.push(function(&file, *place).unwrap_or_else(|| "there is no function here".to_owned()));
            }
            found.insert(*place, lines);
        }
        Ok(found)
    }
}

/// The name of the function that has this address.
fn function(file: &object::File<'_>, address: u32) -> Option<String> {
    let has_it = |symbol: &object::Symbol<'_, '_>| {
        let start = symbol.address() & !1;
        symbol.kind() == SymbolKind::Text && (start..start + symbol.size()).contains(&address.into())
    };
    let symbol = file.symbols().find(has_it)?;
    Some(format!("{:#}", rustc_demangle::demangle(symbol.name().ok()?)))
}
