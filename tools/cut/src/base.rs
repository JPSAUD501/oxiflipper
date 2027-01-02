// SPDX-License-Identifier: GPL-3.0-only

//! The firmware without its pieces. Nothing in it leads to one, so the linker leaves them out by itself, and here is what
//! it did.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fs;
use std::path::Path;

use object::elf::{SHF_ALLOC, STT_FUNC, STT_NOTYPE};
use object::read::elf::{ElfFile32, Sym};
use object::{Endianness, Object, ObjectSection, ObjectSymbol, SectionFlags};

use crate::given::Given;
use crate::whole::{Place, Whole};

pub struct Base {
    pub bytes: Vec<u8>,
    /// Where each section of the object is.
    pub places: HashMap<usize, u32>,
    /// Where each name is that the object does not have itself: what comes from a library, and what the linker script says.
    pub others: HashMap<String, Place>,
    /// By where it starts.
    functions: BTreeMap<u32, Function>,
}

pub struct Function {
    pub name: String,
    size: u64,
    is_empty: bool,
    /// Steps that the compiler took out of many are the same, and at the same place.
    pub is_also_steps: bool,
}

impl Function {
    pub fn new<'d>(file: &impl Object<'d>, symbol: &impl ObjectSymbol<'d>) -> Result<Self, Box<dyn Error>> {
        const BX_LR: &[u8] = &[0x70, 0x47];
        let (at, size) = (symbol.address() & !1, symbol.size());
        let section = symbol.section_index().map(|index| file.section_by_index(index)).transpose()?;
        let code = section.map(|section| section.data_range(at, size)).transpose()?.flatten();
        Ok(Self { name: symbol.name()?.to_owned(), size, is_empty: code == Some(BX_LR), is_also_steps: false })
    }

    /// Many have the same, and the compiler wrote it once: some steps, or a function that only returns, such as a closure for
    /// who does not want to hear of something. The line that it notes is that of one of them.
    pub fn is_anyones(&self) -> bool {
        self.is_empty || self.is_steps()
    }

    fn is_steps(&self) -> bool {
        self.name.starts_with("OUTLINED_FUNCTION")
    }
}

impl Base {
    pub fn link(given: &Given, whole: &Whole, into: &Path) -> Result<Self, Box<dyn Error>> {
        let (object, map) = (into.with_extension("o"), into.with_extension("map"));
        fs::write(&object, whole.bytes())?;
        let said = given.link(&object, into, &["-Map", &map.display().to_string(), "--print-icf-sections"])?;
        let places = places(whole, &object.display().to_string(), &fs::read_to_string(&map)?, &said);
        let bytes = fs::read(into)?;
        let file = ElfFile32::<Endianness>::parse(&*bytes)?;
        let (mut others, mut named) = (HashMap::new(), HashMap::<_, Vec<_>>::new());
        let mut functions: BTreeMap<u32, Function> = BTreeMap::new();
        for symbol in file.symbols() {
            let (name, kind) = (symbol.name()?.to_owned(), symbol.elf_symbol().st_type().0);
            // What the linker script says has no size and no kind, and `$t` only says where code begins.
            let is_from_script = kind == STT_NOTYPE.0 && !symbol.is_undefined() && !name.starts_with('$');
            if !symbol.is_definition() && !is_from_script {
                continue;
            }
            let address = symbol.elf_symbol().st_value(Endianness::Little);
            if kind == STT_FUNC.0 {
                let mut function = Function::new(&file, &symbol)?;
                // The linker joins the steps that many have with a function that is no more than them.
                if let Some(same) = functions.remove(&(address & !1)) {
                    function.is_also_steps = same.is_also_steps || same.is_steps() != function.is_steps();
                    if function.is_steps() {
                        function.name = same.name;
                    }
                }
                functions.insert(address & !1, function);
            }
            named.entry(name.clone()).or_default().push(address);
            others.insert(name, Place { address, kind });
        }
        if places.is_empty() {
            return Err("the map of the linker says of nothing in the object where it is".into());
        }
        // The linker says twice where something is, and both have to be the same.
        let mut count = 0;
        for (name, address) in whole.expected(&places) {
            if let Some([there]) = named.get(name).map(Vec::as_slice) {
                count += 1;
                if *there != address {
                    return Err(format!("{name} is at {there:#x}, and not at {address:#x}").into());
                }
            }
        }
        if count < places.len() / 4 {
            return Err(format!("the linker only says of {count} things twice where they are").into());
        }
        Ok(Self { bytes, places, others, functions })
    }

    /// The function that has this address, after where it starts.
    pub fn function(&self, address: u32) -> Option<(u32, &Function)> {
        let (start, function) = self.functions.range(..=address).next_back()?;
        (u64::from(address - start) < function.size).then_some((*start, function))
    }
}

/// Reads the map of the linker, and then what it joined because the two were the same.
fn places(whole: &Whole, object: &str, map: &str, said: &str) -> HashMap<usize, u32> {
    let section = |text: &str| whole.section(text.strip_prefix(object)?.strip_prefix(":(")?.strip_suffix(')')?);
    let mut places = HashMap::new();
    for line in map.lines() {
        // Its address and three other numbers, and then the object, which is in a folder that can have spaces in its name.
        let Some((numbers, text)) = line.find(object).and_then(|start| line.split_at_checked(start)) else { continue };
        let address = numbers.split_whitespace().next().and_then(|number| u32::from_str_radix(number, 16).ok());
        if let (Some(address), Some(index)) = (address, section(text)) {
            places.insert(index, address);
        }
    }
    let mut chosen = None;
    for line in said.lines() {
        if let Some(text) = line.strip_prefix("selected section ") {
            chosen = section(text).and_then(|index| places.get(&index).copied());
        } else if let Some(text) = line.trim_start().strip_prefix("removing identical section ") {
            places.extend(section(text).zip(chosen));
        }
    }
    places
}

/// What the chip has of a program under one name of the linker script, and where that starts.
pub struct Region {
    pub name: String,
    pub at: u32,
    pub bytes: Vec<u8>,
}

/// All that is in the flash or comes from there.
pub fn regions(program: &[u8]) -> Result<Vec<Region>, Box<dyn Error>> {
    let file = object::File::parse(program)?;
    let mut regions = Vec::new();
    for section in file.sections() {
        let is_there = matches!(section.flags(), SectionFlags::Elf { sh_flags, .. } if sh_flags.contains(SHF_ALLOC));
        if is_there && section.file_range().is_some() {
            let (name, at) = (section.name()?.to_owned(), section.address() as u32);
            regions.push(Region { name, at, bytes: section.data()?.to_vec() });
        }
    }
    Ok(regions)
}
