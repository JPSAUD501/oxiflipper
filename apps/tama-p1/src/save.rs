// SPDX-License-Identifier: GPL-3.0-only

//! What is on the card: the pet in the file of Momentum's app, and beside it what that one has no place for.

use oxiflipper_e0c6s46::{Chip, DISPLAY, Interrupt, MEMORY, REGISTERS, Rom, RomFault, Source, State};
use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, NotSaved, Over, Seen, Trouble, read_lines, save_lines};

use crate::draw::Layout;

pub const ROM: &str = "rom.bin";
/// The one from before, when the person chose another.
const OLD_ROM: &str = "rom-old.bin";
pub const PET: &str = "save.bin";
/// The pet from before a new egg.
pub const OLD_PET: &str = "save-old.bin";
/// The picture that goes with the pet. Without it the display is empty until the program draws again.
pub const SEEN: &str = "seen.bin";
const SETTINGS: &str = "settings.txt";

const MAGIC: [u8; 4] = *b"TLST";
const VERSION: u8 = 2;
/// Of the file of a pet. Whatever comes after it is not looked at, as in Momentum.
pub const LENGTH: usize = 821;
/// Whose picture it is, by the count of the cycles, and then a digit in each byte.
const SEEN_LENGTH: usize = 4 + DISPLAY;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    Pet,
    /// There is no file, so there was no pet yet.
    Nothing,
    /// The file is too short, or it is something else.
    Broken,
}

/// Momentum puts the masks of three interrupts in the places of each other. This is whose mask is where `place` says.
/// That the third one closes the circle is assumed: the toy uses none of the three.
const fn mask_at(place: Source) -> Source {
    match place {
        Source::Serial => Source::Keys,
        Source::SecondKeys => Source::Serial,
        Source::Keys => Source::SecondKeys,
        Source::Timer | Source::Stopwatch | Source::Clock => place,
    }
}

struct Packer {
    bytes: [u8; LENGTH],
    at: usize,
}

impl Packer {
    fn put(&mut self, bytes: &[u8]) {
        for (place, byte) in self.bytes.iter_mut().skip(self.at).zip(bytes) {
            *place = *byte;
        }
        self.at += bytes.len();
    }
}

fn pack(state: &State) -> [u8; LENGTH] {
    let mut packer = Packer { bytes: [0; LENGTH], at: 0 };
    packer.put(&MAGIC);
    packer.put(&[VERSION]);
    for wide in [state.counter, state.x, state.y] {
        packer.put(&wide.to_le_bytes());
    }
    packer.put(&[state.a, state.b, state.next_page, state.stack, state.flags]);
    for count in [state.cycles, state.second, state.counted] {
        packer.put(&count.to_le_bytes());
    }
    packer.put(&[u8::from(state.is_counting), state.timer, state.reload]);
    // How deep the calls are, which only a debugger of Momentum's app reads.
    packer.put(&[0; 4]);
    for place in Source::ALL {
        let factor = state.interrupts[place as usize].factor;
        let mask = state.interrupts[mask_at(place) as usize].mask;
        packer.put(&[factor, mask, u8::from(state.is_pending(place))]);
    }
    packer.put(&state.memory);
    packer.put(&state.registers);
    packer.bytes
}

/// None is something else than a pet.
fn unpack(file: &[u8; LENGTH]) -> Option<State> {
    let mut rest = file.as_slice();
    (take(&mut rest)? == MAGIC && take(&mut rest)? == [VERSION]).then_some(())?;
    let mut state = State::START;
    for wide in [&mut state.counter, &mut state.x, &mut state.y] {
        *wide = u16::from_le_bytes(take(&mut rest)?);
    }
    [state.a, state.b, state.next_page, state.stack, state.flags] = take(&mut rest)?;
    for count in [&mut state.cycles, &mut state.second, &mut state.counted] {
        *count = u32::from_le_bytes(take(&mut rest)?);
    }
    let [is_counting, timer, reload] = take(&mut rest)?;
    (state.is_counting, state.timer, state.reload) = (is_counting != 0, timer, reload);
    let _depth: [u8; 4] = take(&mut rest)?;
    for place in Source::ALL {
        let [factor, mask, _is_pending] = take(&mut rest)?;
        let interrupt: &mut Interrupt = state.interrupt(place);
        interrupt.factor = factor;
        state.interrupt(mask_at(place)).mask = mask;
    }
    state.memory = take::<MEMORY>(&mut rest)?;
    state.registers = take::<REGISTERS>(&mut rest)?;
    Some(state)
}

fn take<const COUNT: usize>(rest: &mut &[u8]) -> Option<[u8; COUNT]> {
    let (bytes, more) = rest.split_first_chunk()?;
    *rest = more;
    Some(*bytes)
}

/// False is that the file is shorter than this.
fn fill(files: &mut dyn Files, name: &str, into: &mut [u8]) -> Result<bool, Trouble> {
    let mut count = 0;
    while count < into.len() {
        match files.read(name, count as u32, &mut into[count..])? {
            0 => return Ok(false),
            more => count += more,
        }
    }
    Ok(true)
}

fn put(files: &mut dyn Files, name: &str, bytes: impl IntoIterator<Item = u8>) -> Result<(), Trouble> {
    let mut bytes = bytes.into_iter();
    files.save(name, Over::Itself, &mut |piece| {
        piece.iter_mut().zip(&mut bytes).map(|(place, byte)| *place = byte).count()
    })
}

/// Goes on with the pet that is on the card. When there is none the chip stays as it is.
pub fn open_pet(files: &mut dyn Files, seen: &mut Seen, chip: &mut Chip) -> Result<Found, Trouble> {
    let mut found = Err(Trouble::Gone);
    (_, *seen) = Seen::open(PET, files, |files| {
        found = read_pet(files, chip);
        found.map(Some)
    });
    found
}

fn read_pet(files: &mut dyn Files, chip: &mut Chip) -> Result<Found, Trouble> {
    let mut file = [0; LENGTH];
    match fill(files, PET, &mut file) {
        Ok(true) => {}
        Ok(false) => return Ok(Found::Broken),
        Err(Trouble::Gone) => return Ok(Found::Nothing),
        Err(trouble) => return Err(trouble),
    }
    let Some(state) = unpack(&file) else { return Ok(Found::Broken) };
    let cycles = state.cycles.to_le_bytes();
    chip.resume(state);
    let mut seen = [0; SEEN_LENGTH];
    // The pet is all there without it, so what is wrong with this one is nothing to tell.
    if fill(files, SEEN, &mut seen) == Ok(true)
        && let Some((of, digits)) = seen.split_first_chunk()
        && *of == cycles
        && let Some(display) = digits.first_chunk()
    {
        chip.set_display(display);
    }
    Ok(Found::Pet)
}

pub fn keep_pet(files: &mut dyn Files, seen: &mut Seen, chip: &Chip) -> Result<(), NotSaved> {
    seen.save_bytes(files, &pack(chip.state()))?;
    Ok(put(files, SEEN, chip.state().cycles.to_le_bytes().into_iter().chain(*chip.display()))?)
}

/// The pet that is there goes to another name, over the one that had it.
pub fn set_pet_aside(files: &mut dyn Files) -> Result<(), Trouble> {
    set_aside(files, PET, OLD_PET)
}

fn set_aside(files: &mut dyn Files, name: &str, old: &str) -> Result<(), Trouble> {
    match files.replace(name, old) {
        Err(Trouble::Gone) => Ok(()),
        result => result,
    }
}

pub fn open_rom(files: &mut dyn Files, name: &str, rom: &mut Rom) -> Result<(), RomFault<Trouble>> {
    rom.load(|from, into| files.read(name, from, into))
}

/// Puts the program that the person chose where the next start finds it.
pub fn keep_rom(files: &mut dyn Files, rom: &Rom) -> Result<(), Trouble> {
    set_aside(files, ROM, OLD_ROM)?;
    put(files, ROM, rom.bytes())
}

const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Tamagotchi Settings", versions: 1..=1, kind: () }];
const SCREEN: &str = "Screen";

/// The usual one when there is no such file, or when it says something else.
pub fn open_layout(files: &mut dyn Files) -> Layout {
    let mut start = Header::new(KINDS);
    let mut layout = None;
    let result = read_lines::<64>(files, SETTINGS, |part| {
        start.read(&part)?;
        if let Some(field) = part.field.filter(|field| field.key == SCREEN && layout.is_none()) {
            let name = field.value.beginning().trim();
            layout = Layout::ALL.into_iter().find(|layout| layout.key() == name);
        }
        Ok(())
    });
    layout.filter(|_| result.is_ok() && start.missing().is_none()).unwrap_or_default()
}

pub fn keep_layout(files: &mut dyn Files, layout: Layout) -> Result<(), Trouble> {
    let line = Line::Field(SCREEN, Data::Text(layout.key()));
    save_lines(files, SETTINGS, Over::Itself, header(KINDS[0].name, 1).into_iter().chain([line]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each value where Momentum's app has it.
    #[test]
    fn a_pet_has_the_file_of_momentum() {
        let mut state = State::START;
        (state.counter, state.x, state.y) = (0x1234, 0xE4F, 0x27F);
        (state.a, state.b, state.next_page, state.stack, state.flags) = (1, 2, 0x12, 0xFD, 9);
        (state.cycles, state.second, state.counted) = (0x0403_0201, 0x0402_8201, 0x0403_0181);
        (state.is_counting, state.timer, state.reload) = (true, 0x21, 0x43);
        *state.interrupt(Source::Timer) = Interrupt { factor: 1, mask: 1 };
        *state.interrupt(Source::Clock) = Interrupt { factor: 2, mask: 8 };
        state.interrupt(Source::Keys).mask = 7;
        (state.memory[0], state.memory[MEMORY - 1]) = (3, 4);
        (state.registers[0], state.registers[REGISTERS - 1]) = (5, 6);
        let file = pack(&state);
        let start = [
            b'T', b'L', b'S', b'T', 2, 0x34, 0x12, 0x4F, 0x0E, 0x7F, 0x02, 1, 2, 0x12, 0xFD, 9, 1, 2, 3, 4, 1, 0x82, 2,
            4, 0x81, 1, 3, 4, 1, 0x21, 0x43, 0, 0, 0, 0, 1, 1, 1, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 8, 0,
        ];
        assert_eq!(file[..53], start);
        assert_eq!((file[53], file[692], file[693], file[820]), (3, 4, 5, 6));
        assert_eq!(unpack(&file), Some(state));
    }

    #[test]
    fn something_else_is_no_pet() {
        let mut file = pack(&State::START);
        file[4] = 1;
        assert_eq!(unpack(&file), None);
    }
}
