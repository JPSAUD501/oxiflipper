// SPDX-License-Identifier: GPL-3.0-only

//! The lists of the app: which rows each one has, how a row looks, and what the keys do on it.

use core::fmt;

use oxiflipper_design::{Action, Detail, Icon, Key, Label, Line, Name, Row, Touch, leap, step};
use oxiflipper_kit::{Ask, Both, Bytes, Change, Language, Over, With};

use crate::{
    Doubt, FlizzerTracker, Notice, Place, Wish, effects, file,
    grid::{Field, note_signs},
    param::{Group, Param, Shown},
    player::Plays,
    song::{
        HIGHEST, INSTRUMENT_LETTERS, Instrument, MOST_INSTRUMENTS, MOST_POSITIONS, MOST_ROWS, Note, PROGRAM,
        SONG_LETTERS, Step, program,
    },
    words::{WORDS, Words},
};

/// One row of any of the lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Play,
    Patterns,
    Order,
    Instruments,
    Song,
    OpenSong,
    Save,
    SaveAs,
    New,
    Example,
    Help,

    Release,
    Cut,
    Clear,
    CellEffect,
    CopyPattern,
    CutPattern,
    Paste,
    ClearPattern,

    /// By its place among [`effects::all`].
    Effect(u8),

    Position(u16),
    Channel(u8),
    Edit,
    PlayHere,
    Repeat,
    Remove,
    LoopStart,
    LoopEnd,
    NoLoop,

    Instrument(u8),
    NewInstrument,
    Hear,
    InstrumentName,
    Group(Group),
    OpenInstrument,
    SaveInstrument,

    Param(Param),
    Step(u8),
    StepEffect,
    StepValue,
    Together,
    ClearStep,

    SongName,
    Speed,
    Rate,
    Rows,
    Volume,
    Room,
}

const HOME: &[Item] = &[
    Item::Play,
    Item::Patterns,
    Item::Order,
    Item::Instruments,
    Item::Song,
    Item::OpenSong,
    Item::Save,
    Item::SaveAs,
    Item::New,
    Item::Example,
    Item::Help,
];
const CELL: &[Item] = &[
    Item::Release,
    Item::Cut,
    Item::Clear,
    Item::CellEffect,
    Item::CopyPattern,
    Item::CutPattern,
    Item::Paste,
    Item::ClearPattern,
];
const POSITION: &[Item] = &[
    Item::Channel(0),
    Item::Channel(1),
    Item::Channel(2),
    Item::Channel(3),
    Item::Edit,
    Item::PlayHere,
    Item::Repeat,
    Item::Remove,
    Item::LoopStart,
    Item::LoopEnd,
    Item::NoLoop,
];
const INSTRUMENT: &[Item] = &[
    Item::Hear,
    Item::InstrumentName,
    Item::Group(Group::Wave),
    Item::Group(Group::Envelope),
    Item::Group(Group::Pitch),
    Item::Group(Group::Filter),
    Item::Group(Group::Mixing),
    Item::Group(Group::Vibrato),
    Item::Group(Group::Pulse),
    Item::Group(Group::Program),
    Item::OpenInstrument,
    Item::SaveInstrument,
];
const STEP: &[Item] = &[Item::Hear, Item::StepEffect, Item::StepValue, Item::Together, Item::ClearStep];
const SONG: &[Item] = &[Item::SongName, Item::Speed, Item::Rate, Item::Rows, Item::Volume, Item::Room];

const fn params(group: Group) -> &'static [Item] {
    match group {
        Group::Wave => &[
            Item::Hear,
            Item::Param(Param::Noise),
            Item::Param(Param::Pulse),
            Item::Param(Param::Triangle),
            Item::Param(Param::Saw),
            Item::Param(Param::Metal),
            Item::Param(Param::Sine),
            Item::Param(Param::StartsAnew),
        ],
        Group::Envelope => &[
            Item::Hear,
            Item::Param(Param::Attack),
            Item::Param(Param::Decay),
            Item::Param(Param::Sustain),
            Item::Param(Param::Release),
            Item::Param(Param::Volume),
        ],
        Group::Pitch => &[
            Item::Hear,
            Item::Param(Param::Base),
            Item::Param(Param::Finetune),
            Item::Param(Param::Slide),
            Item::Param(Param::PressesOnSlide),
        ],
        Group::Filter => &[
            Item::Hear,
            Item::Param(Param::Filters),
            Item::Param(Param::Mix),
            Item::Param(Param::Cutoff),
            Item::Param(Param::Resonance),
            Item::Param(Param::SetsFilter),
        ],
        Group::Mixing => &[
            Item::Hear,
            Item::Param(Param::Rings),
            Item::Param(Param::RingSource),
            Item::Param(Param::Syncs),
            Item::Param(Param::SyncSource),
        ],
        Group::Vibrato => &[
            Item::Hear,
            Item::Param(Param::Vibrates),
            Item::Param(Param::VibratoSpeed),
            Item::Param(Param::VibratoDepth),
            Item::Param(Param::VibratoDelay),
        ],
        Group::Pulse => &[
            Item::Hear,
            Item::Param(Param::Width),
            Item::Param(Param::SetsWidth),
            Item::Param(Param::Sways),
            Item::Param(Param::SwaySpeed),
            Item::Param(Param::SwayDepth),
            Item::Param(Param::SwayDelay),
        ],
        Group::Program => &[
            Item::Hear,
            Item::Param(Param::Period),
            Item::Param(Param::KeepsProgram),
            Item::Step(0),
            Item::Step(1),
            Item::Step(2),
            Item::Step(3),
            Item::Step(4),
            Item::Step(5),
            Item::Step(6),
            Item::Step(7),
            Item::Step(8),
            Item::Step(9),
            Item::Step(10),
            Item::Step(11),
            Item::Step(12),
            Item::Step(13),
            Item::Step(14),
            Item::Step(15),
        ],
    }
}

/// What OK does on a row.
enum Kind {
    /// What the row says.
    Does,
    Opens,
    /// The same, for what has a name that a person gave it, or a file.
    OpensOwn,
    Changes,
    Chooses,
    Reads,
    /// At once, and for as long as the key is down.
    Hears,
    /// Nothing.
    Tells,
}

/// How far a value goes with a press of Left or Right, and with one that stays down.
const ONE: i32 = 1;
const MANY: i32 = 5;

pub fn line(text: fmt::Arguments<'_>) -> Line {
    Line::from_format(text)
}

pub fn number(value: u32) -> Line {
    line(format_args!("{value}"))
}

pub fn signs(signs: &[u8]) -> Line {
    let mut line = Line::default();
    signs.iter().for_each(|sign| {
        line.push(char::from(*sign));
    });
    line
}

pub fn hex(value: u8) -> Line {
    signs(&[effects::digit(value >> 4), effects::digit(value & 0xf)])
}

fn turned(value: u8, by: i32, least: i32) -> u8 {
    (i32::from(value) + by).min(0xff).max(least) as u8
}

/// Whether two steps of a program can be done at once: neither is for where it goes on, but for the end of a loop.
fn can_be_together(program: &[u16; PROGRAM], at: usize) -> bool {
    let kind = |at: usize| program.get(at).map(|step| step & 0x7f00);
    kind(at).is_some_and(|kind| kind < program::LOOP)
        && kind(at + 1).is_some_and(|kind| kind < program::LOOP || kind == program::LOOP_END)
}

impl FlizzerTracker {
    /// Those of a list that is not made of what is in the song.
    fn fixed(&self) -> impl Iterator<Item = Item> {
        let items = match self.place {
            Place::Home => HOME,
            Place::Cell => CELL,
            Place::Position => POSITION,
            Place::Instrument => INSTRUMENT,
            Place::Group => params(self.group),
            Place::Step => STEP,
            Place::Song => SONG,
            Place::Grid | Place::CellEffect | Place::StepEffect | Place::Order | Place::Instruments | Place::Help => {
                &[]
            }
        };
        items.iter().copied().filter(|item| self.is_there(*item))
    }

    /// What cannot be done now has no row.
    fn is_there(&self, item: Item) -> bool {
        let step = self.program_step();
        match item {
            Item::SaveAs => self.file.is_some(),
            Item::Release | Item::Cut => self.cursor.field().is_note(),
            Item::Paste => self.clipboard.is_some_and(|copied| copied.pattern != self.pattern()),
            Item::ClearPattern | Item::CopyPattern | Item::CutPattern => !self.song.is_empty(self.pattern()),
            Item::Remove => self.song.positions() > 1,
            Item::NoLoop => self.song.has_loop(),
            Item::StepValue => effects::most(step).is_some(),
            Item::Together => {
                step & program::TOGETHER != 0
                    || self.shown_instrument().is_some_and(|own| can_be_together(&own.program, self.step))
            }
            Item::ClearStep => step != program::NOTHING,
            _ => true,
        }
    }

    pub fn count(&self) -> usize {
        match self.place {
            Place::Order => self.song.positions().into(),
            Place::Instruments => self.song.instruments().len() + 1,
            Place::CellEffect => effects::all(false).len(),
            Place::StepEffect => effects::all(true).len(),
            _ => self.fixed().count(),
        }
    }

    pub fn item(&self, at: usize) -> Option<Item> {
        match self.place {
            Place::Order => Some(Item::Position(at as u16)),
            Place::Instruments if at < self.song.instruments().len() => Some(Item::Instrument(at as u8)),
            Place::Instruments => Some(Item::NewInstrument),
            Place::CellEffect | Place::StepEffect => Some(Item::Effect(at as u8)),
            _ => self.fixed().nth(at),
        }
    }

    pub fn shown_instrument(&self) -> Option<&Instrument> {
        self.song.instrument(self.instrument)
    }

    fn change_instrument(&mut self, change: impl FnOnce(&mut Instrument)) -> Change {
        if let Some(instrument) = self.song.instrument_mut(self.instrument) {
            change(instrument);
            self.changed();
        }
        Change::Moved
    }

    /// The step of the program that is on the screen.
    pub fn program_step(&self) -> u16 {
        self.shown_instrument().map_or(program::NOTHING, |own| own.program[self.step.min(PROGRAM - 1)])
    }

    fn set_program_step(&mut self, step: u16) -> Change {
        let at = self.step.min(PROGRAM - 1);
        self.change_instrument(|own| {
            own.program[at] = step;
            if step & program::TOGETHER != 0 && !can_be_together(&own.program, at) {
                own.program[at] &= !program::TOGETHER;
            }
        })
    }

    pub fn set_step_value(&mut self, value: u8) -> Change {
        let step = self.program_step();
        let most = effects::most(step).unwrap_or(0);
        self.set_program_step(effects::with_value(step, value.min(most)))
    }

    /// Which effect the list is about.
    pub fn chosen_effect(&self) -> Option<usize> {
        let is_program = matches!(self.place, Place::StepEffect | Place::Step | Place::Group);
        effects::find(if is_program { self.program_step() } else { self.cell().command() })
    }

    /// Up to the last pattern, and one more when that one is in use.
    pub fn set_channel(&mut self, channel: usize, pattern: i32) -> Change {
        let position = self.position();
        let mut patterns = self.song.at(position);
        let pattern = if pattern >= i32::from(self.song.patterns()) {
            match self.song.add_pattern() {
                Some(new) => new,
                None if self.song.is_empty(self.song.patterns() - 1) => self.song.patterns() - 1,
                None => return self.tell(Notice::NoRoom),
            }
        } else {
            pattern.max(0) as u8
        };
        patterns[channel] = pattern;
        self.song.set_at(position, patterns);
        self.changed();
        Change::Moved
    }

    pub fn set_rows(&mut self, rows: u16) -> Change {
        if self.song.loses_with(rows) {
            return self.ask(Doubt::Rows(rows));
        }
        self.cut_rows(rows)
    }

    pub fn cut_rows(&mut self, rows: u16) -> Change {
        if !self.song.set_rows(rows) {
            return self.tell(Notice::NoRoom);
        }
        self.player.row = self.player.row.min(self.song.rows() - 1);
        self.changed();
        Change::Moved
    }

    fn set_loop(&mut self, start: u16, end: u16) -> Change {
        let (start, end) = (start.min(end) as u8, start.max(end) as u8);
        if end == 0 {
            // It is what a file says when there is none.
            return self.tell(Notice::LoopTooShort);
        }
        (self.song.loop_start, self.song.loop_end) = (start, end);
        self.changed();
        Change::Moved
    }

    pub fn touch_list(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let (selected, count) = (self.selected(), self.count());
        let Some(item) = self.item(selected) else { return Change::Stay };
        if touch == Touch::Release(Key::Ok) {
            self.player.lift();
            return Change::Stay;
        }
        if is_ok {
            return self.do_item(item, with);
        }
        let by = match touch {
            Touch::Press(Key::Left) => Some(-ONE),
            Touch::Press(Key::Right) => Some(ONE),
            Touch::Repeat(Key::Left) => Some(-MANY),
            Touch::Repeat(Key::Right) => Some(MANY),
            _ => None,
        };
        if let Some(change) = by.and_then(|by| self.turn_item(item, by)) {
            return change;
        }
        let is_long = matches!(self.place, Place::Order | Place::Instruments | Place::CellEffect | Place::StepEffect);
        let selected = if is_long { leap(selected, count, touch) } else { step(selected, count, touch) };
        self.select(selected);
        Change::Moved
    }

    /// Left and Right, on a row that they change.
    fn turn_item(&mut self, item: Item, by: i32) -> Option<Change> {
        let is_held = by.abs() == MANY;
        match item {
            Item::Hear => self.hears = turned(self.hears, by.signum(), 0).min(HIGHEST),
            Item::Channel(channel) => {
                let pattern = self.song.at(self.position())[usize::from(channel)];
                // A new one is made once, and not again and again.
                let last = i32::from(self.song.patterns()) - 1;
                let next = i32::from(pattern) + by.signum();
                return Some(self.set_channel(channel.into(), if is_held { next.min(last) } else { next }));
            }
            Item::Param(param) => {
                let is_too_fast = is_held && self.shown_instrument().is_some_and(|own| param.has_few(own));
                if !is_too_fast {
                    self.change_instrument(|own| param.turn(own, by));
                }
            }
            Item::StepValue => {
                let value = turned(effects::value(self.program_step()), by, 0);
                self.set_step_value(value);
            }
            Item::Together if !is_held => {
                self.set_program_step(self.program_step() ^ program::TOGETHER);
            }
            Item::Speed => (self.song.speed, _) = (turned(self.song.speed, by, 2), self.changed()),
            Item::Rate => (self.song.rate, _) = (turned(self.song.rate, by, 2), self.changed()),
            Item::Rows => {
                let rows = (i32::from(self.song.rows()) + by).clamp(1, MOST_ROWS.into()) as u16;
                return Some(self.set_rows(rows));
            }
            Item::Volume => self.player.master = turned(self.player.master, by, 1),
            _ => return None,
        }
        Some(Change::Moved)
    }

    /// OK.
    fn do_item(&mut self, item: Item, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match item {
            Item::Play => {
                (self.player.position, self.player.row) = (0, 0);
                self.open_grid(Place::Home);
                self.play(with);
                Change::Opened
            }
            Item::Patterns => self.open_grid(Place::Home),
            Item::Order => self.open(Place::Order, self.player.position.into()),
            Item::Instruments => self.open(Place::Instruments, self.instrument.into()),
            Item::Song => self.open(Place::Song, 0),
            Item::OpenSong => {
                self.wish(Wish::OpenSong, Ask::File { title: words.song, ends: file::SONG, empty: words.no_songs })
            }
            Item::Save => match self.file.clone() {
                Some(file) => self.save_song(file, Over::Itself, with),
                None => self.ask_song_name(words, with),
            },
            Item::SaveAs => self.ask_song_name(words, with),
            Item::New => self.replace_song(Doubt::New, with),
            Item::Example => self.replace_song(Doubt::Example, with),
            Item::Help => {
                let file = Both { english: "/assets/help.en.txt", portuguese: "/assets/help.pt.txt" };
                match self.help.read(file.of(with.language), with.files) {
                    Ok(()) => self.open(Place::Help, 0),
                    Err(trouble) => self.tell(Notice::File(trouble.into())),
                }
            }

            Item::Release | Item::Cut => {
                let mut step = self.cell();
                step.set_note(if item == Item::Cut { Note::Cut } else { Note::Release });
                self.set_cell_and_close(step)
            }
            Item::Clear => {
                let mut step = self.cell();
                match self.cursor.field() {
                    Field::Note | Field::Octave => {
                        step.set_note(Note::Nothing);
                        step.set_instrument(None);
                    }
                    Field::Instrument => step.set_instrument(None),
                    Field::Volume => step.set_volume(None),
                    Field::Effect | Field::High | Field::Low => step.set_command(0),
                }
                self.set_cell_and_close(step)
            }
            Item::CellEffect => self.open(Place::CellEffect, self.chosen_effect().unwrap_or(0)),
            Item::CopyPattern => self.copy(false),
            Item::CutPattern => self.copy(true),
            Item::Paste if self.song.is_empty(self.pattern()) => self.paste(),
            Item::Paste => self.ask(Doubt::Paste),
            Item::ClearPattern => self.ask(Doubt::Clear),

            Item::Effect(at) if self.place == Place::CellEffect => {
                self.cursor.select_effect();
                let mut step = self.cell();
                step.set_command(effects::with_effect(step.command(), at.into()));
                self.set_cell_and_close(step)
            }
            Item::Effect(at) => {
                self.set_program_step(effects::with_effect(self.program_step(), at.into()));
                // What comes next is its value.
                self.open(Place::Step, 0);
                self.select_item(Item::StepValue);
                Change::Returned
            }

            Item::Position(_) => self.open(Place::Position, 0),
            Item::Channel(channel) => {
                let pattern = self.song.at(self.position())[usize::from(channel)];
                let most = self.song.patterns().into();
                let ask = Ask::Number { title: words.pattern, least: 0, most, number: pattern.into(), unit: "" };
                self.wish(Wish::Channel(channel.into()), ask)
            }
            Item::Edit => {
                (self.player.position, self.player.row) = (self.position(), 0);
                self.open_grid(Place::Position)
            }
            Item::PlayHere => {
                (self.player.position, self.player.row) = (self.position(), 0);
                self.open_grid(Place::Position);
                self.play(with);
                Change::Opened
            }
            Item::Repeat => {
                if !self.song.repeat_position(self.position()) {
                    return self.tell(Notice::OrderFull);
                }
                self.changed();
                (self.place, _) = (Place::Order, self.move_position(1));
                Change::Returned
            }
            Item::Remove => {
                self.song.remove_position(self.position());
                self.changed();
                (self.place, _) = (Place::Order, self.move_position(0));
                Change::Returned
            }
            Item::LoopStart => {
                let end = if self.song.has_loop() { self.song.loop_end.into() } else { self.song.positions() - 1 };
                self.set_loop(self.position(), end.max(self.position()))
            }
            Item::LoopEnd => self.set_loop(u16::from(self.song.loop_start).min(self.position()), self.position()),
            Item::NoLoop => {
                (self.song.loop_start, self.song.loop_end) = (0, 0);
                self.changed();
                Change::Moved
            }

            Item::Instrument(number) => self.open_instrument(number),
            Item::NewInstrument => {
                let last = self.song.instruments().len() as u8 - 1;
                match self.song.add_instrument() {
                    Some(new) => {
                        self.changed();
                        self.open_instrument(new)
                    }
                    None if self.song.instrument(last) == Some(&Instrument::NEW) => self.open_instrument(last),
                    None => self.tell(Notice::InstrumentsFull),
                }
            }
            Item::Hear => {
                if with.sound.stream(oxiflipper_synth::RATE) {
                    self.player.press(self.instrument, self.hears, &self.song);
                }
                Change::Progress
            }
            Item::InstrumentName => {
                let text = line(format_args!("{}", self.shown_instrument().map_or("", Instrument::name)));
                self.wish(Wish::InstrumentName, Ask::Text { title: words.name, longest: INSTRUMENT_LETTERS, text })
            }
            Item::Group(group) => {
                self.group = group;
                self.open(Place::Group, 0)
            }
            Item::OpenInstrument => {
                let (title, empty) = (words.instrument, words.no_instruments);
                self.wish(Wish::OpenInstrument, Ask::File { title, ends: file::INSTRUMENT, empty })
            }
            Item::SaveInstrument => {
                let name = match self.shown_instrument().map_or("", Instrument::name) {
                    "" => with.new_name(words.instrument),
                    name => line(format_args!("{name}")),
                };
                let own = Some(line(format_args!("{}", file::INSTRUMENTS)));
                let ask = Ask::Name { title: words.name, ends: file::INSTRUMENT, name, own };
                self.wish(Wish::SaveInstrument, ask)
            }

            Item::Param(param) => match self.shown_instrument().and_then(|own| param.number(own)) {
                Some(number) => self.ask_hex(Wish::Param(param), param.name(with.language), number),
                None => self.turn_item(item, ONE).unwrap_or(Change::Stay),
            },
            Item::Step(step) => {
                self.step = step.into();
                self.open(Place::Step, 1)
            }
            Item::StepEffect => self.open(Place::StepEffect, self.chosen_effect().unwrap_or(0)),
            Item::StepValue => self.ask_hex(Wish::StepValue, words.value, effects::value(self.program_step())),
            Item::Together => self.set_program_step(self.program_step() ^ program::TOGETHER),
            Item::ClearStep => {
                self.set_program_step(program::NOTHING);
                self.place = Place::Group;
                Change::Returned
            }

            Item::SongName => {
                let text = line(format_args!("{}", self.song.name()));
                self.wish(Wish::SongName, Ask::Text { title: words.name, longest: SONG_LETTERS, text })
            }
            Item::Speed => self.ask_number(Wish::Speed, words.speed, 2, 0xff, self.song.speed.into()),
            Item::Rate => self.ask_number(Wish::Rate, words.rate, 2, 0xff, self.song.rate.into()),
            Item::Rows => self.ask_number(Wish::Rows, words.rows, 1, MOST_ROWS.into(), self.song.rows().into()),
            Item::Volume => self.ask_number(Wish::Volume, words.volume, 1, 0xff, self.player.master.into()),
            Item::Room => Change::Stay,
        }
    }

    fn select_item(&mut self, item: Item) {
        let at = self.fixed().position(|other| other == item);
        self.select(at.unwrap_or(1));
    }

    fn move_position(&mut self, by: u16) {
        let at = (self.position() + by).min(self.song.positions() - 1);
        self.select(at.into());
        self.player.position = self.player.position.min(self.song.positions() - 1);
    }

    fn open_instrument(&mut self, number: u8) -> Change {
        self.selections[Place::Instruments as usize] = number.into();
        self.instrument = number;
        self.open(Place::Instrument, 0)
    }

    fn ask_song_name(&mut self, words: &'static Words, with: &mut With<'_>) -> Change {
        let name = match &self.file {
            Some(file) => line(format_args!("{}", oxiflipper_kit::name_of(file.as_str(), file::SONG))),
            None if self.song.name().is_empty() => with.new_name(words.song),
            None => line(format_args!("{}", self.song.name())),
        };
        self.wish(Wish::SaveSong, Ask::Name { title: words.name, ends: file::SONG, name, own: None })
    }

    fn ask_number(&mut self, wish: Wish, title: &'static str, least: i32, most: i32, number: i32) -> Change {
        self.wish(wish, Ask::Number { title, least, most, number: number.min(most).max(least), unit: "" })
    }

    fn ask_hex(&mut self, wish: Wish, title: &'static str, value: u8) -> Change {
        let bytes = Bytes::new(&[value]).unwrap_or_default();
        self.wish(wish, Ask::Hex { title, least: 1, most: 1, bytes })
    }

    pub fn show_row(&self, item: Item, language: Language, show: &mut dyn FnMut(Row<'_>)) {
        let words = WORDS.of(language);
        // What the row says when it is none of our words.
        let (own, text): (Line, Line);
        let more = Detail::More;
        let chosen = |point: u8| Detail::Chosen(self.song.has_loop() && u16::from(point) == self.position());
        let (kind, name, detail) = match item {
            Item::Play => (Kind::Does, words.play, Detail::None),
            Item::Patterns => (Kind::Opens, words.patterns, Detail::None),
            Item::Order => (Kind::Opens, words.order, Detail::None),
            Item::Instruments => (Kind::Opens, words.instruments, Detail::None),
            Item::Song => (Kind::Opens, words.song, Detail::None),
            Item::OpenSong => (Kind::Does, words.open_song, Detail::None),
            Item::Save | Item::SaveInstrument => (Kind::Does, words.save, Detail::None),
            Item::SaveAs => (Kind::Does, words.save_as, Detail::None),
            Item::New => (Kind::Does, words.new, Detail::None),
            Item::Example => (Kind::Does, words.example, Detail::None),
            Item::Help => (Kind::Reads, words.help, Detail::None),

            Item::Release => (Kind::Does, words.release, Detail::None),
            Item::Cut => (Kind::Does, words.cut, Detail::None),
            Item::Clear | Item::ClearStep => (Kind::Does, words.clear, Detail::None),
            Item::CellEffect => (Kind::Opens, words.choose_effect, more),
            Item::CopyPattern => (Kind::Does, words.copy_pattern, Detail::None),
            Item::CutPattern => (Kind::Does, words.cut_pattern, Detail::None),
            Item::Paste => (Kind::Does, words.paste_pattern, Detail::None),
            Item::ClearPattern => (Kind::Does, words.clear_pattern, Detail::None),

            Item::Effect(at) => {
                let Some(effect) = effects::all(true).get(usize::from(at)) else { return };
                (Kind::Chooses, *effect.name.of(language), Detail::None)
            }

            Item::Position(position) => {
                let [one, two, three, four] = self.song.at(position).map(u32::from);
                own = line(format_args!("{}: {one} {two} {three} {four}", u32::from(position) + 1));
                (Kind::OpensOwn, own.as_str(), Detail::None)
            }
            Item::Channel(channel) => {
                own = line(format_args!("{} {}", words.channel, u32::from(channel) + 1));
                text = number(self.song.at(self.position())[usize::from(channel)].into());
                (Kind::Changes, own.as_str(), Detail::Choice(text.as_str().into()))
            }
            Item::Edit => (Kind::Does, words.edit, Detail::None),
            Item::PlayHere => (Kind::Does, words.play_here, Detail::None),
            Item::Repeat => (Kind::Does, words.repeat, Detail::None),
            Item::Remove => (Kind::Does, words.remove, Detail::None),
            Item::LoopStart => (Kind::Does, words.loop_start, chosen(self.song.loop_start)),
            Item::LoopEnd => (Kind::Does, words.loop_end, chosen(self.song.loop_end)),
            Item::NoLoop => (Kind::Does, words.no_loop, Detail::None),

            Item::Instrument(number) => {
                own = self.instrument_label(number, words);
                (Kind::OpensOwn, own.as_str(), Detail::None)
            }
            Item::NewInstrument => (Kind::Does, words.new_voice, Detail::None),
            Item::Hear => {
                text = signs(&note_signs(Note::Key(self.hears)));
                (Kind::Hears, words.hear, Detail::Choice(text.as_str().into()))
            }
            Item::InstrumentName => {
                let name = self.shown_instrument().map_or("", Instrument::name);
                (Kind::Changes, words.name, Detail::Text(Name(name).into()))
            }
            Item::Group(group) => (Kind::Opens, (words.groups)(group), more),
            Item::OpenInstrument => (Kind::Does, words.open, Detail::None),

            Item::Param(param) => {
                let Some(own) = self.shown_instrument() else { return };
                let detail = match param.shown(own) {
                    Shown::Switch(is_on) => Detail::Switch(is_on),
                    Shown::Text(shown) => {
                        text = shown;
                        Detail::Choice(text.as_str().into())
                    }
                    Shown::Mix(mix) => Detail::Choice((*words.mixes.get(mix).unwrap_or(&words.mixes[0])).into()),
                    Shown::Itself => Detail::Choice(words.itself.into()),
                };
                (Kind::Changes, param.name(language), detail)
            }
            Item::Step(at) => {
                let step = self.shown_instrument().map_or(program::NOTHING, |own| own.program[usize::from(at)]);
                let mut name = signs(&[effects::digit(at), b':', b' ']);
                let joined = if step & program::TOGETHER == 0 { "" } else { " +" };
                effects::signs(step).map(char::from).into_iter().chain(joined.chars()).for_each(|sign| {
                    name.push(sign);
                });
                own = name;
                (Kind::Opens, own.as_str(), Detail::Text(effects::name(step, language).unwrap_or_default().into()))
            }
            Item::StepEffect => {
                let effect = effects::name(self.program_step(), language).unwrap_or_default();
                (Kind::Changes, words.effect, Detail::Text(effect.into()))
            }
            Item::StepValue => {
                text = hex(effects::value(self.program_step()));
                (Kind::Changes, words.value, Detail::Choice(text.as_str().into()))
            }
            Item::Together => {
                (Kind::Changes, words.together, Detail::Switch(self.program_step() & program::TOGETHER != 0))
            }

            Item::SongName => (Kind::Changes, words.name, Detail::Text(Name(self.song.name()).into())),
            Item::Speed | Item::Rate | Item::Rows | Item::Volume => {
                let (name, value) = match item {
                    Item::Speed => (words.speed, self.song.speed.into()),
                    Item::Rate => (words.rate, self.song.rate.into()),
                    Item::Rows => (words.rows, self.song.rows()),
                    _ => (words.volume, self.player.master.into()),
                };
                text = number(value.into());
                (Kind::Changes, name, Detail::Choice(text.as_str().into()))
            }
            Item::Room => {
                text = line(format_args!("{}%", self.song.percent()));
                (Kind::Tells, words.room, Detail::Text(text.as_str().into()))
            }
        };
        let action = match kind {
            Kind::Does => name,
            Kind::Opens | Kind::OpensOwn => words.open,
            Kind::Changes | Kind::Tells => words.change,
            Kind::Chooses => words.choose,
            Kind::Reads => words.read,
            Kind::Hears => words.play,
        };
        let name = if matches!(kind, Kind::OpensOwn) { Name(name).into() } else { Label::from(name) };
        let action = if matches!(kind, Kind::Hears) { Action::at_once(action) } else { Action::press(action) };
        let mut row = if matches!(kind, Kind::Does) { Row::of(action) } else { Row::new(name, action) }.detail(detail);
        if matches!(kind, Kind::Tells) {
            row.action = None;
        }
        row.icon = self.icon(item);
        show(row);
    }

    fn icon(&self, item: Item) -> Option<Icon> {
        Some(match item {
            Item::Play => Icon::Play,
            Item::Patterns => Icon::Pencil,
            Item::Order => Icon::All,
            Item::Instruments => Icon::Sound,
            Item::Song => Icon::Settings,
            Item::OpenSong => Icon::Folder,
            Item::Save | Item::SaveAs => Icon::SdCard,
            Item::New | Item::NewInstrument => Icon::Plus,
            Item::Example => Icon::Star,
            Item::Help => Icon::Info,
            Item::Position(position)
                if self.song.has_loop()
                    && (self.song.loop_start.into()..=self.song.loop_end.into()).contains(&position) =>
            {
                Icon::Turn
            }
            _ => return None,
        })
    }

    /// As the patterns say it, and then its name.
    pub fn instrument_label(&self, number: u8, words: &Words) -> Line {
        let name = self.song.instrument(number).map_or("", Instrument::name);
        let name = if name.is_empty() { words.no_name } else { name };
        line(format_args!("{}: {name}", signs(&[effects::digit(number)]).as_str()))
    }

    /// The step under the cursor.
    pub fn cell(&self) -> Step {
        self.song.step(self.pattern(), self.player.row)
    }

    pub fn set_cell(&mut self, step: Step) {
        self.song.set_step(self.pattern(), self.player.row, step);
        self.changed();
    }

    /// The same, from a list over the patterns.
    fn set_cell_and_close(&mut self, step: Step) -> Change {
        self.set_cell(step);
        self.place = Place::Grid;
        Change::Returned
    }

    pub fn is_silent(&self) -> bool {
        self.player.plays == Plays::Nothing
    }
}

const _: () = assert!(MOST_INSTRUMENTS == 31 && MOST_POSITIONS == 256, "the messages say so");
