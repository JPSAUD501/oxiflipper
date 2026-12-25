// SPDX-License-Identifier: GPL-3.0-only

//! What is in a program for the chip: how large it is, its functions, and where each was written.

use std::collections::HashMap;
use std::error::Error;
use std::path::Path;

use gimli::{AttributeValue, DwAt, EndianSlice, LittleEndian};
use object::{Object, ObjectSection, ObjectSymbol, SectionFlags, SymbolKind, elf};

type Slice<'a> = EndianSlice<'a, LittleEndian>;

const FLASH: u64 = 0x0800_0000;
const MEMORY: u64 = 0x2000_0000;

pub struct Program {
    pub size: Size,
    /// By address.
    pub functions: Vec<Function>,
    /// The most bytes that an `async` function or block keeps while it waits.
    pub largest_future: u64,
    /// Where the vector table points, with a zero where it points nowhere. The first is where the program starts.
    pub handlers: Vec<u64>,
    /// How urgent each interrupt is, by its number, with 0 as the most. Only the firmware has it.
    pub urgency: Vec<u8>,
}

#[derive(Clone, Copy, Default)]
pub struct Size {
    pub code: u64,
    /// Whatever else is in flash, with what static memory starts with.
    pub constants: u64,
    /// Static memory.
    pub memory: u64,
}

pub struct Function {
    pub name: String,
    pub address: u64,
    pub size: u64,
    /// Nothing when the compiler did not describe it, as in its own helpers.
    pub source: Option<Source>,
    /// Its instructions, without the numbers that stand between them.
    pub code: Vec<(u64, Vec<u8>)>,
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Source {
    /// From the root of the checkout, or whole when it is somewhere else.
    pub file: String,
    pub line: u64,
    pub part: Part,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Part {
    Function,
    /// What runs when the future of an `async` function is asked to go on, and not the call that makes the future.
    Future,
}

/// A function as the compiler described it.
struct Entry {
    is_future: bool,
    place: Option<(String, u64)>,
    /// Another entry, which has what this one does not say.
    origin: Option<usize>,
    address: Option<u64>,
}

impl Size {
    pub const fn flash(self) -> u64 {
        self.code + self.constants
    }

    /// What this has more than the other.
    pub const fn over(self, other: Self) -> Self {
        Self {
            code: self.code.saturating_sub(other.code),
            constants: self.constants.saturating_sub(other.constants),
            memory: self.memory.saturating_sub(other.memory),
        }
    }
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
        let functions = functions(&file, &sources(&entries))?;
        Ok(Self { size: size(&file), functions, largest_future, handlers, urgency: urgency(&file)?.to_vec() })
    }
}

fn size(file: &object::File<'_>) -> Size {
    let mut size = Size::default();
    for section in file.sections() {
        let SectionFlags::Elf { sh_flags, .. } = section.flags() else { continue };
        // What defmt keeps for the computer has no address.
        if sh_flags.0 & elf::SHF_ALLOC.0 == 0 || section.address() < FLASH {
            continue;
        }
        if section.address() >= MEMORY {
            size.memory += section.size();
            // It also takes flash when it does not start as zeros.
            size.constants += section.file_range().map_or(0, |(_, length)| length);
        } else if sh_flags.0 & elf::SHF_EXECINSTR.0 != 0 {
            size.code += section.size();
        } else {
            size.constants += section.size();
        }
    }
    size
}

/// The table in `firmware/src/interrupts.rs`.
fn urgency<'a>(file: &object::File<'a>) -> Result<&'a [u8], Box<dyn Error>> {
    let is_it = |name: &str| format!("{:#}", rustc_demangle::demangle(name)).ends_with("::interrupts::URGENCY");
    let Some(table) = file.symbols().find(|symbol| symbol.name().is_ok_and(is_it)) else { return Ok(&[]) };
    let section = file.section_by_index(table.section_index().ok_or("the urgency of the interrupts is nowhere")?)?;
    Ok(section.data_range(table.address(), table.size())?.unwrap_or_default())
}

/// The address of a function, without the bit that says it is Thumb.
fn address_of(word: &[u8; 4]) -> u64 {
    u64::from(u32::from_le_bytes(*word) & !1)
}

fn functions(file: &object::File<'_>, sources: &HashMap<u64, Source>) -> Result<Vec<Function>, Box<dyn Error>> {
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
        functions.push(Function { name, address, size: symbol.size(), source: sources.get(&address).cloned(), code });
    }
    functions.sort_by_key(|function| function.address);
    // Two names for the same code are one function.
    functions.dedup_by_key(|function| function.address);
    Ok(functions)
}

/// Where the function at each address was written.
fn sources(entries: &HashMap<usize, Entry>) -> HashMap<u64, Source> {
    let mut sources = HashMap::new();
    for entry in entries.values() {
        // What the linker left out is still described, with no address.
        let Some(address) = entry.address.filter(|address| *address >= FLASH) else { continue };
        let mut from = entry;
        while from.place.is_none()
            && let Some(origin) = from.origin.and_then(|origin| entries.get(&origin))
        {
            from = origin;
        }
        if let Some((file, line)) = &from.place {
            let part = if from.is_future { Part::Future } else { Part::Function };
            sources.insert(address & !1, Source { file: file.clone(), line: *line, part });
        }
    }
    sources
}

/// Reads what the compiler wrote for a debugger: the functions, and how large the largest future is.
fn describe(file: &object::File<'_>, root: &Path) -> Result<(HashMap<usize, Entry>, u64), Box<dyn Error>> {
    let dwarf = gimli::Dwarf::load(|id| -> Result<_, object::Error> {
        let data = file.section_by_name(id.name()).map_or(Ok(&[][..]), |section| section.data())?;
        Ok(EndianSlice::new(data, LittleEndian))
    })?;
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
            if entry.tag() == gimli::DW_TAG_subprogram {
                let file = match get(gimli::DW_AT_decl_file) {
                    Some(AttributeValue::FileIndex(index)) => files.get(&index).cloned(),
                    _ => None,
                };
                let line = get(gimli::DW_AT_decl_line).and_then(|line| line.udata_value());
                let origin = match get(gimli::DW_AT_specification).or(get(gimli::DW_AT_abstract_origin)) {
                    Some(AttributeValue::UnitRef(offset)) => Some(start + offset.0),
                    Some(AttributeValue::DebugInfoRef(offset)) => Some(offset.0),
                    _ => None,
                };
                let address = match get(gimli::DW_AT_low_pc) {
                    Some(value) => dwarf.attr_address(&unit, value)?,
                    None => None,
                };
                found.insert(start + entry.offset().0, Entry { is_future, place: file.zip(line), origin, address });
            }
        }
    }
    Ok((found, largest))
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
        let path = path.strip_prefix(root).unwrap_or(&path);
        files.insert(index, path.to_string_lossy().into_owned());
    }
    Ok(files)
}
