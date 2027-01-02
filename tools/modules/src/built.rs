// SPDX-License-Identifier: GPL-3.0-only

//! What is in a program for the chip: how large it is, its functions, and where each was written.

use std::collections::HashMap;
use std::error::Error;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use gimli::{AttributeValue, DwAt, EndianSlice, LittleEndian, SectionId};
use object::elf::SHF_ALLOC;
use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget, SectionFlags, SectionIndex, SymbolKind};

type Slice<'a> = EndianSlice<'a, LittleEndian>;

/// Where memory starts.
pub const MEMORY: u64 = 0x2000_0000;

#[derive(Default)]
pub struct Program {
    /// All that is in flash, with what static memory starts with.
    pub flash: u64,
    /// The memory that nothing static takes, with the stack at its end. Only the firmware has it.
    pub free: Option<Range<u64>>,
    /// The memory for what comes and goes. Only the firmware has it.
    pub arena: Option<Range<u64>>,
    /// By address.
    pub functions: Vec<Function>,
    /// What has a name and is no code: constants and what is always in memory.
    pub values: Vec<Value>,
    /// Each part of the program that the chip has, by its name in the linker script.
    pub sections: Vec<Section>,
    /// The most bytes that an `async` function or block keeps while it waits.
    pub largest_future: u64,
    /// Every place in a source file that it has in its flash, as `file:line`. A panic hands one over, and so does whatever has
    /// `#[track_caller]`.
    pub places: Vec<String>,
    /// Where the vector table points, with a zero where it points nowhere. The first is where the program starts.
    pub handlers: Vec<u64>,
    /// Whom each number of a short call leads to, and in the lowest bit whether it is called. tools/cut writes them.
    pub short_calls: Vec<u32>,
}

pub struct Function {
    pub name: String,
    pub address: u64,
    pub size: u64,
    /// Where it was written, from the root of the checkout, or whole when it is somewhere else. Nothing when the compiler
    /// did not describe it, as in its own helpers.
    pub file: Option<String>,
    /// Its instructions, without the numbers that stand between them.
    pub code: Vec<(u64, Vec<u8>)>,
}

pub struct Value {
    pub name: String,
    pub address: u64,
    pub size: u64,
    /// As of a function.
    pub file: Option<String>,
}

pub struct Section {
    pub name: String,
    pub address: u64,
    pub size: u64,
    /// It starts with what the flash has for it, and not as zeros or as whatever is there.
    pub is_in_flash: bool,
}

/// A function or a value as the compiler described it.
struct Entry {
    file: Option<String>,
    /// Another entry, which has what this one does not say.
    origin: Option<usize>,
    address: Option<u64>,
}

impl Program {
    /// `root` is the checkout that it was built in.
    pub fn read(bytes: &[u8], root: &Path) -> Result<Self, Box<dyn Error>> {
        let file = object::File::parse(bytes)?;
        let (entries, largest_future) = describe(&file, root)?;
        let handlers = match file.section_by_name(".vector_table") {
            // The first word is where the stack starts.
            Some(table) => table.data()?.as_chunks::<4>().0.iter().skip(1).map(address_of).collect(),
            None => Vec::new(),
        };
        let sources = sources(&entries);
        let functions = functions(&file, &sources)?;
        let (values, sections) = (values(&file, &sources)?, sections(&file)?);
        let place = |name| file.symbols().find(|symbol| symbol.name() == Ok(name)).map(|symbol| symbol.address());
        // Both are from the linker script of cortex-m-rt.
        let free = place("__sheap").zip(place("_stack_start")).map(|(start, end)| start..end);
        // These from `firmware/memory.x`.
        let arena = place("_arena_start").zip(place("_arena_end")).map(|(start, end)| start..end);
        let flash = sections.iter().filter(|section| section.is_in_flash).map(|section| section.size).sum();
        let places = places(&file)?;
        let short_calls = match values.iter().find(|value| value.name == "_short_calls") {
            Some(table) => {
                Self::bytes_of(bytes, table)?.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect()
            }
            None => Vec::new(),
        };
        Ok(Self { flash, free, arena, functions, values, sections, largest_future, places, handlers, short_calls })
    }

    /// How often this is among the constants of a program, which is given as [`Program::read`] takes it.
    pub fn count(bytes: &[u8], words: &[u8]) -> Result<usize, Box<dyn Error>> {
        let file = object::File::parse(bytes)?;
        let mut count = 0;
        for name in [".text", ".rodata"] {
            let Some(section) = file.section_by_name(name) else { continue };
            count += section.data()?.windows(words.len()).filter(|window| *window == words).count();
        }
        Ok(count)
    }

    /// What a constant of the program has in it, which is given as [`Program::read`] takes it.
    pub fn bytes_of(bytes: &[u8], value: &Value) -> Result<Vec<u8>, Box<dyn Error>> {
        let file = object::File::parse(bytes)?;
        for section in file.sections().filter(is_in_memory) {
            if let Some(found) = section.data_range(value.address, value.size)? {
                return Ok(found.to_vec());
            }
        }
        Err(format!("{} is not in the program", value.name).into())
    }

    pub fn name_of(&self, address: u64) -> String {
        let found = self.functions.binary_search_by_key(&address, |function| function.address);
        found.map_or_else(|_| format!("{address:#010x}"), |at| self.functions[at].name.clone())
    }
}

/// What defmt keeps for the computer, and what is for a debugger, is not.
fn is_in_memory(section: &object::Section<'_, '_>) -> bool {
    matches!(section.flags(), SectionFlags::Elf { sh_flags, .. } if sh_flags.contains(SHF_ALLOC))
}

fn sections(file: &object::File<'_>) -> Result<Vec<Section>, Box<dyn Error>> {
    let read = |section: object::Section<'_, '_>| {
        let name = section.name()?.to_owned();
        let is_in_flash = section.file_range().is_some();
        Ok(Section { name, address: section.address(), size: section.size(), is_in_flash })
    };
    file.sections().filter(is_in_memory).map(read).collect()
}

fn values(file: &object::File<'_>, sources: &HashMap<u64, String>) -> Result<Vec<Value>, Box<dyn Error>> {
    let mut values = Vec::new();
    for symbol in file.symbols().filter(|symbol| symbol.kind() == SymbolKind::Data && symbol.size() > 0) {
        let name = format!("{:#}", rustc_demangle::demangle(symbol.name()?));
        let address = symbol.address();
        values.push(Value { name, address, size: symbol.size(), file: sources.get(&address).cloned() });
    }
    values.sort_by_key(|value| value.address);
    values.dedup_by_key(|value| value.address);
    Ok(values)
}

/// Finds each `core::panic::Location` by what is in it: where the name of a file is, how long that is, a line and a column.
fn places(file: &object::File<'_>) -> Result<Vec<String>, Box<dyn Error>> {
    const LONGEST: u32 = 512;
    let mut there = Vec::new();
    for section in file.sections().filter(is_in_memory) {
        there.push((section.address(), section.data()?));
    }
    let name = |at: u32, length: u32| {
        let (start, bytes) = there
            .iter()
            .rev()
            .find(|(start, bytes)| u64::from(at).checked_sub(*start).is_some_and(|from| from < bytes.len() as u64))?;
        let from = (u64::from(at) - start) as usize;
        let name = str::from_utf8(bytes.get(from..from + length as usize)?).ok()?;
        name.ends_with(".rs").then_some(name)
    };
    let mut places = Vec::new();
    for (_, bytes) in &there {
        let words: Vec<_> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        for place in words.windows(4) {
            let [at, length @ 4..=LONGEST, line, 1..=LONGEST] = *place else { continue };
            places.extend(name(at, length).map(|name| format!("{name}:{line}")));
        }
    }
    places.sort();
    Ok(places)
}

/// The address of a function, without the bit that says it is Thumb.
fn address_of(word: &[u8; 4]) -> u64 {
    u64::from(u32::from_le_bytes(*word) & !1)
}

fn functions(file: &object::File<'_>, sources: &HashMap<u64, String>) -> Result<Vec<Function>, Box<dyn Error>> {
    // `$t` starts instructions, and `$d` the numbers that they load.
    let mut marks: Vec<(u64, bool)> = file
        .symbols()
        .filter_map(|symbol| {
            let name = symbol.name().ok()?;
            let is_code = name.starts_with("$t");
            (is_code || name.starts_with("$d")).then_some((symbol.address(), is_code))
        })
        .collect();
    marks.sort_unstable();

    let mut functions = Vec::new();
    for symbol in file.symbols().filter(|symbol| symbol.kind() == SymbolKind::Text && symbol.size() > 0) {
        let address = symbol.address() & !1;
        let Some(index) = symbol.section_index() else { continue };
        let section = file.section_by_index(index)?;
        let bytes = section.data()?;
        let end = address + symbol.size();
        let first = marks.partition_point(|(at, _)| *at <= address).saturating_sub(1);
        let mut code = Vec::new();
        for (index, (at, is_code)) in marks.iter().enumerate().skip(first).take_while(|(_, (at, _))| *at < end) {
            let from = (*at).max(address);
            let to = marks.get(index + 1).map_or(end, |(next, _)| (*next).min(end));
            if *is_code && from < to {
                let within = (from - section.address()) as usize..(to - section.address()) as usize;
                code.push((from, bytes[within].to_vec()));
            }
        }
        let name = format!("{:#}", rustc_demangle::demangle(symbol.name()?));
        functions.push(Function { name, address, size: symbol.size(), file: sources.get(&address).cloned(), code });
    }
    functions.sort_by_key(|function| function.address);
    // Two names for the same code are one function.
    functions.dedup_by_key(|function| function.address);
    Ok(functions)
}

/// The file in which what is at each address was written. What the linker left out is described as if it were at 0.
fn sources(entries: &HashMap<usize, Entry>) -> HashMap<u64, String> {
    let mut sources = HashMap::new();
    for entry in entries.values() {
        let Some(address) = entry.address else { continue };
        let mut from = entry;
        while from.file.is_none()
            && let Some(origin) = from.origin.and_then(|origin| entries.get(&origin))
        {
            from = origin;
        }
        if let Some(file) = &from.file {
            sources.insert(address, file.clone());
        }
    }
    sources
}

/// `lines` takes the place of the section that has the lines, when there is one.
pub(crate) fn dwarf<'a>(
    file: &object::File<'a>,
    lines: Option<&'a [u8]>,
) -> Result<gimli::Dwarf<Slice<'a>>, object::Error> {
    gimli::Dwarf::load(|id| {
        let own = lines.filter(|_| id == SectionId::DebugLine).map(Ok);
        let data = own.or_else(|| Some(file.section_by_name(id.name())?.data())).unwrap_or(Ok(&[]))?;
        Ok(EndianSlice::new(data, LittleEndian))
    })
}

/// Reads what the compiler wrote for a debugger: the functions, and how large the largest future is.
fn describe(file: &object::File<'_>, root: &Path) -> Result<(HashMap<usize, Entry>, u64), Box<dyn Error>> {
    let dwarf = dwarf(file, None)?;
    let (mut found, mut largest) = (HashMap::new(), 0);
    let mut units = dwarf.units();
    while let Some(header) = units.next()? {
        let start = header.debug_info_offset().map_or(0, |offset| offset.0);
        let unit = dwarf.unit(header)?;
        let files = files(&dwarf, &unit, root)?;
        let mut cursor = unit.entries();
        while let Some(entry) = cursor.next_dfs()? {
            let get = |name: DwAt| entry.attr_value(name);
            let name = match get(gimli::DW_AT_name) {
                Some(name) => Some(dwarf.attr_string(&unit, name)?.to_string_lossy().into_owned()),
                None => None,
            };
            let is_future = name.as_deref().is_some_and(|name| name.starts_with("{async_"));
            if entry.tag() == gimli::DW_TAG_structure_type && is_future {
                let bytes = get(gimli::DW_AT_byte_size).and_then(|bytes| bytes.udata_value());
                largest = largest.max(bytes.unwrap_or(0));
            }
            if [gimli::DW_TAG_subprogram, gimli::DW_TAG_variable].contains(&entry.tag()) {
                let file = match get(gimli::DW_AT_decl_file) {
                    Some(AttributeValue::FileIndex(index)) => files.get(&index).cloned(),
                    _ => None,
                };
                let origin = match get(gimli::DW_AT_specification).or(get(gimli::DW_AT_abstract_origin)) {
                    Some(AttributeValue::UnitRef(offset)) => Some(start + offset.0),
                    Some(AttributeValue::DebugInfoRef(offset)) => Some(offset.0),
                    _ => None,
                };
                let address = match (get(gimli::DW_AT_low_pc), get(gimli::DW_AT_location)) {
                    // Without the bit that says it is Thumb.
                    (Some(value), _) => dwarf.attr_address(&unit, value)?.map(|address| address & !1),
                    (None, Some(AttributeValue::Exprloc(place))) => match place.operations(unit.encoding()).next()? {
                        Some(gimli::Operation::Address { address }) => Some(address),
                        _ => None,
                    },
                    _ => None,
                };
                found.insert(start + entry.offset().0, Entry { file, origin, address });
            }
        }
    }
    Ok((found, largest))
}

/// A section of an object that has code of this source file.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub struct Line {
    /// The number of the section in the object.
    pub section: usize,
    pub file: String,
    /// The first place of it in the section.
    pub at: u64,
}

/// Where the code of these source files is in an object that nobody linked yet, also where a function of them was written
/// into another one.
pub fn lines(object: &[u8], root: &Path, is_wanted: impl Fn(&str) -> bool) -> Result<Vec<Line>, Box<dyn Error>> {
    let file = object::File::parse(object)?;
    // All sections start at 0, so each gets a place of its own behind the one before.
    let (mut starts, mut end) = (Vec::new(), 0);
    for section in file.sections().filter(is_in_memory) {
        starts.push((end, section.index()));
        end += section.size() + 1;
    }
    let of_sections: HashMap<_, _> = starts.iter().map(|(start, index)| (*index, *start)).collect();
    let lines = file.section_by_name(SectionId::DebugLine.name()).ok_or("the object does not say where it is from")?;
    let mut bytes = lines.data()?.to_vec();
    for (place, relocation) in lines.relocations() {
        let RelocationTarget::Symbol(symbol) = relocation.target() else { continue };
        let symbol = file.symbol_by_index(symbol)?;
        let start = symbol.section_index().and_then(|index| of_sections.get(&index)).ok_or("a line is nowhere")?;
        let word = bytes.get_mut(place as usize..).and_then(<[u8]>::first_chunk_mut).ok_or("a line is cut")?;
        let at = u64::from(u32::from_le_bytes(*word)) + start + (symbol.address() & !1);
        *word = u32::try_from(at)?.to_le_bytes();
    }

    let dwarf = dwarf(&file, Some(&bytes))?;
    let (mut found, mut units) = (Vec::new(), dwarf.units());
    while let Some(header) = units.next()? {
        let unit = dwarf.unit(header)?;
        let files = files(&dwarf, &unit, root)?;
        let Some(program) = unit.line_program.clone() else { continue };
        let mut rows = program.rows();
        while let Some((_, row)) = rows.next_row()? {
            let Some(file) = files.get(&row.file_index()).filter(|file| !row.end_sequence() && is_wanted(file)) else {
                continue;
            };
            let after = starts.partition_point(|(start, _)| *start <= row.address());
            if let Some((start, SectionIndex(section))) = after.checked_sub(1).map(|index| starts[index]) {
                found.push(Line { section, at: row.address() - start, file: file.clone() });
            }
        }
    }
    found.sort_unstable();
    found.dedup_by(|next, one| (next.section, &next.file) == (one.section, &one.file));
    Ok(found)
}

/// The paths of the files that a unit names by a number.
fn files(
    dwarf: &gimli::Dwarf<Slice<'_>>,
    unit: &gimli::Unit<Slice<'_>>,
    root: &Path,
) -> Result<HashMap<u64, String>, Box<dyn Error>> {
    let Some(program) = &unit.line_program else { return Ok(HashMap::new()) };
    let header = program.header();
    let home = unit.comp_dir.map(|home| home.to_string_lossy().into_owned()).unwrap_or_default();
    let mut files = HashMap::new();
    for (index, file) in header.file_names().iter().enumerate() {
        // They counted from 1 before version 5.
        let index = index as u64 + u64::from(header.version() < 5);
        let mut path = Path::new(&home).to_path_buf();
        for part in [file.directory(header), Some(file.path_name())].into_iter().flatten() {
            path.push(&*dwarf.attr_string(unit, part)?.to_string_lossy());
        }
        // A module with a `#[path]` can go up and down again.
        let path = path.components().fold(PathBuf::new(), |mut path, part| {
            match part {
                Component::ParentDir => _ = path.pop(),
                part => path.push(part),
            }
            path
        });
        let path = path.strip_prefix(root).unwrap_or(&path);
        files.insert(index, path.to_string_lossy().into_owned());
    }
    Ok(files)
}
