// SPDX-License-Identifier: GPL-3.0-only

use core::num::{IntErrorKind, ParseIntError};
use core::str::FromStr;
use oxiflipper_stays::Stays;

use oxiflipper_hid::{Address, Buttons, Key, Media, Modifiers, Name, UsbIdentity, usb};

use crate::{Layout, names};

/// Why a script stops at a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Fault {
    /// No command and no key has this name.
    Unknown,
    /// The line has more than 128 bytes, and the command may go on after them. A text can have any length.
    LineTooLong,
    MissingValue,
    NotANumber,
    NumberTooBig,
    /// The layout has no key for this letter.
    NoKey(char),
    /// A keyboard says up to six keys at once. Modifiers and the buttons of the mouse do not count.
    TooManyKeys,
}

/// Where a script does something else than what is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Doubt {
    /// There is more in the line than the command takes, and it is ignored.
    MoreText,
    NothingToType,
    /// The layout has no key for this letter, the first of its kind in the line. The rest is typed.
    NotTyped(char),
    /// They are not typed, as with Momentum. `SPACE` types one there.
    SpacesAtEnd,
    /// What is let go of was not held.
    NotHeld,
    NothingToRepeat,
    /// The identity is only taken from the first command. The computer already knows the device when the others come.
    IdentityTooLate,
    IdentityNotUnderstood,
    /// A name has more letters than there is room for, or some that are not UTF-8. Only the first are said.
    NameCut,
}

/// Who the device should say it is, and with that, which way the script wants to take to the computer.
///
/// A name that is empty was not given.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Identity {
    Usb(UsbIdentity),
    /// An address that is None was not given. See `BluetoothIdentity::of` for what stands in its place.
    Bluetooth {
        address: Option<Address>,
        name: Name<19>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Command {
    /// A comment, or a line that says nothing. The default delay goes before it too, so that a script takes as long as it
    /// does with Momentum.
    Nothing,
    Identity(Identity),
    Delay(u32),
    /// Before each command from here on.
    DefaultDelay(u32),
    /// Around each letter of the next text.
    TextDelay(u32),
    /// Around each letter of all texts from here on.
    DefaultTextDelay(u32),
    /// The text itself comes after it, letter by letter.
    Text(Text),
    Repeat(u32),
    Tap(Chord),
    Hold(Chord),
    Release(Chord),
    SysRq(Key),
    AltCode(Code),
    Globe(Chord),
    Media(Media),
    Move {
        x: i32,
        y: i32,
    },
    Scroll(i32),
    WaitForButton,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) struct Text {
    pub way: Way,
    pub then_enter: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Way {
    /// By the keys of the layout.
    Keys,
    /// By the number of each letter, with Alt held. Windows takes it on any layout.
    Codes,
}

/// What is pressed together.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) struct Chord {
    pub modifiers: Modifiers,
    pub press: Press,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Press {
    /// Only the modifiers.
    Nothing,
    Key(Key),
    Button(Buttons),
}

/// The number of a letter, digit by digit, because a zero in front counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) struct Code {
    digits: [u8; Self::MOST_DIGITS],
    length: usize,
}

/// A command, and what is odd about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Parsed {
    pub command: Command,
    pub doubt: Option<Doubt>,
}

/// The rest of a line after the command.
struct Values<'a> {
    rest: &'a str,
    has_more: bool,
}

impl Text {
    pub fn named(word: &[u8]) -> Option<Self> {
        let (way, then_enter) = match word {
            b"STRING" => (Way::Keys, false),
            b"STRINGLN" => (Way::Keys, true),
            b"ALTSTRING" | b"ALTCODE" => (Way::Codes, false),
            _ => return None,
        };
        Some(Self { way, then_enter })
    }
}

impl Chord {
    pub const fn key(key: Key) -> Self {
        Self { modifiers: Modifiers::NONE, press: Press::Key(key) }
    }
}

impl Code {
    /// As many as a number of 32 bits has.
    pub const MOST_DIGITS: usize = 10;

    pub fn of(letter: u8) -> Self {
        let digits = [letter / 100, letter / 10 % 10, letter % 10];
        let empty = usize::from(letter < 100) + usize::from(letter < 10);
        let mut code = Self { digits: [0; Self::MOST_DIGITS], length: 0 };
        for digit in digits.into_iter().skip(empty) {
            code.push(digit);
        }
        code
    }

    fn read(word: &str) -> Result<Self, Fault> {
        let mut code = Self { digits: [0; Self::MOST_DIGITS], length: 0 };
        for letter in word.bytes() {
            if !letter.is_ascii_digit() {
                return Err(Fault::NotANumber);
            }
            if !code.push(letter - b'0') {
                return Err(Fault::NumberTooBig);
            }
        }
        Ok(code)
    }

    fn push(&mut self, digit: u8) -> bool {
        let slot = self.digits.get_mut(self.length);
        self.length += usize::from(slot.is_some());
        slot.map(|slot| *slot = digit).is_some()
    }

    pub fn keys(&self) -> impl Iterator<Item = Key> {
        self.digits.iter().take(self.length).filter_map(|digit| Key::keypad(*digit))
    }
}

impl Parsed {
    pub const NOTHING: Self = Self { command: Command::Nothing, doubt: None };

    /// What a line says that has no space at its ends. What a text says is not in the line: see [`Command::Text`].
    ///
    /// When the line goes on after what is here, `cut` says why that could not be kept. It does not matter when the
    /// command is over before the end.
    pub fn read(line: &str, cut: Option<Fault>, layout: &Layout) -> Result<Self, Fault> {
        let mut parsed = Self::read_whole(line, layout)?;
        if let Some(cut) = cut
            && parsed.doubt.is_none()
        {
            match parsed.command {
                Command::Identity(_) => parsed.doubt = Some(Doubt::NameCut),
                _ => return Err(cut),
            }
        }
        Ok(parsed)
    }

    fn read_whole(line: &str, layout: &Layout) -> Result<Self, Fault> {
        let (name, rest) = line.split_once(is_space).unwrap_or((line, ""));
        let mut values = Values { rest: rest.trim_start(), has_more: false };
        let command = match name {
            "REM" => return Ok(Self::NOTHING),
            // A text with something to type never gets here.
            "STRINGLN" => Command::Tap(Chord::key(Key::ENTER)),
            "STRING" | "ALTSTRING" | "ALTCODE" => {
                return Ok(Self { command: Command::Nothing, doubt: Some(Doubt::NothingToType) });
            }
            "ID" => return Ok(identity(usb_identity(values.rest))),
            "BLE_ID" | "BT_ID" => return Ok(identity(bluetooth_identity(values.rest))),
            "DELAY" => Command::Delay(values.number()?),
            "DEFAULT_DELAY" | "DEFAULTDELAY" => Command::DefaultDelay(values.number()?),
            "STRING_DELAY" | "STRINGDELAY" => Command::TextDelay(values.number()?),
            "DEFAULT_STRING_DELAY" | "DEFAULTSTRINGDELAY" => Command::DefaultTextDelay(values.number()?),
            "REPEAT" => Command::Repeat(values.number()?),
            "SYSRQ" => Command::SysRq(values.system_key()?),
            "ALTCHAR" => Command::AltCode(Code::read(values.word()?)?),
            "HOLD" => Command::Hold(values.chord(layout)?),
            "RELEASE" => Command::Release(values.chord(layout)?),
            "WAIT_FOR_BUTTON_PRESS" => Command::WaitForButton,
            "MEDIA" => Command::Media(names::media(values.word()?).ok_or(Fault::Unknown)?),
            "GLOBE" => Command::Globe(values.chord(layout)?),
            "MOUSEMOVE" | "MOUSE_MOVE" => Command::Move { x: values.number()?, y: values.number()? },
            "MOUSESCROLL" | "MOUSE_SCROLL" => Command::Scroll(values.number()?),
            _ => {
                values.rest = line;
                Command::Tap(values.chord(layout)?)
            }
        };
        let has_more = values.has_more || !values.rest.is_empty();
        Ok(Self { command, doubt: has_more.then_some(Doubt::MoreText) })
    }
}

pub(crate) fn is_space(letter: char) -> bool {
    letter.is_ascii_whitespace()
}

impl<'a> Values<'a> {
    fn word(&mut self) -> Result<&'a str, Fault> {
        let (word, rest) = self.rest.split_once(is_space).unwrap_or((self.rest, ""));
        self.rest = rest.trim_start();
        if word.is_empty() { Err(Fault::MissingValue) } else { Ok(word) }
    }

    /// What is written against a number, as in `100ms`, is not part of it.
    fn number<T: FromStr<Err = ParseIntError>>(&mut self) -> Result<T, Fault> {
        let word = self.word()?;
        let sign = usize::from(word.starts_with(['-', '+']));
        let digits = word.bytes().skip(sign).take_while(u8::is_ascii_digit).count();
        let (number, more) = word.split_at(sign + digits);
        self.has_more |= !more.is_empty();
        number.parse().map_err(|error: ParseIntError| match error.kind() {
            IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => Fault::NumberTooBig,
            _ => Fault::NotANumber,
        })
    }

    /// Modifiers with a space or a hyphen after each, and then at most one thing to press.
    fn chord(&mut self, layout: &Layout) -> Result<Chord, Fault> {
        let mut modifiers = Modifiers::NONE;
        while let Some((modifier, rest)) = modifier(self.rest) {
            modifiers |= modifier;
            self.rest = rest;
        }
        let word = match self.word() {
            Err(_) if modifiers != Modifiers::NONE => return Ok(Chord { modifiers, press: Press::Nothing }),
            word => word?,
        };
        let press = if let Some(key) = names::key(word) {
            Press::Key(key)
        } else if let Some(button) = names::button(word) {
            Press::Button(button)
        } else {
            let letter = only_letter(word)?;
            let (needed, key) = layout.stroke(letter).ok_or(Fault::NoKey(letter))?;
            // `GUI R` is the key that has an R on it, without Shift. A symbol is only on its key together with what it
            // needs, so `CTRL +` presses Shift too.
            if !letter.is_ascii_alphanumeric() {
                modifiers |= needed;
            }
            Press::Key(key)
        };
        Ok(Chord { modifiers, press })
    }

    /// Linux takes these keys by their place on an American keyboard, whatever the layout: see `sysrq_xlate` in its
    /// `drivers/tty/sysrq.c`.
    fn system_key(&mut self) -> Result<Key, Fault> {
        let word = self.word()?;
        if let Some(key) = names::key(word) {
            return Ok(key);
        }
        let letter = only_letter(word)?;
        Layout::US.stroke(letter).map(|(_, key)| key).ok_or(Fault::NoKey(letter))
    }
}

fn modifier(text: &str) -> Option<(Modifiers, &str)> {
    names::MODIFIERS.iter().find_map(|(name, modifier)| {
        let rest = text.strip_prefix(name)?;
        let rest = if rest.is_empty() { rest } else { rest.strip_prefix(|c| is_space(c) || c == '-')? };
        Some((*modifier, rest.trim_start()))
    })
}

fn only_letter(word: &str) -> Result<char, Fault> {
    let mut letters = word.chars();
    match (letters.next(), letters.next()) {
        (Some(letter), None) => Ok(letter),
        _ => Err(Fault::Unknown),
    }
}

fn identity(read: Option<(Identity, bool)>) -> Parsed {
    match read {
        Some((identity, is_whole)) => {
            Parsed { command: Command::Identity(identity), doubt: (!is_whole).then_some(Doubt::NameCut) }
        }
        None => Parsed { command: Command::Nothing, doubt: Some(Doubt::IdentityNotUnderstood) },
    }
}

/// `046D:C529 Manufacturer:Product`, with the names or without. A number of zero stands for the usual one.
fn usb_identity(value: &str) -> Option<(Identity, bool)> {
    let (vendor, rest) = hexadecimal(value)?;
    let (product, rest) = hexadecimal(rest.strip_prefix(':')?.trim_start())?;
    // What is written against the number is not part of it, and not of the names either.
    let names = rest.split_once(is_space).map_or("", |(_, names)| names.trim_start());
    let (manufacturer, name) = names.split_once(':').unwrap_or((names, ""));
    let or_usual = |number, usual| if number == 0 { usual } else { number };
    let identity = UsbIdentity {
        vendor: or_usual(vendor, usb::VENDOR),
        product: or_usual(product, usb::PRODUCT),
        manufacturer: Name::new(manufacturer),
        name: Name::new(name),
    };
    let is_whole = identity.manufacturer.as_str() == manufacturer && identity.name.as_str() == name;
    Some((Identity::Usb(identity), is_whole))
}

/// `AA:BB:CC:DD:EE:FF Name`. Each number has its place, and any one letter can be between two of them.
fn bluetooth_identity(value: &str) -> Option<(Identity, bool)> {
    let mut address = [0; 6];
    for (i, byte) in address.iter_mut().enumerate() {
        let (number, _) = hexadecimal(value.get(i * 3..i * 3 + 2)?.trim_start())?;
        *byte = u8::try_from(number).ok()?;
    }
    let mut rest = value.get(address.len() * 3 - 1..)?.chars();
    rest.next();
    let name = Name::new(rest.as_str());
    Some((Identity::Bluetooth { address: Address::chosen(address), name }, name.as_str() == rest.as_str()))
}

/// The number that the text starts with, with `0x` before it or without, and what follows it.
fn hexadecimal(text: &str) -> Option<(u16, &str)> {
    let text = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
    let digits = text.bytes().take_while(u8::is_ascii_hexdigit).count();
    let (number, rest) = text.split_at(digits);
    Some((u16::from_str_radix(number, 16).ok()?, rest))
}
