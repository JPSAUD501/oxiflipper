// SPDX-License-Identifier: GPL-3.0-only

//! The form in which the app keeps a page, and in which upstream's own decoder would save one in a `.sub` file. They
//! differ in the first line, and the second one leaves the speed out of `Ric`.

use core::fmt::{self, Write};

use oxiflipper_codes::{Preset, Registers};
use oxiflipper_files::{Data, Error, Fault, Field, Header, Items, Kind, Line, Part, header};

use crate::{Call, Function, Heard, Page, Speed};

const PAGE_FILE: &str = "Flipper POCSAG Pager Key File";
const SUB_FILE: &str = "Flipper SubGhz Key File";
const KINDS: &[Kind<()>] =
    &[Kind { name: PAGE_FILE, versions: 1..=1, kind: () }, Kind { name: SUB_FILE, versions: 1..=1, kind: () }];
const PROTOCOL: &str = "POCSAG";

/// Nothing else in the file says which function it was. What is between two `\x1B#` is bold in the app.
const fn heading(function: Function) -> &'static str {
    match function {
        Function::A => "\x1B#Num:\x1B# ",
        Function::B => "\x1B#Alert\x1B#",
        Function::C => "\x1B#Alert:\x1B# ",
        Function::D => "\x1B#Msg:\x1B# ",
    }
}

/// A page on its way to a file.
#[derive(Clone, Copy, Debug)]
pub struct PageFile<'a> {
    frequency: u32,
    preset: &'a Preset,
    speed: Speed,
    ric: Ric,
    message: Message<'a>,
    bytes: Bytes<'a>,
}

/// The speed, the address and the function, as the app shows them.
#[derive(Clone, Copy, Debug)]
struct Ric(Call);

/// The text, as the app shows it.
#[derive(Clone, Copy, Debug)]
struct Message<'a>(Page<'a>);

/// The text, byte by byte.
#[derive(Clone, Copy, Debug)]
struct Bytes<'a> {
    page: Page<'a>,
    /// How long the text is.
    count: usize,
}

impl<'a> PageFile<'a> {
    /// The page, and how the radio was set when it was heard. The frequency is in hertz.
    pub fn new(page: Page<'a>, frequency: u32, preset: &'a Preset) -> Self {
        let bytes = Bytes { page, count: page.usual_text().count() };
        Self { frequency, preset, speed: page.call.speed, ric: Ric(page.call), message: Message(page), bytes }
    }

    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        let custom = match self.preset {
            Preset::Custom(registers) => [
                Some(Line::Field("Custom_preset_module", Data::Text("CC1101"))),
                Some(Line::Field("Custom_preset_data", Data::Bytes(registers.bytes()))),
            ],
            _ => [None, None],
        };
        let radio = [
            Line::Field("Frequency", Data::Number(self.frequency)),
            Line::Field("Preset", Data::Text(self.preset.name())),
        ];
        let page = [
            Line::Field("Protocol", Data::Text(PROTOCOL)),
            Line::Field("Ric", Data::Items(&self.ric)),
            Line::Field("Message", Data::Items(&self.message)),
            Line::Field("MsgLen", Data::Number(self.bytes.count() as u32)),
            Line::Field("PocsagVer", Data::Number(self.speed.bits_per_second())),
            Line::Field("Msg", Data::Items(&self.bytes)),
        ];
        header(PAGE_FILE, 1).into_iter().chain(radio).chain(custom.into_iter().flatten()).chain(page)
    }
}

impl Items for Ric {
    fn count(&self) -> usize {
        1
    }

    fn write(&self, _: usize, out: &mut dyn Write) -> fmt::Result {
        let Call { speed, address, function, .. } = self.0;
        write!(out, "[P{}]\x1B#RIC: {address}\x1B# | {}", speed.bits_per_second(), heading(function))
    }
}

/// The app puts a space after each text, because it may add another one to it.
impl Items for Message<'_> {
    fn count(&self) -> usize {
        1
    }

    fn write(&self, _: usize, out: &mut dyn Write) -> fmt::Result {
        // The app writes the end of a line as it is, so a sender can write lines of the file.
        let letters = self.0.usual_text().map(|letter| if matches!(letter, '\n' | '\r') { ' ' } else { letter });
        letters.chain([' ']).try_for_each(|letter| out.write_char(letter))
    }
}

impl Items for Bytes<'_> {
    fn count(&self) -> usize {
        self.count + 1
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        write!(out, "{:02X}", u32::from(self.page.usual_text().from(at).next().unwrap_or(' ')))
    }
}

/// What a file says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Saved {
    /// In hertz. The app opens a file without it, or without a preset, as well.
    pub frequency: Option<u32>,
    pub preset: Option<Preset>,
    pub page: Heard,
}

/// Reads the file of a page. Of a line that is there twice the first counts.
///
/// The app joins the texts of the pages that follow each other, and keeps the last address. Such a file is one page.
#[derive(Debug)]
pub struct PageReader {
    /// The first one, which every later answer repeats.
    error: Option<Error>,
    header: Header<()>,
    has_header: bool,
    line: u32,
    frequency: Option<u32>,
    preset: Option<Preset>,
    registers: ([u8; Registers::LONGEST], usize),
    has_protocol: bool,
    who: Option<(u32, Function)>,
    speed: Option<Speed>,
    length: Option<usize>,
    /// With the space at its end.
    text: ([u8; Heard::LONGEST_TEXT + 1], usize),
}

impl Default for PageReader {
    fn default() -> Self {
        Self::new()
    }
}

impl PageReader {
    pub const fn new() -> Self {
        Self {
            error: None,
            header: Header::new(KINDS),
            has_header: false,
            line: 1,
            frequency: None,
            preset: None,
            registers: ([0; Registers::LONGEST], 0),
            has_protocol: false,
            who: None,
            speed: None,
            length: None,
            text: ([0; Heard::LONGEST_TEXT + 1], 0),
        }
    }

    /// An error is about the whole file, which is then not opened.
    pub fn read(&mut self, part: &Part<'_>) -> Result<(), Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        self.take(part).inspect_err(|error| self.error = Some(*error))
    }

    fn take(&mut self, part: &Part<'_>) -> Result<(), Error> {
        self.line = part.place.line;
        if !self.has_header {
            self.has_header = self.header.read(part)?.is_some();
            return Ok(());
        }
        let Some(Field { key, value }) = part.field else { return Ok(()) };
        match key {
            "Frequency" => first(&mut self.frequency, value.numbers().one()?),
            // The custom one has its registers on another line.
            "Preset" => self.preset = self.preset.or(Preset::named(value.text()?)),
            "Custom_preset_data" => collect(part, &mut self.registers)?,
            "Protocol" => {
                if value.text()? != PROTOCOL {
                    return Err(value.error(Fault::Unknown));
                }
                self.has_protocol = true;
            }
            "Ric" => first(&mut self.who, who(value.text()?).ok_or(value.error(Fault::Unknown))?),
            "PocsagVer" => {
                let speed = value.numbers().one()?;
                let known = Speed::ALL.into_iter().find(|known| known.bits_per_second() == speed);
                first(&mut self.speed, known.ok_or(value.error(Fault::Unknown))?);
            }
            "MsgLen" => first(&mut self.length, value.numbers().one()?),
            "Msg" => collect(part, &mut self.text)?,
            _ => {}
        }
        Ok(())
    }

    /// What was in the file, once all of it was read.
    pub fn finish(self) -> Result<Saved, Error> {
        let fail = |fault| Error { line: self.line, fault };
        if let Some(error) = self.error.or(self.header.missing().map(fail)) {
            return Err(error);
        }
        if !self.has_protocol {
            return Err(fail(Fault::Missing("Protocol")));
        }
        let (address, function) = self.who.ok_or(fail(Fault::Missing("Ric")))?;
        let length = self.length.ok_or(fail(Fault::Missing("MsgLen")))?;
        let (text, count) = &self.text;
        let text = text[..*count].get(..length).ok_or(fail(Fault::TooFew))?;
        // Files from before the other speeds do not say it.
        let speed = self.speed.unwrap_or(Speed::Baud1200);
        let call = Call { speed, address, function, is_cut: false };
        let page = Heard::new(call, text.strip_suffix(b" ").unwrap_or(text)).map_err(fail)?;
        let (registers, count) = &self.registers;
        let preset = match self.preset {
            // The app leaves the registers empty until the person chooses a preset.
            None if *count > 0 => Some(Preset::Custom(Registers::new(&registers[..*count]).map_err(fail)?)),
            preset => preset,
        };
        Ok(Saved { frequency: self.frequency, preset, page })
    }
}

/// The address and the function in `[P1200]\x1B#RIC: 1234567\x1B# | \x1B#Msg:\x1B# `.
fn who(ric: &str) -> Option<(u32, Function)> {
    // To look for more than one letter at once takes a kilobyte of the flash.
    let (_, ric) = ric.split_once(':').filter(|(name, _)| name.ends_with("RIC"))?;
    let (address, end) = ric.strip_prefix(' ')?.split_once('\x1B')?;
    let end = end.strip_prefix("# | ")?;
    let function =
        Function::ALL.into_iter().find(|function| heading(*function).trim_ascii_end() == end.trim_ascii_end())?;
    Some((address.parse().ok().filter(|address| *address < 1 << 21)?, function))
}

fn first<T>(place: &mut Option<T>, value: T) {
    place.get_or_insert(value);
}

/// Adds the bytes of one part of a line to those of its other parts.
fn collect<const MOST: usize>(part: &Part<'_>, (bytes, count): &mut ([u8; MOST], usize)) -> Result<(), Error> {
    let Some(Field { value, .. }) = part.field else { return Ok(()) };
    if part.is_first && *count > 0 {
        return Err(value.error(Fault::TooMany));
    }
    for byte in value.bytes() {
        *bytes.get_mut(*count).ok_or(value.error(Fault::TooMany))? = byte?;
        *count += 1;
    }
    Ok(())
}
