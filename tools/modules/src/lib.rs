// SPDX-License-Identifier: GPL-3.0-only

//! Takes a linked program apart, so that it can go anywhere in memory: what is in it, and every address of itself that it
//! has. `cargo modules`, `cargo apps` and `oxi app build` are made of it.
//!
//! Both link each program twice, at different addresses. Without the addresses that this found the two have to be the same,
//! byte for byte. So nobody has to trust that it found every one.

pub mod built;
mod engine;
mod linker;
pub mod packages;
mod parts;
mod pieces;
pub mod stack;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use object::elf::{
    R_ARM_ABS32, R_ARM_NONE, R_ARM_PC24, R_ARM_PREL31, R_ARM_REL32, R_ARM_THM_ALU_PREL_11_0, R_ARM_THM_JUMP19,
    R_ARM_THM_JUMP24, R_ARM_THM_MOVT_ABS, R_ARM_THM_MOVW_ABS_NC, R_ARM_THM_PC8, R_ARM_THM_PC11, R_ARM_THM_PC22,
    RelocationType, SHF_ALLOC,
};
use object::read::elf::ElfFile32;
use object::{
    Object, ObjectSection, ObjectSymbol, RelocationFlags, RelocationTarget, SectionFlags, SectionKind, SymbolSection,
};
use oxiflipper_compiler::for_chip;
use oxiflipper_modules::{ALIGN, Mover, Moves};

pub use linker::{Linker, names};
pub use oxiflipper_compiler::TARGET;
pub use parts::{ELSEWHERE, Linked, Origin, Part, Parts, START, list, numbers};
pub use pieces::{NOWHERE, PIECE, PIECES_BUILD, Pieces};

/// How crates/modules/src/lent.rs marks what the firmware has.
const LENT: &str = "lent.";

/// A linked program, without the addresses that the linker gave it.
#[derive(PartialEq)]
pub struct Program {
    /// They can go to different places.
    pub pieces: Vec<Piece>,
    /// By the piece that they are in, and where.
    addresses: BTreeMap<(usize, u32), Address>,
    /// Where it wants the number of a function that the firmware lends, and the name of that. No app has any.
    lent: BTreeMap<(usize, u32), String>,
}

#[derive(Default, PartialEq)]
pub struct Piece {
    /// Room before the bytes that starts with nothing in it, such as a stack.
    pub room: u32,
    pub bytes: Vec<u8>,
    /// What starts as zeros, after the bytes.
    pub zeros: u32,
    /// What the bytes are: code, constants, and data that starts with a value.
    pub sizes: [u64; 3],
}

impl Piece {
    fn between(&self, from: u32, to: u32) -> Result<&[u8], String> {
        let at = |place: u32| place.checked_sub(self.room).map(|at| at as usize);
        let bytes = at(from).zip(at(to)).and_then(|(from, to)| self.bytes.get(from..to));
        bytes.ok_or_else(|| "two halves of an address are over each other".to_owned())
    }
}

/// An address of the program itself.
#[derive(Clone, Copy, PartialEq)]
struct Address {
    form: Form,
    /// In which piece it is, and where. Of a lower half, only its own 16 bits are known.
    piece: usize,
    at: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Whole,
    Low,
    High,
}

/// A program for one place, and what to do when it goes elsewhere.
pub struct Placed {
    pub image: Vec<u8>,
    /// The stream that `oxiflipper_modules::Mover` reads.
    pub moves: Vec<u8>,
}

impl Program {
    /// `starts` is where the linker put the start of each piece, the lowest first.
    pub fn read(program: &[u8], starts: &[u32]) -> Result<Self, String> {
        let file = ElfFile32::<object::Endianness>::parse(program).map_err(|why| why.to_string())?;
        let piece_of = |address: u64| {
            let piece =
                starts.iter().rposition(|start| u64::from(*start) <= address).ok_or("it is before the start")?;
            Ok::<_, String>((piece, (address - u64::from(starts[piece])) as u32))
        };
        let mut read = Self {
            pieces: starts.iter().map(|_| Piece::default()).collect(),
            addresses: BTreeMap::new(),
            lent: BTreeMap::new(),
        };
        let mut places = BTreeMap::new();
        for section in file.sections() {
            let name = section.name().map_err(|why| why.to_string())?;
            let SectionFlags::Elf { sh_flags, .. } = section.flags() else { continue };
            // The others are for a debugger or for the packer, and never for the chip.
            if !sh_flags.contains(SHF_ALLOC) || section.size() == 0 {
                continue;
            }
            if section.align() > ALIGN as u64 {
                return Err(format!("{name} has to start at a multiple of {}", section.align()));
            }
            let (index, start) = piece_of(section.address())?;
            let piece = &mut read.pieces[index];
            let kind = match section.kind() {
                SectionKind::Text => 0,
                SectionKind::ReadOnlyData | SectionKind::ReadOnlyString => 1,
                SectionKind::Data => 2,
                SectionKind::UninitializedData if [".room", ".bss"].contains(&name) => {
                    piece.zeros = start + section.size() as u32 - piece.room - piece.bytes.len() as u32;
                    continue;
                }
                SectionKind::UninitializedData if piece.bytes.is_empty() => {
                    piece.room = start + section.size() as u32;
                    continue;
                }
                _ => return Err(format!("{name} belongs in memory, and nobody knows what it is")),
            };
            piece.sizes[kind] += section.size();
            // Between two of them there may be a gap, to align the second.
            piece.bytes.resize((start - piece.room) as usize, 0);
            piece.bytes.extend_from_slice(section.data().map_err(|why| why.to_string())?);
            for (place, relocation) in section.relocations() {
                let RelocationFlags::Elf { r_type } = relocation.flags() else { continue };
                let RelocationTarget::Symbol(symbol) = relocation.target() else {
                    if r_type == R_ARM_NONE {
                        continue;
                    }
                    return Err(format!("what is at {place:#x} leads nowhere"));
                };
                let symbol = file.symbol_by_index(symbol).map_err(|why| why.to_string())?;
                let name = symbol.name().unwrap_or("something");
                // It is of another program, which stays where it is: see `tools/cut`.
                if symbol.section() == SymbolSection::Absolute {
                    continue;
                }
                if symbol.section_index().is_none() && r_type != R_ARM_NONE {
                    if let Some(name) = name.strip_prefix(LENT).filter(|_| r_type == R_ARM_ABS32) {
                        read.lent.insert(piece_of(place)?, name.to_owned());
                        continue;
                    }
                    return Err(format!("{name}, at {place:#x}, is not in the program"));
                }
                let (target, _) = piece_of(symbol.address())?;
                match r_type {
                    R_ARM_NONE => {}
                    R_ARM_ABS32 | R_ARM_THM_MOVW_ABS_NC | R_ARM_THM_MOVT_ABS => {
                        places.insert(piece_of(place)?, (r_type, target, symbol.index()));
                    }
                    // How far it is from there, which stays the same as long as both are in one piece.
                    R_ARM_PC24
                    | R_ARM_THM_PC22
                    | R_ARM_THM_JUMP24
                    | R_ARM_THM_JUMP19
                    | R_ARM_THM_PC11
                    | R_ARM_THM_PC8
                    | R_ARM_THM_ALU_PREL_11_0
                    | R_ARM_REL32
                    | R_ARM_PREL31
                        if target == index => {}
                    other => {
                        return Err(format!("nobody knows how to move {name}, at {place:#x}: relocation {other:?}"));
                    }
                }
            }
        }
        // What comes next starts right after the bytes.
        for piece in &mut read.pieces {
            piece.bytes.resize(piece.bytes.len().next_multiple_of(ALIGN), 0);
        }
        read.find_addresses(&places, starts)?;
        Ok(read)
    }

    fn find_addresses<S: PartialEq>(
        &mut self,
        places: &BTreeMap<(usize, u32), (RelocationType, usize, S)>,
        starts: &[u32],
    ) -> Result<(), String> {
        for (place, (kind, target, symbol)) in places {
            let (form, value) = match *kind {
                R_ARM_ABS32 => (Form::Whole, u32::from_le_bytes(*self.word(*place)?)),
                R_ARM_THM_MOVW_ABS_NC => (Form::Low, half(self.word(*place)?).1.into()),
                _ => {
                    // The file does not say which two halves are one address. When the chip always comes from the last one
                    // with the same register to this one, that is the one. Anything else is a way to write code that
                    // nobody has seen yet, and a wrong carry would only show on a device.
                    let (register, high) = half(self.word(*place)?);
                    let mut low = None;
                    for (at, (kind, _, other)) in places.range(..place).rev() {
                        let (other_register, value) = half(self.word(*at)?);
                        if *kind == R_ARM_THM_MOVW_ABS_NC && at.0 == place.0 && other_register == register {
                            let between = self.pieces[at.0].between(at.1 + 4, place.1)?;
                            low = (other == symbol && goes_on(between)).then_some(value);
                            break;
                        }
                    }
                    let low = low
                        .ok_or_else(|| format!("nothing says which is the lower half of the address at {place:x?}"))?;
                    (Form::High, u32::from(high) << 16 | u32::from(low))
                }
            };
            let at = value.wrapping_sub(starts[*target]);
            let at = if form == Form::Low { at & 0xFFFF } else { at };
            self.addresses.insert(*place, Address { form, piece: *target, at });
        }
        // Whatever the linker wrote there is said by `addresses` now.
        for (place, address) in self.addresses.clone() {
            address.form.put(self.word(place)?, 0);
        }
        Ok(())
    }

    /// The names of what the firmware has to lend for it.
    pub fn lent(&self) -> impl Iterator<Item = &str> {
        self.lent.values().map(String::as_str)
    }

    /// Writes down which of these it wants. Before this it is not whole.
    pub fn number(&mut self, all: &BTreeSet<String>) -> Result<(), String> {
        for (place, name) in self.lent.clone() {
            let number = all.iter().position(|other| *other == name).ok_or("nobody lends what it wants")?;
            *self.word(place)? = (number as u32).to_le_bytes();
        }
        Ok(())
    }

    fn word(&mut self, (piece, at): (usize, u32)) -> Result<&mut [u8; 4], String> {
        let piece = &mut self.pieces[piece];
        let at = at.checked_sub(piece.room).and_then(|at| piece.bytes.get_mut(at as usize..)?.first_chunk_mut());
        at.ok_or_else(|| "an address is where there are no bytes".to_owned())
    }

    /// The program with its pieces at these places, counted from its start. That is at `base`. There is nothing in the image
    /// where there is only room.
    pub fn place(&self, starts: &[u32], base: u32) -> Result<Placed, String> {
        let mut placed = Placed { image: Vec::new(), moves: Vec::new() };
        for (piece, start) in self.pieces.iter().zip(starts) {
            placed.image.resize((start + piece.room) as usize, 0);
            placed.image.extend_from_slice(&piece.bytes);
        }
        let lent = self.lent.keys().map(|(piece, at)| (starts[*piece] + at, Moves::Lent));
        let mut all: BTreeMap<u32, Moves> = lent.collect();
        for (&(piece, at), address) in &self.addresses {
            let place = starts[piece] + at;
            let value = base.wrapping_add(starts[address.piece]).wrapping_add(address.at);
            let bytes = placed.image.get_mut(place as usize..).and_then(<[u8]>::first_chunk_mut);
            address.form.put(bytes.ok_or("an address is where there are no bytes")?, value);
            let moves = match address.form {
                Form::Whole => Moves::Whole,
                Form::Low => Moves::Low,
                Form::High => Moves::High { low: value as u16 },
            };
            all.insert(place, moves);
        }
        let mut last = 0;
        for (place, moves) in all {
            moves.write(place - last, |word| placed.moves.extend(word.to_le_bytes()));
            last = place;
        }
        Ok(placed)
    }
}

impl Placed {
    /// The image as the loader leaves it at this address, but for the functions of the firmware, whose numbers stay.
    pub fn moved(&self, base: u32) -> Result<Vec<u8>, String> {
        let mut image = self.image.clone();
        let mut mover = Mover::new(base, Some);
        for word in self.moves.as_chunks().0 {
            mover
                .feed(u16::from_le_bytes(*word), &mut image)
                .map_err(|_| "it has moves that the loader cannot read")?;
        }
        Ok(image)
    }
}

impl Form {
    fn put(self, bytes: &mut [u8; 4], value: u32) {
        let half = match self {
            Self::Whole => {
                *bytes = value.to_le_bytes();
                return;
            }
            Self::Low => value as u16,
            Self::High => (value >> 16) as u16,
        };
        let [a, b, c, d] = *bytes;
        let first = u16::from_le_bytes([a, b]) & !0x040F | half >> 12 | (half >> 11 & 1) << 10;
        let second = u16::from_le_bytes([c, d]) & !0x70FF | (half >> 8 & 7) << 12 | half & 0xFF;
        let ([a, b], [c, d]) = (first.to_le_bytes(), second.to_le_bytes());
        *bytes = [a, b, c, d];
    }
}

/// The register of a `MOVW` or a `MOVT`, and what it puts there.
fn half(bytes: &[u8; 4]) -> (u16, u16) {
    let (first, second) = (u16::from_le_bytes([bytes[0], bytes[1]]), u16::from_le_bytes([bytes[2], bytes[3]]));
    let half = (first & 0xF) << 12 | (first >> 10 & 1) << 11 | (second >> 12 & 7) << 8 | second & 0xFF;
    (second >> 8 & 0xF, half)
}

/// Whether the chip comes to the end of this code when it begins it and no condition leads it out. Not every call comes
/// back, so one counts as a way out.
fn goes_on(code: &[u8]) -> bool {
    let mut halves = code.as_chunks().0.iter().map(|half| u16::from_le_bytes(*half));
    while let Some(first) = halves.next() {
        // These start an instruction of 32 bits.
        let leaves = if first >= 0xe800 {
            let Some(second) = halves.next() else { return false };
            match first {
                // b and bl
                0xf000..=0xf7ff => second & 0x9000 == 0x9000,
                // pop {.., pc}
                0xe8bd => second & 0x8000 != 0,
                // tbb and tbh
                0xe8d0..=0xe8df => second & 0xffe0 == 0xf000,
                // ldr pc, [..]
                _ => first & 0xff70 == 0xf850 && second & 0xf000 == 0xf000,
            }
        } else {
            // b, pop {.., pc}, bx and blx register, and mov pc, register
            matches!(first, 0xe000..=0xe7ff | 0xbd00..=0xbdff) || matches!(first & 0xff87, 0x4700 | 0x4780 | 0x4687)
        };
        if leaves {
            return false;
        }
    }
    true
}

/// The programs of a package that cargo builds.
pub struct Workspace {
    pub root: PathBuf,
    /// It is ours. Any other one has its own version of cargo, and nobody locked it before its first build.
    is_ours: bool,
}

impl Workspace {
    pub fn find() -> Result<Self, Box<dyn Error>> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/modules")?;
        Ok(Self { root: root.to_owned(), is_ours: true })
    }

    /// The one of somebody else, in this folder.
    pub fn of(root: &Path) -> Self {
        Self { root: root.to_owned(), is_ours: false }
    }

    pub fn cargo(&self) -> Command {
        let mut cargo = if self.is_ours {
            Command::new(env::var_os("CARGO").unwrap_or("cargo".into()))
        } else {
            let mut cargo = Command::new("cargo");
            cargo.env_remove("RUSTUP_TOOLCHAIN");
            cargo
        };
        cargo.current_dir(&self.root);
        cargo
    }

    fn rustc(&self) -> Command {
        let mut rustc = if self.is_ours {
            Command::new(env::var_os("RUSTC").unwrap_or("rustc".into()))
        } else {
            let mut rustc = Command::new("rustc");
            rustc.env_remove("RUSTUP_TOOLCHAIN");
            rustc
        };
        rustc.current_dir(&self.root);
        rustc
    }

    /// To compile something for the chip with this command of cargo.
    pub fn for_chip(&self, command: &str) -> Command {
        let mut cargo = self.cargo();
        if self.is_ours {
            for_chip(&mut cargo, &self.root, command);
            cargo.arg("--locked");
        } else {
            // It fits all the same. So nobody needs the source of Rust to make an app.
            cargo.args([command, "--target", TARGET]);
        }
        cargo
    }

    /// Makes the firmware with its pieces, as `cargo firmware` does. What comes as an argument is for `cargo rustc`, such as
    /// the name of an example in its place.
    pub fn firmware(&self) -> Command {
        let mut cargo = self.cargo();
        cargo.args(["run", "--quiet", "--locked", "--package", "oxiflipper-cut", "--", "--locked"]);
        cargo
    }

    pub fn build(&self, package: &str) -> Command {
        let mut cargo = self.for_chip("build");
        cargo.args(["--release", "--package", package]);
        cargo
    }

    /// Links all programs of this package by a script that names its starts like `starts` does, and says where they are.
    pub fn link(
        &self,
        package: &str,
        script: &Path,
        into: &Path,
        starts: &[(&str, u32)],
        more: &[&str],
    ) -> Result<PathBuf, Box<dyn Error>> {
        let target = into.join(format!("at-{:x}", starts[0].1));
        // These take the place of the ones in .cargo/config.toml, which are for the firmware.
        let script = format!("-T{}", self.root.join(script).display());
        let starts = starts.iter().map(|(name, start)| format!("--defsym={name}={start}"));
        let flags = [script, "--emit-relocs".to_owned()].into_iter().chain(starts);
        let flags = flags.map(|flag| format!("-Clink-arg={flag}")).chain(SMALL.map(|name| format!("--cfg={name}")));
        let flags = flags.collect::<Vec<_>>().join("\x1f");
        let mut build = self.build(package);
        run(build.env("CARGO_ENCODED_RUSTFLAGS", flags).arg("--target-dir").arg(&target).args(more))?;
        Ok(target.join(TARGET).join("release"))
    }
}

/// The smaller one of the two ways in which these libraries are written. For SHA-2 the firmware has it too, from
/// .cargo/config.toml. AES is only small here: an app has to fit, and nothing in one waits for it in the middle of a frame.
/// The last one says that numbers are counted in 32 bits, as the chip does. With the unstable part of rustc these libraries
/// are told that it is an ARMv7, and take it for one that is quick with 64: that makes FlipBIP 41 KB larger.
const SMALL: [&str; 4] =
    ["sha2_backend=\"soft\"", "sha2_backend_soft=\"compact\"", "aes_backend_soft=\"compact\"", "cpubits=\"32\""];

pub fn run(command: &mut Command) -> Result<(), Box<dyn Error>> {
    let status = command.status()?;
    if status.success() { Ok(()) } else { Err(format!("cargo: {status}").into()) }
}

/// Writes it only when it is not there yet, so that whoever needs it is not built again.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let is_same = fs::read(path).is_ok_and(|old| old == bytes);
    if is_same { Ok(()) } else { fs::write(path, bytes) }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// With a comma between the thousands, for whoever reads it.
pub fn number(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goes(code: &[u16]) -> bool {
        goes_on(&code.iter().flat_map(|half| half.to_le_bytes()).collect::<Vec<_>>())
    }

    #[test]
    fn two_halves_are_one_address_only_when_the_first_leads_to_the_second() {
        // What the compiler puts between them: ldr r1, [r0, #4]; cbz r1; bne.w; ldr.w r3, [r7, #16]
        assert!(goes(&[0x6841, 0xb109, 0xf040, 0x8001, 0xf8d7, 0x3010]));
        assert!(goes(&[]));
        let ends: [&[u16]; 9] = [
            &[0x4770],         // bx lr
            &[0x4798],         // blx r3
            &[0xbd10],         // pop {r4, pc}
            &[0xe001],         // b
            &[0xf000, 0xb801], // b.w
            &[0xf000, 0xf801], // bl
            &[0xe8bd, 0x8100], // pop.w {r8, pc}
            &[0xf85d, 0xfb08], // ldr pc, [sp], #8
            &[0xe8df, 0xf000], // tbb [pc, r0]
        ];
        for end in ends {
            assert!(!goes(&[&[0x6841], end, &[0x6841]].concat()), "{end:x?}");
        }
    }
}
