// SPDX-License-Identifier: GPL-3.0-only

//! The settings, in the file of Momentum's app, so that each finds what the other saved.

use core::convert::Infallible;

use oxiflipper_files::{Change, Data, Line, Part, Piece, Update, Writer, header, parts};
use oxiflipper_kit::{Fault, Files, Over, Trouble, read_lines, save_lines};

const FILE: &str = "blackjack.settings";
const KIND: &str = "Blackjack config file";
/// The file has 230 bytes when Momentum writes it. A larger one is not from either of us, and is written anew.
const LARGEST: usize = 1024;

const CARD: &str = "AnimationDuration";
const NOTICE: &str = "MessageDuration";
const MONEY: &str = "StartingMoney";
const PRICE: &str = "RoundPrice";
const SOUND: &str = "SoundEffects";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// How long a card is on its way, in milliseconds.
    pub card: u32,
    /// How long a message stays, in milliseconds.
    pub notice: u32,
    pub money: u32,
    pub price: u32,
    /// Momentum's app saves it, never says so and makes no sound. It is kept as it is.
    has_sound: bool,
}

/// The two lines without which Momentum reads nothing else of a file.
#[derive(Default)]
struct Start {
    has_kind: bool,
    has_version: bool,
}

impl Start {
    fn see(&mut self, part: &Part<'_>) {
        match &part.field {
            Some(field) if field.key == "Filetype" => self.has_kind = true,
            Some(field) if field.key == "Version" && self.has_kind => self.has_version = true,
            _ => {}
        }
    }

    const fn is_whole(&self) -> bool {
        self.has_kind && self.has_version
    }
}

/// What Left and Right change, in the order of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setting {
    Money,
    Price,
    Card,
    Notice,
}

impl Setting {
    pub const ALL: [Self; 4] = [Self::Money, Self::Price, Self::Card, Self::Notice];
}

impl Settings {
    /// What Momentum begins with.
    pub const FIRST: Self = Self { card: 800, notice: 1500, money: 200, price: 10, has_sound: true };

    /// One step up or down, as far as Momentum goes. A value from a file that is already further can come back.
    pub fn change(&mut self, setting: Setting, is_more: bool) {
        let (value, by, least, most) = match setting {
            Setting::Money => (&mut self.money, 10, self.price, 399),
            Setting::Price => (&mut self.price, 10, 5, self.money),
            Setting::Card => (&mut self.card, 100, 0, 1999),
            Setting::Notice => (&mut self.notice, 100, 0, 1999),
        };
        let next = if is_more { value.checked_add(by) } else { value.checked_sub(by) };
        let is_back = |next: &u32| if is_more { *next <= most } else { *next >= least };
        if let Some(next) = next.filter(is_back) {
            *value = next;
        }
    }

    /// Whatever is not there, or is no number, is what Momentum begins with. As in Momentum, the first line of two is
    /// the one that counts, and a file needs a header that can say anything.
    pub fn read(files: &mut dyn Files) -> Result<Self, Trouble> {
        let mut settings = Self::FIRST;
        let (mut start, mut numbers, mut sound) = (Start::default(), [None; 4], None);
        let result = read_lines::<96>(files, FILE, |part| {
            start.see(&part);
            let Some(field) = part.field.filter(|_| start.is_whole()) else { return Ok(()) };
            if let Some(at) = [CARD, NOTICE, MONEY, PRICE].iter().position(|key| *key == field.key) {
                numbers[at].get_or_insert(field.value.numbers::<u32>().next().and_then(Result::ok));
            } else if field.key == SOUND {
                sound.get_or_insert(field.value.switches().next().and_then(Result::ok));
            }
            Ok(())
        });
        match result {
            Err(Fault::Card(Trouble::Gone)) => return Ok(settings),
            Err(Fault::Card(trouble)) => return Err(trouble),
            Ok(()) | Err(Fault::Content(_)) => {}
        }
        let places = [&mut settings.card, &mut settings.notice, &mut settings.money, &mut settings.price];
        for (place, number) in places.into_iter().zip(numbers) {
            *place = number.flatten().unwrap_or(*place);
        }
        settings.has_sound = sound.flatten().unwrap_or(settings.has_sound);
        Ok(settings)
    }

    pub fn save(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let mut old = [0; LARGEST];
        let mut length = 0;
        loop {
            match files.read(FILE, length as u32, &mut old[length..]) {
                Ok(0) => break,
                Ok(count) => length += count,
                Err(Trouble::Gone) => break,
                Err(trouble) => return Err(trouble),
            }
        }
        let set = |key, data| (key, Change::Set(data));
        let mut update = Update::new([
            set(CARD, Data::Number(self.card)),
            set(NOTICE, Data::Number(self.notice)),
            set(MONEY, Data::Number(self.money)),
            set(PRICE, Data::Number(self.price)),
            set(SOUND, Data::Switch(self.has_sound)),
        ]);
        let mut start = Start::default();
        let Ok(()) = parts(&old[..length], |part| -> Result<(), Infallible> {
            start.see(&part);
            update.scan(&part);
            Ok(())
        });
        if !start.is_whole() || length == LARGEST {
            return save_lines(files, FILE, Over::Itself, self.lines());
        }
        let mut pieces = update.pieces();
        let mut rest: &[u8] = &[];
        let mut line = None;
        files.save(FILE, Over::Itself, &mut |out| {
            let mut written = 0;
            while written < out.len() {
                if !rest.is_empty() {
                    let count = rest.len().min(out.len() - written);
                    out[written..written + count].copy_from_slice(&rest[..count]);
                    (rest, written) = (&rest[count..], written + count);
                    continue;
                }
                let count = line.as_mut().map_or(0, |line: &mut Writer<_>| line.fill(&mut out[written..]));
                if count > 0 {
                    written += count;
                    continue;
                }
                match pieces.next() {
                    Some(Piece::Old(range)) => rest = &old[range.start as usize..range.end as usize],
                    Some(Piece::New(new)) => line = Some(Writer::new([new])),
                    None => break,
                }
            }
            written
        })
    }

    /// A new file, word by word as Momentum writes it.
    fn lines(&self) -> impl Iterator<Item = Line<'static>> + use<> {
        let [kind, version] = header(KIND, 1);
        [
            kind,
            version,
            Line::Comment("Card animation duration in ms"),
            Line::Field(CARD, Data::Number(self.card)),
            Line::Comment("Popup message duration in ms"),
            Line::Field(NOTICE, Data::Number(self.notice)),
            Line::Comment("Player's starting money"),
            Line::Field(MONEY, Data::Number(self.money)),
            Line::Comment("Round price"),
            Line::Field(PRICE, Data::Number(self.price)),
            Line::Comment("Enable sound effects"),
            Line::Field(SOUND, Data::Switch(self.has_sound)),
        ]
        .into_iter()
    }
}

#[cfg(test)]
mod tests;
