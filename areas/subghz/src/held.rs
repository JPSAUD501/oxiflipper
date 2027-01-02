// SPDX-License-Identifier: GPL-3.0-only

use core::num::NonZeroU32;

use oxiflipper_app::Tell;
use oxiflipper_design::{LONGEST, Line};
use oxiflipper_ports::codes::{
    BinRaw, Code, Codes, Debounce, Extra, Maker, Name, Pace, Preset, Protocol, Radio, Registers, Secret, Selection,
    Strength,
};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::Stays;

use oxiflipper_ports::ears::pages::{Call, Function, Speed};
use oxiflipper_ports::ears::weather::{Sensor, Tire, TireSensor};

use crate::{
    Again, Found, Gist, Goes, Heard, Listening, Modulation, Of, Page, Repeats, Report, WhenFull, Where, heard::Rows,
};

/// What was heard, whole, for the work that says, saves or sends it. The screen has the place of each.
#[derive(Stays)]
pub struct Held {
    items: [Option<Item>; Rows::MOST],
    makers: [Option<Name>; Held::MAKERS],
    tunings: [Option<(u32, HeardWith)>; Held::TUNINGS],
    /// Of what was heard with a modulation that is none of ours. Each takes over a hundred bytes, so there are few.
    own: [Option<Registers>; Held::OWN],
    /// The bits of the last signal that no protocol knew. There is no room for more than one.
    bits: BinRaw,
    /// Where the last one went, from which the next goes on.
    last: u8,
    /// Where the file of what was heard still has one that is not here any more, a bit for each place.
    gone: [u8; Rows::MOST.div_ceil(8)],
    /// The file of what was heard has these. Else it is not known what it has, and nobody writes to it.
    pub(crate) is_on_card: bool,
    /// How fast the GPS turned out to speak.
    pub(crate) gps_speed: Option<NonZeroU32>,
}

/// What came of keeping one signal, until somebody tells it.
pub(crate) struct Outcome {
    /// Which ones had to go for it.
    gone: [Option<u8>; 2],
    /// As the list has it. None when there was no room for it.
    pub heard: Option<Heard>,
}

impl Outcome {
    const fn full(gone: Option<u8>) -> Self {
        Self { gone: [gone, None], heard: None }
    }

    pub async fn tell(&self, tell: &Tell<'_, Found>) {
        for gone in self.gone.into_iter().flatten() {
            tell.fact(Found::Forgotten(gone)).await;
        }
        tell.fact(self.heard.clone().map_or(Found::Full, Found::Heard)).await;
    }
}

/// A [`Code`] or a [`Report`] with short numbers in the place of what many of them have. There are a hundred, so each
/// byte counts.
#[derive(Clone, Copy, Stays)]
struct Item {
    /// Of a sensor its message, and of a page who it is for.
    key: u64,
    slim: Slim,
    when: When,
    /// None as [`Item::NOWHERE`].
    place: Where,
    /// The longest code has 176.
    bits: u8,
    /// None for a report, and for the bits of an unknown one, which have [`Slim::None`].
    protocol: Option<Protocol>,
    times: u8,
    mark: Mark,
    /// What the file of what was heard does not have yet.
    due: Due,
}

const _: () = assert!(size_of::<Option<Item>>() == 40, "one more byte is eight in each of a hundred");

/// Its tuning in the lowest four bits, then the list that it is in, and whether it is saved.
#[derive(Clone, Copy, Stays)]
struct Mark(u8);

impl Mark {
    const SAVED: u8 = 1 << 6;

    const fn new(tuning: u8, of: Of) -> Self {
        Self(tuning & 0xF | (of as u8) << 4)
    }

    fn tuning(self) -> usize {
        usize::from(self.0 & 0xF)
    }

    const fn list(self) -> u8 {
        self.0 >> 4 & 3
    }

    const fn is_of(self, of: Of) -> bool {
        self.list() == of as u8
    }

    const fn is_saved(self) -> bool {
        self.0 & Self::SAVED != 0
    }
}

/// A moment to the second, in 32 bits. What is after 2043 is in that year.
#[derive(Clone, Copy, Stays)]
pub(crate) struct When(pub u32);

impl When {
    pub fn of(when: Stamp) -> Self {
        let year = u32::from(when.year.clamp(1980, 2043) - 1980);
        let day = year << 9 | u32::from(when.month) << 5 | u32::from(when.day);
        Self(day << 17 | u32::from(when.hour) << 12 | u32::from(when.minute) << 6 | u32::from(when.second))
    }

    pub fn stamp(self) -> Stamp {
        let part = |from: u32, bits: u32| (self.0 >> from & ((1 << bits) - 1)) as u8;
        Stamp {
            year: 1980 + (self.0 >> 26) as u16,
            month: part(22, 4),
            day: part(17, 5),
            hour: part(12, 5),
            minute: part(6, 6),
            second: part(0, 6),
        }
    }
}

/// An [`Extra`] whose maker is a number, or what a report is beside its key. Numbers are in bytes, so that there is no room
/// lost before them.
#[derive(Clone, Copy, PartialEq, Stays)]
enum Slim {
    None,
    Pace([u8; 4], Option<u8>),
    Maker(Option<u8>, Option<[u8; 4]>),
    Seed(Option<[u8; 4]>),
    Checksum(u8),
    More([u8; 4]),
    FirstHalf([u8; 8]),
    Rest([u8; 8]),
    Held([u8; 4]),
    Long([u8; 14]),
    /// With what [`Reading::beside`](oxiflipper_ports::ears::weather::Reading::beside) says.
    Weather(Sensor, [u8; 8]),
    Tire(TireSensor),
    /// Its text is in other places of the list, in their order, because a list has few pages with a long text, and only one
    /// kind of thing at a time can fill it. A [`Slim::Text`] is no thing of the list by itself.
    Page {
        speed: Speed,
        function: Function,
        is_cut: bool,
        is_damaged: bool,
    },
    /// A part of the text of the page in the place that [`Item::bits`] says. Its first letters are in [`Item::key`], and
    /// zeros are after the last.
    Text([u8; Item::LETTERS - 8]),
}

/// What a place still needs on the card, in one byte, because there are a hundred: how strong it was, in dBm, and as a
/// number over zero when it was there before.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub(crate) struct Due(i8);

impl Due {
    const NOTHING: Self = Self(0);
    /// What was there is not there any more.
    pub const GONE: Self = Self(i8::MAX);
    /// It is still there, with other numbers, and nobody heard it since.
    const CHANGED: Self = Self(i8::MIN);
    const LEAST: i16 = -126;

    fn heard(strength: Strength, is_new: bool) -> Self {
        // A strength is in tenths.
        let strength = (strength.0 / 10).clamp(Self::LEAST, -1) as i8;
        Self(if is_new { strength } else { -strength })
    }

    pub const fn is_new(self) -> bool {
        self.0 < 0 && self.0 != Self::CHANGED.0
    }

    fn strength(self) -> Option<Strength> {
        let has_one = ![Self::NOTHING, Self::GONE, Self::CHANGED].contains(&self);
        has_one.then(|| Strength(-10 * i16::from(self.0.abs())))
    }
}

/// One of the things that are held.
#[allow(clippy::large_enum_variant, reason = "it is looked at at once, and there is no heap to put a text in")]
pub enum Kept<'a> {
    Code(Code),
    Bits(&'a BinRaw),
    /// Its file also says when it came.
    Report {
        report: Report,
        when: Stamp,
    },
}

/// With what something was heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum HeardWith {
    Ours(Modulation),
    /// One that is none of ours, by the place that [`Held::tune`] gave it.
    Own(u8),
}

/// Where and when something is heard.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub frequency: u32,
    pub modulation: HeardWith,
    pub strength: Strength,
    pub when: Stamp,
    pub place: Option<Where>,
    pub of: Of,
}

impl Item {
    const NOWHERE: Where = Where { latitude: i32::MIN, longitude: i32::MIN };
    /// How many letters of a text one place has.
    const LETTERS: usize = 22;

    fn new(moment: &Moment, tuning: u8) -> Self {
        Self {
            key: 0,
            slim: Slim::None,
            when: When::of(moment.when),
            place: moment.place.unwrap_or(Self::NOWHERE),
            bits: 0,
            protocol: None,
            times: 1,
            mark: Mark::new(tuning, moment.of),
            due: Due::NOTHING,
        }
    }

    const fn with(self, code: &Code) -> Self {
        Self { protocol: Some(code.protocol()), bits: code.bits() as u8, key: code.key(), ..self }
    }

    fn with_report(self, report: &Report) -> Self {
        let (key, bits, slim) = match report {
            Report::Weather(reading) => {
                (reading.data, reading.bits, Slim::Weather(reading.sensor, reading.beside().to_le_bytes()))
            }
            Report::Tire(tire) => (tire.data, tire.sensor.bits(), Slim::Tire(tire.sensor)),
            Report::Page(Page { call: Call { speed, address, function, is_cut }, is_damaged, .. }) => {
                let slim = Slim::Page { speed: *speed, function: *function, is_cut: *is_cut, is_damaged: *is_damaged };
                ((*address).into(), 0, slim)
            }
        };
        Self { key, bits, slim, ..self }
    }

    /// A part of the text of this page.
    fn text(self, at: usize, part: &str) -> Self {
        let mut letters = [0; Self::LETTERS];
        letters.iter_mut().zip(part.bytes()).for_each(|(place, letter)| *place = letter);
        let (first, rest) = letters.split_at(8);
        let first = first.iter().fold(0, |key, letter| key << 8 | u64::from(*letter));
        let mut last = [0; Self::LETTERS - 8];
        last.copy_from_slice(rest);
        Self { key: first, bits: at as u8, slim: Slim::Text(last), due: Due::NOTHING, ..self }
    }

    /// Its letters, when it is a part of the text of this page.
    fn letters_of(&self, at: usize) -> Option<impl Iterator<Item = char> + use<>> {
        let Slim::Text(rest) = self.slim else { return None };
        let letters = self.key.to_be_bytes().into_iter().chain(rest).filter(|letter| *letter != 0).map(char::from);
        (usize::from(self.bits) == at).then_some(letters)
    }

    const fn is_text(&self) -> bool {
        matches!(self.slim, Slim::Text(_))
    }

    const fn is_bits(&self) -> bool {
        self.protocol.is_none() && matches!(self.slim, Slim::None)
    }

    fn place(&self) -> Option<Where> {
        Some(self.place).filter(|place| *place != Self::NOWHERE)
    }

    /// It is the one that was there, pressed once more.
    fn after(mut self, before: Option<Self>) -> Self {
        if let Some(before) = before {
            self.times = before.times.saturating_add(1);
            self.mark.0 |= before.mark.0 & Mark::SAVED;
            self.due = before.due;
            if self.place().is_none() {
                self.place = before.place;
            }
        }
        self
    }
}

/// As a call of its own it is written where it goes. Within [`Held::default`] it would be on the stack once more.
#[inline(never)]
fn nothing<T: Copy, const COUNT: usize>() -> [Option<T>; COUNT] {
    [None; COUNT]
}

impl Default for Held {
    fn default() -> Self {
        Self {
            items: nothing(),
            makers: nothing(),
            tunings: nothing(),
            own: nothing(),
            bits: BinRaw::EMPTY,
            last: 0,
            gone: [0; Rows::MOST.div_ceil(8)],
            is_on_card: false,
            gps_speed: None,
        }
    }
}

impl Held {
    const MAKERS: usize = 8;
    const TUNINGS: usize = 16;
    const OWN: usize = 2;

    pub fn get(&self, at: u8, again: Again) -> Option<(Kept<'_>, Radio, Stamp)> {
        let item = self.items.get(usize::from(at))?.as_ref()?;
        let radio = self.radio(item)?;
        let when = item.when.stamp();
        let kept = match item.protocol {
            None if item.is_bits() => Kept::Bits(&self.bits),
            None => Kept::Report { report: self.report(at.into(), again)?, when },
            Some(_) => Kept::Code(self.code(at.into())?),
        };
        Some((kept, radio, when))
    }

    /// The same for a code alone.
    pub(crate) fn whole(&self, at: u8) -> Option<(Code, Radio, Stamp)> {
        let (item, code) = ((*self.items.get(usize::from(at))?)?, self.code(at.into())?);
        Some((code, self.radio(&item)?, item.when.stamp()))
    }

    /// How the radio was set for it.
    fn radio(&self, item: &Item) -> Option<Radio> {
        let (frequency, modulation) = (*self.tunings.get(item.mark.tuning())?)?;
        let preset = match modulation {
            HeardWith::Ours(modulation) => modulation.preset(),
            HeardWith::Own(at) => Preset::Custom((*self.own.get(usize::from(at))?)?),
        };
        Some(Radio { frequency, preset, position: item.place().map(Where::in_file) })
    }

    fn report(&self, at: usize, again: Again) -> Option<Report> {
        let item = self.items.get(at)?.as_ref()?;
        Some(match item.slim {
            Slim::Weather(sensor, beside) => {
                Report::Weather(again(sensor, item.bits, item.key, u64::from_le_bytes(beside)))
            }
            Slim::Tire(sensor) => Report::Tire(Tire { sensor, data: item.key }),
            Slim::Page { speed, function, is_cut, is_damaged } => {
                let call = Call { speed, address: item.key as u32, function, is_cut };
                Report::Page(Page { call, text: self.text(at), is_damaged })
            }
            _ => return None,
        })
    }

    /// The text of the page in this place.
    fn text(&self, at: usize) -> Line {
        let mut text = Line::default();
        let letters = self.items.iter().flatten().filter_map(|item| item.letters_of(at)).flatten();
        // It came out of a line, so it fits into one.
        letters.for_each(|letter| _ = text.push(letter));
        text
    }

    /// Writes the text of a page into the free places. What has no more room is left out.
    pub(crate) fn put_text(&mut self, at: u8, text: &str) {
        let at = usize::from(at);
        let Some(page) = self.items.get(at).copied().flatten() else { return };
        let free = self.items.iter_mut().filter(|item| item.is_none());
        for (place, from) in free.zip((0..text.len()).step_by(Item::LETTERS)) {
            // A letter of a page has one byte.
            let part = text.get(from..text.len().min(from + Item::LETTERS)).unwrap_or_default();
            *place = Some(page.text(at, part));
        }
    }

    /// How often it was heard, and zero where there is nothing.
    pub(crate) fn times(&self, at: u8) -> u8 {
        let item = self.items.get(usize::from(at)).copied().flatten();
        item.filter(|item| !item.is_text()).map_or(0, |item| item.times)
    }

    /// Nothing is in this place any more.
    fn free(&mut self, at: usize) {
        self.items[at] = None;
        self.items.iter_mut().for_each(|item| *item = item.filter(|item| item.letters_of(at).is_none()));
    }

    pub(crate) fn is_saved(&self, at: u8) -> bool {
        self.items.get(usize::from(at)).copied().flatten().is_some_and(|item| item.mark.is_saved())
    }

    pub(crate) fn is_of(&self, at: u8, of: Of) -> bool {
        self.items.get(usize::from(at)).copied().flatten().is_some_and(|item| item.mark.is_of(of))
    }

    pub(crate) fn saved(&mut self, at: u8) {
        if let Some(Some(item)) = self.items.get_mut(usize::from(at)) {
            item.mark.0 |= Mark::SAVED;
        }
    }

    /// The card has to know of it.
    pub(crate) fn note(&mut self, at: u8, strength: Strength, is_again: bool) {
        self.set_gone(at.into(), false);
        if let Some(Some(item)) = self.items.get_mut(usize::from(at)) {
            // It is new for as long as the card never had it.
            item.due = Due::heard(strength, !is_again || item.due.is_new());
        }
    }

    pub(crate) fn next_due(&self) -> Option<(u8, Due)> {
        (0..Rows::MOST as u8).map(|at| (at, self.due(at))).find(|(_, due)| *due != Due::NOTHING)
    }

    /// The same without what only another part can bring to the card: what is no code, and with `saves_all` what is new.
    pub(crate) fn next_code_due(&self, saves_all: bool) -> Option<(u8, Due)> {
        let is_one = |at: u8, due: Due| {
            let is_left = saves_all && due.is_new() && !self.is_saved(at);
            due == Due::GONE || due != Due::NOTHING && !is_left && self.code(at.into()).is_some()
        };
        (0..Rows::MOST as u8).map(|at| (at, self.due(at))).find(|(at, due)| is_one(*at, *due))
    }

    fn due(&self, at: u8) -> Due {
        let at = usize::from(at);
        if self.gone.get(at / 8).is_some_and(|gone| gone & 1 << (at % 8) != 0) {
            return Due::GONE;
        }
        self.items.get(at).copied().flatten().map_or(Due::NOTHING, |item| item.due)
    }

    fn set_gone(&mut self, at: usize, is_gone: bool) {
        if let Some(gone) = self.gone.get_mut(at / 8) {
            *gone = *gone & !(1 << (at % 8)) | u8::from(is_gone) << (at % 8);
        }
    }

    pub(crate) fn settled(&mut self, at: u8) {
        self.set_gone(at.into(), false);
        if let Some(Some(item)) = self.items.get_mut(usize::from(at)) {
            item.due = Due::NOTHING;
        }
    }

    /// How strong it was, while the card does not know that yet.
    pub(crate) fn strength(&self, at: u8) -> Option<Strength> {
        self.due(at).strength()
    }

    /// Forgets all that was heard, in its place, because all of it at once is too much for a stack.
    pub(crate) fn empty(&mut self) {
        self.items.fill(None);
        self.makers.fill(None);
        self.tunings.fill(None);
        self.own.fill(None);
        self.bits = BinRaw::EMPTY;
        self.gone.fill(0);
        (self.last, self.is_on_card) = (0, false);
    }

    /// Whether what is heard with this can be held beside the others.
    pub(crate) fn has_room(&self, preset: &Preset) -> bool {
        Modulation::of(preset).is_some() || self.place_of_own(preset.registers()).is_some()
    }

    /// Everything that was heard with the registers in this place.
    fn with_own(&self, own: usize) -> impl Iterator<Item = (usize, &Item)> {
        let is_it = move |item: &Item| match self.tunings.get(item.mark.tuning()) {
            Some(Some((_, HeardWith::Own(at)))) => usize::from(*at) == own,
            _ => false,
        };
        let items = self.items.iter().enumerate().filter_map(|(at, item)| Some((at, item.as_ref()?)));
        items.filter(move |(_, item)| !item.is_text() && is_it(item))
    }

    /// Where these registers are, or can be because nothing was heard with the ones that are there.
    fn place_of_own(&self, registers: &Registers) -> Option<usize> {
        let known = self.own.iter().position(|own| own.as_ref() == Some(registers));
        known.or_else(|| (0..Self::OWN).find(|own| self.with_own(*own).next().is_none()))
    }

    /// Forgets one that is in the way of these registers, and gives its place. They take the place of the ones that nothing
    /// was heard with for the longest time.
    pub(crate) fn make_room(&mut self, preset: &Preset) -> Option<u8> {
        if self.has_room(preset) {
            return None;
        }
        let last = |own: &usize| self.with_own(*own).map(|(_, item)| item.when.0).max();
        let oldest = (0..Self::OWN).min_by_key(last)?;
        let (at, _) = self.with_own(oldest).next()?;
        self.free(at);
        self.set_gone(at, true);
        Some(at as u8)
    }

    /// The modulation of what is heard with this from now on. None where [`Held::make_room`] has to go before it.
    pub fn tune(&mut self, preset: &Preset) -> Option<HeardWith> {
        if let Some(modulation) = Modulation::of(preset) {
            return Some(HeardWith::Ours(modulation));
        }
        let at = self.place_of_own(preset.registers())?;
        self.own[at] = Some(*preset.registers());
        Some(HeardWith::Own(at as u8))
    }

    /// Puts one back where it was in a listening before this one. None for a code are the bits that are in
    /// [`Held::bits`] by then.
    pub(crate) fn restore(&mut self, at: u8, code: Option<&Code>, moment: &Moment, times: u8, is_saved: bool) {
        let Some(tuning) = self.tuning(moment) else { return };
        let mut item = Item { times, ..Item::new(moment, tuning) };
        if let Some(code) = code {
            item = Item { slim: self.slim(code.extra()), ..item.with(code) };
        }
        if let Some(place) = self.items.get_mut(usize::from(at)) {
            *place = Some(item);
        }
        if is_saved {
            self.saved(at);
        }
    }

    /// The same for a report. The text of a page goes in with [`Held::put_text`], once all others have their places again.
    pub(crate) fn restore_report(&mut self, at: u8, report: &Report, moment: &Moment, times: u8, is_saved: bool) {
        let Some(tuning) = self.tuning(moment) else { return };
        if let Some(place) = self.items.get_mut(usize::from(at)) {
            *place = Some(Item { times, ..Item::new(moment, tuning).with_report(report) });
        }
        if is_saved {
            self.saved(at);
        }
    }

    /// The places from the oldest to the newest, once all are back.
    pub(crate) fn in_order(&mut self) -> impl Iterator<Item = u8> + use<> {
        let count = self.items.len();
        let of_all = (0..count).filter_map(|at| Some((self.items[at].filter(|item| !item.is_text())?.when.0, at)));
        let last = of_all.max().map_or(0, |(_, at)| at);
        self.last = last as u8;
        (1..=count).map(move |step| ((last + step) % count) as u8)
    }

    /// What a list says about this one.
    pub(crate) fn heard(&self, codes: &dyn Codes, again: Again, at: u8, strength: Strength) -> Option<Heard> {
        let is_of = if let Some(code) = self.code(at.into()) {
            of_code(codes, &code)
        } else if let Some(report) = self.report(at.into(), again) {
            of_report(&report)
        } else {
            self.of_bits()
        };
        self.says(at.into(), is_of, strength)
    }

    /// The same for who knows what is in this place, with the name that it has in the list.
    fn says(&self, at: usize, (gist, maker): (Gist, Option<Name>), strength: Strength) -> Option<Heard> {
        let item = self.items.get(at)?.as_ref()?;
        let (times, is_saved) = (item.times, item.mark.is_saved());
        Some(Heard { at: at as u8, gist, maker, strength, times, is_saved, is_again: false })
    }

    /// Who made it is known now, or it was found out how it is meant.
    pub fn change(&mut self, at: u8, code: &Code) {
        let slim = self.slim(code.extra());
        if let Some(Some(item)) = self.items.get_mut(usize::from(at)) {
            *item = Item { slim, ..item.with(code) };
        }
    }

    /// The counter of a remote that was sent from here goes on from where it is now, and the card has to know of it.
    pub(crate) fn move_on(&mut self, at: u8, code: &Code) {
        self.change(at, code);
        if let Some(Some(item)) = self.items.get_mut(usize::from(at))
            && item.due == Due::NOTHING
        {
            item.due = Due::CHANGED;
        }
    }

    /// Finds a place for a code, or the one that it has already.
    pub(crate) fn keep(
        &mut self,
        codes: &dyn Codes,
        code: &Code,
        moment: &Moment,
        repeats: Repeats,
        when_full: WhenFull,
    ) -> Outcome {
        let same = (0..Rows::MOST).find(|at| {
            repeats == Repeats::OneRow
                && self.items[*at].is_some_and(|item| item.mark.is_of(moment.of))
                && self.code(*at).is_some_and(|other| is_same_remote(codes, &other, code))
        });
        let before = same.and_then(|at| self.items[at]);
        let (place, gone) = match same {
            Some(_) => (same, None),
            None => self.place(when_full, moment.of),
        };
        let Some((at, tuning)) = place.zip(self.tuning(moment)) else { return Outcome::full(gone) };
        let slim = self.slim(code.extra());
        self.items[at] = Some(Item { slim, ..Item::new(moment, tuning).with(code) }.after(before));
        self.last = at as u8;
        let heard = self.says(at, of_code(codes, code), moment.strength);
        Outcome { gone: [gone, None], heard: heard.map(|heard| Heard { is_again: same.is_some(), ..heard }) }
    }

    /// Where the sensor that said this has its place, or the same page.
    fn place_of(&self, again: Again, report: &Report, repeats: Repeats, of: Of) -> Option<usize> {
        (0..Rows::MOST).find(|at| {
            self.items[*at].is_some_and(|item| item.mark.is_of(of))
                && self.report(*at, again).is_some_and(|other| report.is_from_same(&other, repeats))
        })
    }

    /// Whether there are enough places for a page and its text. Any other thing takes only one.
    fn has_room_for(&self, report: &Report) -> bool {
        let Report::Page(page) = report else { return true };
        let free = self.items.iter().filter(|item| item.is_none()).count();
        free > page.text.as_str().len().div_ceil(Item::LETTERS)
    }

    /// Makes room for the text of this one. Gives the place of the oldest thing in the list when that had to go, and there
    /// may be another one to go then.
    pub(crate) fn make_room_for(&mut self, again: Again, report: &Report, repeats: Repeats, of: Of) -> Option<u8> {
        if self.has_room_for(report) || self.place_of(again, report, repeats, of).is_some() {
            return None;
        }
        let oldest = self.oldest(of)?;
        self.free(oldest);
        self.set_gone(oldest, true);
        Some(oldest as u8)
    }

    /// The one that goes when there is no more room. One that is saved is not lost, so those go first.
    fn oldest(&self, of: Of) -> Option<usize> {
        let (count, last) = (self.items.len(), usize::from(self.last));
        let find = |is_it: fn(Item) -> bool| {
            let is_it =
                |at: &usize| self.items[*at].is_some_and(|item| item.mark.is_of(of) && !item.is_text() && is_it(item));
            (1..=count).map(|step| (last + step) % count).find(is_it)
        };
        find(|item| item.mark.is_saved()).or_else(|| find(|_| true))
    }

    /// What the next signal of this listening may take away that nobody saved.
    pub(crate) fn goes_next(&self, how: &Listening) -> Option<Goes> {
        let all = || self.items.iter().flatten().filter(|item| item.mark.is_of(Of::Air) && !item.is_text());
        let has_pages = all().any(|item| matches!(item.slim, Slim::Page { .. }));
        // The text of a page takes places too.
        let places = if has_pages { 1 + (4 * LONGEST).div_ceil(Item::LETTERS) } else { 1 };
        let free = self.items.iter().filter(|item| item.is_none()).count();
        let is_saved = |item: &&Item| item.mark.is_saved();
        let is_short = free + all().filter(is_saved).count() < places;
        if how.when_full == WhenFull::RemoveOld && is_short && !all().all(|item| item.mark.is_saved()) {
            return Some(Goes::Oldest);
        }
        let has_unknown = all().any(|item| item.is_bits() && !item.mark.is_saved());
        (how.finds_unknown && has_unknown).then_some(Goes::Unknown)
    }

    /// The person does not want this one any more.
    pub(crate) fn remove(&mut self, at: u8) {
        if self.items.get(usize::from(at)).copied().flatten().is_some_and(|item| !item.is_text()) {
            self.free(at.into());
            self.set_gone(at.into(), true);
        }
    }

    /// The same as [`Held::keep`], for a report. What a sensor says takes the place of what it said before.
    pub(crate) fn keep_report(
        &mut self,
        again: Again,
        report: Report,
        moment: &Moment,
        repeats: Repeats,
        when_full: WhenFull,
    ) -> Outcome {
        let same = self.place_of(again, &report, repeats, moment.of);
        let before = same.and_then(|at| self.items[at]);
        let report = match same.and_then(|at| self.report(at, again)) {
            Some(earlier) => report.after(&earlier),
            None => report,
        };
        let (place, gone) = match same {
            None if !self.has_room_for(&report) => (None, None),
            None => self.place(when_full, moment.of),
            same => (same, None),
        };
        let Some((at, tuning)) = place.zip(self.tuning(moment)) else { return Outcome::full(gone) };
        let mut item = Item::new(moment, tuning).with_report(&report).after(before);
        if before.is_some_and(|before| (before.key, before.slim) != (item.key, item.slim)) {
            // The file has what it said then.
            item.mark.0 &= !Mark::SAVED;
        }
        self.items[at] = Some(item);
        self.last = at as u8;
        if let (Report::Page(page), None) = (&report, same) {
            self.put_text(at as u8, page.text.as_str());
        }
        let heard = self.says(at, of_report(&report), moment.strength);
        Outcome { gone: [gone, None], heard: heard.map(|heard| Heard { is_again: same.is_some(), ..heard }) }
    }

    /// The bits that a [`BinRawFinder`](oxiflipper_ports::codes::BinRawFinder) finds go here. Those of the one before are gone
    /// with that, so tell [`Held::keep_bits`] in any case.
    pub const fn bits(&mut self) -> &mut BinRaw {
        &mut self.bits
    }

    /// There are new bits, in the place of those before.
    pub(crate) fn keep_bits(&mut self, moment: &Moment, when_full: WhenFull) -> Outcome {
        let before = self.items.iter().position(|item| item.is_some_and(|item| item.is_bits()));
        if let Some(before) = before {
            self.items[before] = None;
            self.set_gone(before, true);
        }
        let before = before.map(|before| before as u8);
        let (place, gone) = self.place(when_full, moment.of);
        let Some((at, tuning)) = place.zip(self.tuning(moment)) else {
            return Outcome { gone: [before, gone], heard: None };
        };
        self.items[at] = Some(Item::new(moment, tuning));
        self.last = at as u8;
        Outcome { gone: [before, gone], heard: self.says(at, self.of_bits(), moment.strength) }
    }

    /// Makes one of this one and the next that is the same remote, and gives the place that is free now. What is left has
    /// the last code of the two, where the older one was.
    pub(crate) fn join(&mut self, codes: &dyn Codes, at: u8) -> Option<u8> {
        let into = usize::from(at);
        let (item, code) = ((*self.items.get(into)?)?, self.code(into)?);
        let is_it = |other: &usize| {
            *other != into
                && self.items[*other].is_some_and(|other| other.mark.list() == item.mark.list())
                && self.code(*other).is_some_and(|other| is_same_remote(codes, &other, &code))
        };
        let gone = (0..self.items.len()).find(is_it)?;
        let other = self.items[gone].take()?;
        self.set_gone(gone, true);
        let (old, new) = if other.when.0 < item.when.0 { (other, item) } else { (item, other) };
        let joined = new.after(Some(old));
        self.items[into] = Some(Item { times: old.times.saturating_add(new.times), due: item.due, ..joined });
        if usize::from(self.last) == gone {
            self.last = at;
        }
        Some(gone as u8)
    }

    /// Another list of what is heard begins. What the card still has of this one goes with its file.
    pub(crate) fn begin_list(&mut self) {
        self.forget(Of::Air);
        self.gone.fill(0);
        self.is_on_card = false;
    }

    /// Another list of this kind begins.
    pub(crate) fn forget(&mut self, of: Of) {
        self.items.iter_mut().for_each(|item| *item = item.filter(|item| !item.mark.is_of(of)));
    }

    /// The next free place, or that of the oldest one in the same list.
    fn place(&mut self, when_full: WhenFull, of: Of) -> (Option<usize>, Option<u8>) {
        let (count, last) = (self.items.len(), usize::from(self.last));
        let mut places = (1..=count).map(|step| (last + step) % count);
        if let Some(free) = places.find(|at| self.items[*at].is_none()) {
            return (Some(free), None);
        }
        let oldest = self.oldest(of).filter(|_| when_full == WhenFull::RemoveOld);
        if let Some(oldest) = oldest {
            self.free(oldest);
        }
        (oldest, oldest.map(|oldest| oldest as u8))
    }

    fn code(&self, at: usize) -> Option<Code> {
        let item = self.items.get(at)?.as_ref()?;
        Some(Code::new(item.protocol?, item.bits.into(), item.key)?.with(self.extra(item.slim)))
    }

    fn of_bits(&self) -> (Gist, Option<Name>) {
        let bytes = self.bits.blocks().next().map_or(&[][..], |(_, bytes)| bytes);
        (Gist::Unknown { tail: bytes.iter().take(2).fold(0, |tail, byte| tail << 8 | u16::from(*byte)) }, None)
    }

    fn tuning(&mut self, moment: &Moment) -> Option<u8> {
        let tuning = Some((moment.frequency, moment.modulation));
        let is_used = |at: usize, items: &[Option<Item>]| items.iter().flatten().any(|item| item.mark.tuning() == at);
        let known = self.tunings.iter().position(|other| *other == tuning);
        let at = known.or_else(|| (0..Self::TUNINGS).find(|at| !is_used(*at, &self.items)))?;
        self.tunings[at] = tuning;
        Some(at as u8)
    }

    fn slim(&mut self, extra: &Extra) -> Slim {
        match *extra {
            Extra::None => Slim::None,
            Extra::Pace(Pace { pulse, guard }) => Slim::Pace(pulse.to_le_bytes(), guard),
            Extra::Maker(Maker { name, seed }) => {
                let place = |name| self.makers.iter().position(|other| other.is_none_or(|other| other == name));
                let at = name.and_then(|name| place(name).map(|at| (at, name)));
                if let Some((at, name)) = at {
                    self.makers[at] = Some(name);
                }
                // Without room for the name, it is looked for again when somebody wants to know.
                Slim::Maker(at.map(|(at, _)| at as u8), seed.map(u32::to_le_bytes))
            }
            Extra::Seed(seed) => Slim::Seed(seed.map(u32::to_le_bytes)),
            Extra::Checksum(checksum) => Slim::Checksum(checksum),
            Extra::More(more) => Slim::More(more.to_le_bytes()),
            Extra::FirstHalf(half) => Slim::FirstHalf(half.to_le_bytes()),
            Extra::Rest(rest) => Slim::Rest(rest.to_le_bytes()),
            Extra::Held(held) => Slim::Held(held.to_le_bytes()),
            Extra::Long(long) => Slim::Long(long),
        }
    }

    fn extra(&self, slim: Slim) -> Extra {
        match slim {
            Slim::None => Extra::None,
            Slim::Pace(pulse, guard) => Extra::Pace(Pace { pulse: u32::from_le_bytes(pulse), guard }),
            Slim::Maker(at, seed) => {
                let name = at.and_then(|at| self.makers.get(usize::from(at)).copied().flatten());
                Extra::Maker(Maker { name, seed: seed.map(u32::from_le_bytes) })
            }
            Slim::Seed(seed) => Extra::Seed(seed.map(u32::from_le_bytes)),
            Slim::Checksum(checksum) => Extra::Checksum(checksum),
            Slim::More(more) => Extra::More(u32::from_le_bytes(more)),
            Slim::FirstHalf(half) => Extra::FirstHalf(u64::from_le_bytes(half)),
            Slim::Rest(rest) => Extra::Rest(u64::from_le_bytes(rest)),
            Slim::Held(held) => Extra::Held(u32::from_le_bytes(held)),
            Slim::Long(long) => Extra::Long(long),
            // A code has none of these.
            Slim::Weather(..) | Slim::Tire(_) | Slim::Page { .. } | Slim::Text(_) => Extra::None,
        }
    }
}

/// The part of a rolling code that stays, and its button.
fn serial(codes: &dyn Codes, code: &Code) -> Option<(u64, u8)> {
    let remote = codes.remote(code, &Secret::None).filter(|_| code.protocol().is_rolling())?;
    Some((remote.serial, remote.button))
}

/// What a list says of a remote, and who made it.
fn of_code(codes: &dyn Codes, code: &Code) -> (Gist, Option<Name>) {
    let gist = Gist::Remote { protocol: code.protocol(), tail: tail(codes, code) };
    (gist, code.maker().name.filter(|name| *name != Name::UNKNOWN))
}

/// The same of a report. A page has the start of its text in the place of a maker.
fn of_report(report: &Report) -> (Gist, Option<Name>) {
    let text = if let Report::Page(page) = report { page.text.as_str().trim_ascii_start() } else { "" };
    let start = text[..text.floor_char_boundary(Name::LONGEST)].trim_ascii_end();
    (report.gist(), Name::new(start).filter(|_| !start.is_empty()))
}

/// The end of what tells it from the others of its kind.
fn tail(codes: &dyn Codes, code: &Code) -> u16 {
    serial(codes, code).map_or(code.key(), |(serial, _)| serial) as u16
}

/// A rolling code is another one with each press, and still the same remote.
pub(crate) fn is_same_remote(codes: &dyn Codes, one: &Code, other: &Code) -> bool {
    let is_alike = || {
        let (serial, its_serial) = (serial(codes, one), serial(codes, other));
        one.protocol() == other.protocol() && serial.is_some() && serial == its_serial
    };
    codes.is_same(one, other) || is_alike()
}

/// Some remotes also count how often they said it, so no two of their codes are the same.
pub(crate) fn is_same_press(codes: &dyn Codes, one: &Code, other: &Code) -> bool {
    let counted = |code: &Code| codes.remote(code, &Secret::None).filter(|remote| remote.counter.is_some());
    codes.is_same(one, other)
        || one.protocol() == other.protocol() && counted(one).is_some() && counted(one) == counted(other)
}

/// Says each press once, of what the codes hear. They listen for this and for nothing else until it is over.
pub struct Hearing {
    debounce: Debounce,
    /// The last codes, and when each came again, in milliseconds.
    recent: [Option<(Code, u64)>; Hearing::RECENT],
    next: usize,
}

impl Hearing {
    /// So that two remotes at once do not fill the list by turns.
    const RECENT: usize = 8;
    /// In milliseconds. A remote that is held says the same again in less (Read, `subghz_history.c`).
    pub(crate) const HELD: u64 = 600;

    pub fn new(codes: &mut dyn Codes, selection: Selection) -> Self {
        codes.listen(selection);
        Self { debounce: Debounce::default(), recent: [None; Self::RECENT], next: 0 }
    }

    pub fn hear(&mut self, codes: &mut dyn Codes, pulse: Pulse, now: u64) -> Option<Code> {
        let pulse = self.debounce.feed(pulse)?;
        let code = codes.hear(pulse)?;
        self.is_new(codes, &code, now).then_some(code)
    }

    /// Nothing came for [`SILENCE`](oxiflipper_ports::codes::SILENCE).
    pub fn silence(&mut self, codes: &mut dyn Codes, now: u64) -> Option<Code> {
        let last = self.debounce.silence().and_then(|pulse| codes.hear(pulse));
        let code = last.or(codes.silence())?;
        self.is_new(codes, &code, now).then_some(code)
    }

    /// Some of it was lost, or the radio is somewhere else now.
    pub fn reset(&mut self, codes: &mut dyn Codes) {
        self.debounce = Debounce::default();
        codes.reset();
    }

    fn is_new(&mut self, codes: &dyn Codes, code: &Code, now: u64) -> bool {
        let known = self.recent.iter_mut().flatten().find(|(other, _)| is_same_press(codes, other, code));
        if let Some((_, last)) = known {
            let is_held = now.saturating_sub(*last) < Self::HELD;
            *last = now;
            return !is_held;
        }
        self.recent[self.next] = Some((*code, now));
        self.next = (self.next + 1) % Self::RECENT;
        true
    }
}
