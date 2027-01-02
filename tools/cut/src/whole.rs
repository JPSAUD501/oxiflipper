// SPDX-License-Identifier: GPL-3.0-only

//! The one object that has all of a program: its sections, who leads to whom, and the same object for somebody who finds
//! most of it in another program.

use std::collections::{BTreeSet, HashMap};
use std::error::Error;

use object::elf::{SHF_ALLOC, SHF_EXECINSTR, SHF_GNU_RETAIN, SHF_MERGE, SHN_ABS, SHT_SYMTAB, STT_NOTYPE, STT_SECTION};
use object::read::elf::{ElfFile32, FileHeader, SectionHeader};
use object::{Endianness, Object, ObjectSection, ObjectSymbol, RelocationTarget, SectionFlags, SectionIndex};
use rustc_demangle::demangle;

/// One function or one value.
pub struct Section {
    pub name: String,
    pub size: u64,
    pub is_code: bool,
    /// The linker takes it apart and joins the pieces, so it has no place of its own.
    is_merged: bool,
    /// Where it starts in the file.
    from: Option<u64>,
    pub leads_to: BTreeSet<usize>,
    /// What a person calls it.
    pub label: String,
    /// Many have the same, and the compiler wrote it once: some steps, or a function that only returns, such as a closure for
    /// who does not want to hear of something. The line that it notes is that of one of them.
    pub is_anyones: bool,
}

struct Symbol {
    name: String,
    value: u32,
    size: u32,
    section: Option<usize>,
    /// Where it is in the file.
    place: usize,
}

pub struct Whole {
    bytes: Vec<u8>,
    /// By the number that they have in the file.
    pub sections: HashMap<usize, Section>,
    by_name: HashMap<String, Vec<usize>>,
    symbols: Vec<Symbol>,
}

/// Where something of a finished program is, and what kind of symbol that has.
#[derive(Clone, Copy)]
pub struct Place {
    pub address: u32,
    pub kind: u8,
}

const BX_LR: &[u8] = &[0x70, 0x47];
const SYMBOL: usize = 16;
/// What the file says of a section, and where its flags are in that.
const HEADER: usize = 40;
const FLAGS: usize = 8;
/// The linker keeps it, whoever leads to it.
const KEPT: u32 = SHF_GNU_RETAIN.0 as u32;

impl Whole {
    pub fn read(mut bytes: Vec<u8>) -> Result<Self, Box<dyn Error>> {
        let file = ElfFile32::<Endianness>::parse(&*bytes)?;
        let endian = file.endian();
        let header = file.elf_header();
        let table = header.section_headers(endian, &*bytes)?;
        let table = table.iter().find(|section| section.sh_type(endian) == SHT_SYMTAB).ok_or("it has no symbols")?;
        let start = table.sh_offset(endian) as usize;

        let mut symbols = Vec::new();
        for symbol in file.symbols() {
            let place = start + SYMBOL * symbol.index().0;
            let word = |at: usize| {
                Ok::<_, String>(u32::from_le_bytes(
                    *bytes.get(place + at..).and_then(<[u8]>::first_chunk).ok_or("a symbol is cut")?,
                ))
            };
            let section = symbol.section_index().map(|index| index.0);
            symbols.push(Symbol { name: symbol.name()?.to_owned(), value: word(4)?, size: word(8)?, section, place });
        }

        let mut sections = HashMap::new();
        for section in file.sections() {
            let SectionFlags::Elf { sh_flags, .. } = section.flags() else { continue };
            let name = section.name()?;
            // Nobody unwinds a stack here, and these lead to every function.
            if !sh_flags.contains(SHF_ALLOC) || section.size() == 0 || name.starts_with(".ARM.ex") {
                continue;
            }
            let mut leads_to = BTreeSet::new();
            for (_, relocation) in section.relocations() {
                let RelocationTarget::Symbol(symbol) = relocation.target() else { continue };
                leads_to.extend(file.symbol_by_index(symbol)?.section_index().map(|SectionIndex(index)| index));
            }
            let new = Section {
                name: name.to_owned(),
                size: section.size(),
                is_code: sh_flags.contains(SHF_EXECINSTR),
                is_merged: sh_flags.contains(SHF_MERGE),
                from: section.file_range().map(|(from, _)| from),
                leads_to,
                label: name.to_owned(),
                is_anyones: section.data()? == BX_LR,
            };
            sections.insert(section.index().0, new);
        }
        for symbol in symbols.iter().filter(|symbol| !symbol.name.is_empty() && !symbol.name.starts_with('$')) {
            if let Some(section) = symbol.section.and_then(|section| sections.get_mut(&section)) {
                section.label = format!("{:#}", demangle(&symbol.name));
                section.is_anyones |= symbol.name.starts_with("OUTLINED_FUNCTION");
            }
        }
        // What a probe reads is only in the file of the program, and takes nothing of the flash. Without this the linker would
        // leave out what only a piece says.
        let headers = header.e_shoff(endian) as usize;
        let words = file.sections().filter(|section| section.name().is_ok_and(|name| name.starts_with(".defmt")));
        let words: Vec<_> = words.map(|section| headers + HEADER * section.index().0 + FLAGS).collect();
        for place in words {
            let flags = bytes.get_mut(place..).and_then(<[u8]>::first_chunk_mut).ok_or("a section is cut")?;
            *flags = (u32::from_le_bytes(*flags) | KEPT).to_le_bytes();
        }
        let mut by_name = HashMap::<_, Vec<_>>::new();
        sections.iter().for_each(|(index, section)| by_name.entry(section.name.clone()).or_default().push(*index));
        Ok(Self { bytes, sections, by_name, symbols })
    }

    /// The object, as it goes to the linker.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The section of this name, when there is one and the linker leaves it whole. Of two with one name nobody can say which
    /// is meant, and then whoever asks has its own.
    pub fn section(&self, name: &str) -> Option<usize> {
        let [one] = self.by_name.get(name)?[..] else { return None };
        (!self.sections.get(&one)?.is_merged).then_some(one)
    }

    /// The section that has this symbol.
    pub fn with(&self, name: &str) -> Option<usize> {
        self.symbols.iter().find(|symbol| symbol.name == name)?.section
    }

    /// The names of what it needs and does not have.
    pub fn asked(&self) -> impl Iterator<Item = &str> {
        self.symbols.iter().filter(|symbol| symbol.section.is_none()).map(|symbol| &*symbol.name)
    }

    /// Every name of something in a section, with that and where it is in there.
    pub fn named(&self) -> impl Iterator<Item = (&str, (usize, u32))> {
        self.symbols.iter().filter_map(|symbol| Some((&*symbol.name, (symbol.section?, symbol.value))))
    }

    /// The names that end like this, without it.
    pub fn names<'a>(&'a self, end: &'a str) -> impl Iterator<Item = &'a str> {
        let there = self.symbols.iter().filter(|symbol| symbol.section.is_some());
        there.filter_map(move |symbol| symbol.name.strip_suffix(end))
    }

    /// The symbols of sections that have a place, with the one that follows for each.
    pub fn expected<'a>(&'a self, places: &'a HashMap<usize, u32>) -> impl Iterator<Item = (&'a str, u32)> {
        self.symbols
            .iter()
            .filter(|symbol| !symbol.name.is_empty() && !symbol.name.starts_with('$'))
            .filter_map(|symbol| Some((&*symbol.name, places.get(&symbol.section?)?.wrapping_add(symbol.value))))
    }

    /// The bytes of a symbol in the object, to read them or to fill them in.
    pub fn bytes_of(&self, name: &str) -> Option<&[u8]> {
        self.bytes.get(self.range_of(name)?)
    }

    fn range_of(&self, name: &str) -> Option<std::ops::Range<usize>> {
        let symbol = self.symbols.iter().find(|symbol| symbol.name == name)?;
        let from = self.sections.get(&symbol.section?)?.from? as usize + symbol.value as usize;
        Some(from..from + symbol.size as usize)
    }

    /// The object in which these symbols have other bytes, from the place that is given with them.
    pub fn filled(&self, with: &[(String, usize, Vec<u8>)]) -> Result<Vec<u8>, String> {
        let mut bytes = self.bytes.clone();
        for (name, at, new) in with {
            let range = self.range_of(name).ok_or_else(|| format!("{name} has no bytes"))?;
            let place = bytes.get_mut(range).and_then(|all| all.get_mut(*at..*at + new.len()));
            place.ok_or_else(|| format!("{name} is too short"))?.copy_from_slice(new);
        }
        Ok(bytes)
    }

    /// The object for a program that runs beside another one. What that other one has is not taken from here any more, only
    /// where it is: `places` are of its sections, and `others` of what it has by name and this object does not.
    pub fn beside(&self, places: &HashMap<usize, u32>, others: &HashMap<String, Place>) -> Vec<u8> {
        let mut bytes = self.bytes.clone();
        for symbol in &self.symbols {
            let info = bytes[symbol.place + 12];
            let (value, kind) = match symbol.section {
                Some(section) => match places.get(&section) {
                    Some(address) => (address.wrapping_add(symbol.value), info & 15),
                    None => continue,
                },
                None => match others.get(&symbol.name) {
                    Some(place) => (place.address, place.kind),
                    None => continue,
                },
            };
            // One of a section can not be nowhere.
            let is_section = kind == STT_SECTION.0;
            let kind = if is_section { STT_NOTYPE.0 } else { kind };
            let place = &mut bytes[symbol.place..symbol.place + SYMBOL];
            if is_section {
                place[..4].fill(0);
            }
            place[4..8].copy_from_slice(&value.to_le_bytes());
            place[12] = info & 0xF0 | kind;
            place[14..].copy_from_slice(&SHN_ABS.0.to_le_bytes());
        }
        bytes
    }

    /// These sections and all that they lead to, and nothing that is left out or that only that leads to.
    pub fn led_to(&self, from: impl IntoIterator<Item = usize>, is_in: impl Fn(usize) -> bool) -> BTreeSet<usize> {
        let (mut all, mut next) = (BTreeSet::new(), from.into_iter().collect::<Vec<_>>());
        while let Some(index) = next.pop() {
            if let Some(section) = self.sections.get(&index).filter(|_| is_in(index) && all.insert(index)) {
                next.extend(&section.leads_to);
            }
        }
        all
    }

    /// The sections among these that lead to this one.
    pub fn callers<'a>(&'a self, of: usize, among: &'a HashMap<usize, u32>) -> impl Iterator<Item = &'a Section> {
        among.keys().filter_map(|index| self.sections.get(index)).filter(move |section| section.leads_to.contains(&of))
    }
}
