// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use object::elf::{
    R_ARM_ABS32, R_ARM_NONE, R_ARM_PC24, R_ARM_PREL31, R_ARM_REL32, R_ARM_THM_JUMP19, R_ARM_THM_JUMP24,
    R_ARM_THM_MOVT_ABS, R_ARM_THM_MOVW_ABS_NC, R_ARM_THM_PC8, R_ARM_THM_PC11, R_ARM_THM_PC22, RelocationType,
    SHF_ALLOC,
};
use object::read::elf::ElfFile32;
use object::{
    Object, ObjectSection, ObjectSymbol, RelocationFlags, RelocationTarget, SectionFlags, SectionKind, SymbolIndex,
};
use oxiflipper_modules::{ALIGN, Moves};

/// How firmware/modules/src/lent.rs marks what the firmware has.
const LENT: &str = "lent.";

/// What a linked program has that its module needs.
pub struct Packed {
    pub image: Vec<u8>,
    pub zeros: u64,
    /// Where the image wants the number of a function that the firmware lends, and the name of that.
    pub lent: Vec<(usize, String)>,
    /// The stream that `oxiflipper_modules::Mover` reads.
    pub moves: Vec<u8>,
    /// What the image is made of: code, constants, and data that starts with a value.
    pub sizes: [u64; 3],
}

impl Packed {
    /// `base` is the address that it was linked at.
    pub fn new(program: &[u8], base: u32) -> Result<Self, String> {
        let file = ElfFile32::<object::Endianness>::parse(program).map_err(|why| why.to_string())?;
        let mut packed = Self { image: Vec::new(), zeros: 0, lent: Vec::new(), moves: Vec::new(), sizes: [0; 3] };
        let mut places = BTreeMap::new();
        for section in file.sections() {
            let name = section.name().map_err(|why| why.to_string())?;
            let SectionFlags::Elf { sh_flags, .. } = section.flags() else { continue };
            // The others are for a debugger, and never for the chip.
            if !sh_flags.contains(SHF_ALLOC) {
                continue;
            }
            let (size, kind) = match section.kind() {
                SectionKind::Text => (&mut packed.sizes[0], "code"),
                SectionKind::ReadOnlyData | SectionKind::ReadOnlyString => (&mut packed.sizes[1], "fixed"),
                SectionKind::Data => (&mut packed.sizes[2], "data"),
                SectionKind::UninitializedData => (&mut packed.zeros, "zeros"),
                _ => return Err(format!("{name} belongs in memory, and nobody knows what it is")),
            };
            *size += section.size();
            if section.align() > ALIGN as u64 {
                return Err(format!("{name} has to start at a multiple of {}", section.align()));
            }
            if kind == "zeros" {
                continue;
            }
            // Between two of them there may be a gap, to align the second.
            packed.image.resize((section.address() - u64::from(base)) as usize, 0);
            packed.image.extend_from_slice(section.data().map_err(|why| why.to_string())?);
            for (place, relocation) in section.relocations() {
                let RelocationFlags::Elf { r_type } = relocation.flags() else { continue };
                match r_type {
                    // How far it is from there, which stays the same.
                    R_ARM_NONE | R_ARM_PC24 | R_ARM_THM_PC22 | R_ARM_THM_JUMP24 | R_ARM_THM_JUMP19 | R_ARM_THM_PC11
                    | R_ARM_THM_PC8 | R_ARM_REL32 | R_ARM_PREL31 => continue,
                    R_ARM_ABS32 | R_ARM_THM_MOVW_ABS_NC | R_ARM_THM_MOVT_ABS => {}
                    other => {
                        return Err(format!("nobody knows how to move what is at {place:#x}: relocation {other:?}"));
                    }
                }
                let RelocationTarget::Symbol(symbol) = relocation.target() else {
                    return Err(format!("what is at {place:#x} leads nowhere"));
                };
                let symbol = file.symbol_by_index(symbol).map_err(|why| why.to_string())?;
                if symbol.section_index().is_none() {
                    let name = symbol.name().unwrap_or("something");
                    if let Some(name) = name.strip_prefix(LENT).filter(|_| r_type == R_ARM_ABS32) {
                        packed.lent.push(((place - u64::from(base)) as usize, name.to_owned()));
                        continue;
                    }
                    return Err(format!("{name}, at {place:#x}, is not in the module"));
                }
                places.insert(place - u64::from(base), (r_type, symbol.index()));
            }
        }
        // The rest starts right after the image, which ends where the zeros start.
        packed.image.resize(packed.image.len().next_multiple_of(ALIGN), 0);
        packed.find_moves(&places)?;
        Ok(packed)
    }

    /// Writes down which of the functions that the firmware lends the module wants. Before this the image is not whole.
    pub fn number(&mut self, all: &BTreeSet<String>) {
        for (at, name) in &self.lent {
            let number = all.iter().position(|other| other == name).unwrap_or(all.len());
            self.image[*at..][..4].copy_from_slice(&(number as u32).to_le_bytes());
        }
    }

    /// The image, and where it has addresses.
    pub fn body(&self) -> Vec<u8> {
        [&self.image[..], &self.moves].concat()
    }

    fn find_moves(&mut self, places: &BTreeMap<u64, (RelocationType, SymbolIndex)>) -> Result<(), String> {
        let mut all: BTreeMap<u64, Moves> = self.lent.iter().map(|(place, _)| (*place as u64, Moves::Lent)).collect();
        for (&place, &(kind, symbol)) in places {
            let moves = match kind {
                R_ARM_ABS32 => Moves::Whole,
                R_ARM_THM_MOVW_ABS_NC => Moves::Low,
                _ => {
                    // The compiler writes both halves together, the lower one first, and nothing between them changes that
                    // register. So the one that belongs to this is the last one before it that has the same.
                    let (register, _) = self.half(place);
                    let mut before = places.range(..place).rev();
                    let low =
                        before.find(|(at, (kind, _))| *kind == R_ARM_THM_MOVW_ABS_NC && self.half(**at).0 == register);
                    match low {
                        Some((at, (_, other))) if *other == symbol => Moves::High { low: self.half(*at).1 },
                        _ => return Err(format!("the lower half of the address at {place:#x} is not there")),
                    }
                }
            };
            all.insert(place, moves);
        }
        let mut last = 0;
        for (place, moves) in all {
            moves.write((place - last) as u32, |word| self.moves.extend(word.to_le_bytes()));
            last = place;
        }
        Ok(())
    }

    /// The register of a `MOVW` or a `MOVT`, and what it puts there.
    fn half(&self, at: u64) -> (u16, u16) {
        let bytes = &self.image[at as usize..][..4];
        let (first, second) = (u16::from_le_bytes([bytes[0], bytes[1]]), u16::from_le_bytes([bytes[2], bytes[3]]));
        let half = (first & 0xF) << 12 | (first >> 10 & 1) << 11 | (second >> 12 & 7) << 8 | second & 0xFF;
        (second >> 8 & 0xF, half)
    }
}
