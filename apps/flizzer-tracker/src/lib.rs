// SPDX-License-Identifier: GPL-3.0-only

//! Music for four channels, written step by step. Its songs and instruments are the files of Momentum's Flizzer Tracker,
//! in both directions.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod effects;
mod example;
mod file;
mod grid;
mod icon;
mod list;
mod param;
mod player;
mod scenes;
mod song;
mod words;

use oxiflipper_design::{
    Action, Canvas, Content, Icon, Key, Line, List, Message, Name, Page, Picture, Question, Row, Scroll, Touch, View,
    step, within,
};
use oxiflipper_files::{Error, Fault as Wrong};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Change, Fault, Group as Apps, Language, License, Origin, Over, Scene, Trouble, With,
    file_named, name_of,
};
use oxiflipper_synth::RATE;

use grid::{Cursor, Field, Grid};
use list::line;
use param::{Group, Param};
use player::{Player, Plays};
use song::{HIGHEST, Instrument, MIDDLE, Note, Song, named};
use words::{Told, WORDS, Words};

/// How often it looks whether the song is at another row.
const LOOK: u32 = 30;
/// The rows that Up and Down go over while they stay down: a beat.
const BEAT: i32 = 4;
/// The folder of the app, from the top of the card.
const FOLDER: &str = "/ext/apps_data/flizzer_tracker/";

pub struct FlizzerTracker {
    song: Song,
    player: Player,
    /// Where the song is on the card. None is a new one.
    file: Option<Line>,
    has_changed: bool,
    /// The changes are on the card, for the next time that the app opens.
    is_kept: bool,
    place: Place,
    /// Where each list was.
    selections: [usize; Place::COUNT],
    help: Scroll,
    over: Option<Cover>,
    /// What the firmware asks the person for right now.
    wish: Option<Wish>,

    cursor: Cursor,
    is_editing: bool,
    /// Where Back goes from the patterns.
    from: Place,
    /// What the next step begins with.
    note: u8,
    instrument: u8,
    volume: u8,
    clipboard: Option<Copied>,

    group: Group,
    /// Which one of the program.
    step: usize,
    /// The note that an instrument is heard with.
    hears: u8,
    is_on_pin: bool,

    wakes: Option<u32>,
    /// The position and the row on the display.
    seen: (u16, u16),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Home,
    /// The patterns, row by row.
    Grid,
    /// What there is to do with a step of a pattern.
    Cell,
    CellEffect,
    Order,
    Position,
    Instruments,
    Instrument,
    Group,
    /// A step of the program of an instrument.
    Step,
    StepEffect,
    Song,
    Help,
}

impl Place {
    const COUNT: usize = Self::Help as usize + 1;
}

/// A pattern to paste. One that was cut is empty after that.
#[derive(Clone, Copy)]
struct Copied {
    pattern: u8,
    is_cut: bool,
}

/// What is over a screen until the person answers.
#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is one of it")]
enum Cover {
    Sure { doubt: Doubt, selected: usize },
    Told(Notice),
}

#[derive(Clone)]
enum Doubt {
    New,
    Example,
    Open(Line),
    Clear,
    Paste,
    Rows(u16),
    Replace(Line),
}

#[derive(Clone, Copy)]
enum Notice {
    File(Fault),
    Saved,
    Kept,
    NoPin,
    NoRoom,
    OrderFull,
    InstrumentsFull,
    LoopTooShort,
}

/// What the answer of the person is for.
#[derive(Clone, Copy)]
enum Wish {
    OpenSong,
    SaveSong,
    SongName,
    OpenInstrument,
    SaveInstrument,
    InstrumentName,
    Channel(usize),
    Param(Param),
    StepValue,
    Speed,
    Rate,
    Rows,
    Volume,
}

impl Doubt {
    fn answers(&self, words: &Words) -> [Action<'_>; 2] {
        let does = match self {
            Self::New | Self::Example | Self::Open(_) => words.lose,
            Self::Clear => words.empty,
            Self::Paste | Self::Replace(_) => words.replace,
            Self::Rows(_) => words.cut_them,
        };
        [Action::press(words.keep), Action::press(does)]
    }
}

impl FlizzerTracker {
    fn selected(&self) -> usize {
        within(self.selections[self.place as usize], self.count())
    }

    fn select(&mut self, selected: usize) {
        self.selections[self.place as usize] = selected;
    }

    fn open(&mut self, place: Place, selected: usize) -> Change {
        self.place = place;
        self.select(selected);
        Change::Opened
    }

    fn open_grid(&mut self, from: Place) -> Change {
        (self.from, self.is_editing) = (from, false);
        self.open(Place::Grid, 0)
    }

    fn tell(&mut self, notice: Notice) -> Change {
        self.over = Some(Cover::Told(notice));
        Change::Opened
    }

    fn ask(&mut self, doubt: Doubt) -> Change {
        self.over = Some(Cover::Sure { doubt, selected: 0 });
        Change::Opened
    }

    fn wish(&mut self, wish: Wish, ask: Ask) -> Change {
        self.player.stop();
        self.wish = Some(wish);
        Change::Ask(ask)
    }

    fn changed(&mut self) {
        (self.has_changed, self.is_kept) = (true, false);
    }

    /// The position whose menu is on, or that is selected in the order.
    fn position(&self) -> u16 {
        within(self.selections[Place::Order as usize], self.song.positions().into()) as u16
    }

    /// The pattern under the cursor.
    fn pattern(&self) -> u8 {
        self.song.at(self.player.position)[self.cursor.channel()]
    }

    fn song_label(&self, words: &Words) -> Line {
        let name = match &self.file {
            Some(file) => name_of(file.as_str(), file::SONG),
            None if self.song.name().is_empty() => words.new_song,
            None => self.song.name(),
        };
        line(format_args!("{name}"))
    }

    fn play(&mut self, with: &mut With<'_>) {
        if with.sound.stream(RATE) {
            self.player.play(&self.song);
            self.seen = (self.player.position, self.player.row);
            self.wakes = Some(with.now.wrapping_add(LOOK));
        }
    }

    fn stop(&mut self, with: &mut With<'_>) {
        self.player.stop();
        with.sound.stop();
    }

    /// Everything that belongs to the song that was there is as new.
    fn begin(&mut self, file: Option<Line>) {
        self.player = Player::default();
        self.file = file;
        (self.has_changed, self.is_kept) = (false, false);
        (self.cursor, self.is_editing, self.clipboard) = (Cursor::default(), false, None);
        (self.note, self.instrument, self.volume) = (MIDDLE, 0, NEW_VOLUME);
        (self.place, self.selections) = (Place::Home, [0; Place::COUNT]);
    }

    /// Asks before changes are lost.
    fn replace_song(&mut self, by: Doubt, with: &mut With<'_>) -> Change {
        if self.has_changed { self.ask(by) } else { self.go_on(by, with) }
    }

    /// The person is sure.
    fn go_on(&mut self, doubt: Doubt, with: &mut With<'_>) -> Change {
        match doubt {
            Doubt::New | Doubt::Example => {
                if let Err(trouble) = file::forget_kept(with.files)
                    && trouble != Trouble::NoCard
                {
                    return self.tell(Notice::File(trouble.into()));
                }
                if matches!(doubt, Doubt::New) {
                    self.song.clear();
                } else {
                    example::write(&mut self.song);
                }
                self.begin(None);
                Change::Returned
            }
            Doubt::Open(file) => self.load_song(file, with),
            Doubt::Clear => {
                self.song.clear_pattern(self.pattern());
                self.changed();
                self.place = Place::Grid;
                Change::Returned
            }
            Doubt::Paste => self.paste(),
            Doubt::Rows(rows) => match self.cut_rows(rows) {
                Change::Moved => Change::Returned,
                change => change,
            },
            Doubt::Replace(file) => self.load_instrument(&file, with),
        }
    }

    fn load_song(&mut self, file: Line, with: &mut With<'_>) -> Change {
        // The song that is open stays when there is nothing to open.
        if let Err(fault) = file::check_song(with.files, file.as_str()) {
            return self.tell(Notice::File(fault));
        }
        if let Err(fault) = file::load_song(with.files, file.as_str(), &mut self.song) {
            self.begin(None);
            return self.tell(Notice::File(fault));
        }
        self.begin(own(file));
        match file::forget_kept(with.files) {
            Ok(()) => Change::Returned,
            Err(trouble) => self.tell(Notice::File(trouble.into())),
        }
    }

    fn save_song(&mut self, file: Line, over: Over, with: &mut With<'_>) -> Change {
        if let Err(trouble) = file::save_song(with.files, file.as_str(), over, &self.song) {
            return self.tell(Notice::File(trouble.into()));
        }
        self.file = Some(file);
        (self.has_changed, self.is_kept) = (false, false);
        match file::forget_kept(with.files) {
            Ok(()) => self.tell(Notice::Saved),
            Err(trouble) => self.tell(Notice::File(trouble.into())),
        }
    }

    fn load_instrument(&mut self, file: &Line, with: &mut With<'_>) -> Change {
        match file::read_instrument(with.files, file.as_str()) {
            Ok(new) => {
                if let Some(place) = self.song.instrument_mut(self.instrument) {
                    *place = new;
                }
                self.changed();
                Change::Returned
            }
            Err(fault) => self.tell(Notice::File(fault)),
        }
    }

    /// What was not saved is there again the next time. When the card does not take it, it is still here for now.
    fn keep(&mut self, with: &mut With<'_>) {
        if self.has_changed && !self.is_kept {
            self.is_kept = file::keep(with.files, &self.song, self.file.as_ref()).is_ok();
        }
    }

    fn copy(&mut self, is_cut: bool) -> Change {
        self.clipboard = Some(Copied { pattern: self.pattern(), is_cut });
        self.place = Place::Grid;
        Change::Returned
    }

    fn paste(&mut self) -> Change {
        if let Some(Copied { pattern, is_cut }) = self.clipboard {
            self.song.copy_pattern(pattern, self.pattern());
            if is_cut {
                self.song.clear_pattern(pattern);
                self.clipboard = None;
            }
            self.changed();
        }
        self.place = Place::Grid;
        Change::Returned
    }

    /// The song still comes from the speaker, and that is said.
    fn turn_output(&mut self, with: &mut With<'_>) -> Change {
        let is_on_pin = !self.is_on_pin;
        if let Err(trouble) = file::save_is_on_pin(with.files, is_on_pin) {
            return self.tell(Notice::File(trouble.into()));
        }
        self.is_on_pin = is_on_pin;
        if is_on_pin { self.tell(Notice::NoPin) } else { Change::Moved }
    }

    fn touch_grid(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let by = match touch {
            Touch::Press(_) => 1,
            _ => BEAT,
        };
        match touch {
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) if self.player.plays == Plays::Song => {
                self.stop(with);
                return Change::Keys;
            }
            Touch::Press(Key::Ok) => {
                self.is_editing = !self.is_editing;
                return Change::Keys;
            }
            Touch::Hold(Key::Ok) if self.is_editing => return self.open(Place::Cell, 0),
            Touch::Hold(Key::Ok) => {
                let is_at_end =
                    self.player.row + 1 == self.song.rows() && self.player.position + 1 == self.song.positions();
                if is_at_end {
                    (self.player.position, self.player.row) = (0, 0);
                }
                self.play(with);
                return Change::Keys;
            }
            Touch::Press(Key::Left) if self.player.plays == Plays::Song => self.cursor.step_channel(-1),
            Touch::Press(Key::Right) if self.player.plays == Plays::Song => self.cursor.step_channel(1),
            Touch::Press(Key::Left) => self.cursor.step(-1),
            Touch::Press(Key::Right) => self.cursor.step(1),
            Touch::Repeat(Key::Left) => self.cursor.step_channel(-1),
            Touch::Repeat(Key::Right) => self.cursor.step_channel(1),
            Touch::Press(Key::Up) if self.player.plays == Plays::Song => {
                let muted = &mut self.player.muted[self.cursor.channel()];
                *muted = !*muted;
            }
            Touch::Press(Key::Down) if self.player.plays == Plays::Song => {
                let channel = self.cursor.channel();
                let mut solo = [true; oxiflipper_synth::VOICES];
                solo[channel] = false;
                // The second time all of them are back.
                self.player.muted = if self.player.muted == solo { Default::default() } else { solo };
            }
            Touch::Repeat(Key::Up | Key::Down) if self.player.plays == Plays::Song => {}
            Touch::Press(Key::Up) | Touch::Repeat(Key::Up) if self.is_editing => self.turn_cell(1),
            Touch::Press(Key::Down) | Touch::Repeat(Key::Down) if self.is_editing => self.turn_cell(-1),
            Touch::Press(Key::Up) | Touch::Repeat(Key::Up) => self.go_rows(-by),
            Touch::Press(Key::Down) | Touch::Repeat(Key::Down) => self.go_rows(by),
            _ => return Change::Stay,
        }
        Change::Moved
    }

    /// Rows go on from one position to the next.
    fn go_rows(&mut self, by: i32) {
        let rows = i32::from(self.song.rows());
        let last = i32::from(self.song.positions()) * rows - 1;
        let at = i32::from(self.player.position) * rows + i32::from(self.player.row);
        let at = (at + by).clamp(0, last);
        (self.player.position, self.player.row) = ((at / rows) as u16, (at % rows) as u16);
    }

    /// Up and Down on a step. What is empty begins with what the person had last.
    fn turn_cell(&mut self, by: i32) {
        let around = |value: u8, count: u8| (i32::from(value) + by).rem_euclid(count.into()) as u8;
        let cell = self.cell();
        match self.cursor.field() {
            field @ (Field::Note | Field::Octave) => {
                let by = if field == Field::Octave { 12 * by } else { by };
                let note = match (cell.note(), by.signum()) {
                    (Note::Release, -1) => Note::Cut,
                    (Note::Cut, 1) => Note::Release,
                    (note @ (Note::Release | Note::Cut), _) => note,
                    (Note::Nothing, _) => Note::Key(self.note),
                    (Note::Key(key), _) => {
                        let turned = i32::from(key) + by;
                        Note::Key(if (0..=i32::from(HIGHEST)).contains(&turned) { turned as u8 } else { key })
                    }
                };
                if let Note::Key(key) = note {
                    self.note = key;
                }
                let own = cell.instrument().or(matches!(note, Note::Key(_)).then_some(self.instrument));
                self.change_cell(|step| {
                    step.set_note(note);
                    step.set_instrument(own);
                });
            }
            Field::Instrument => {
                let count = self.song.instruments().len() as u8;
                self.instrument = cell.instrument().map_or(self.instrument, |own| around(own, count));
                let own = Some(self.instrument);
                self.change_cell(|step| step.set_instrument(own));
            }
            Field::Volume => {
                self.volume = cell.volume().map_or(self.volume, |own| around(own, LOUDEST + 1));
                let own = Some(self.volume);
                self.change_cell(|step| step.set_volume(own));
            }
            field @ (Field::Effect | Field::High | Field::Low) => {
                let command = cell.command();
                let [effect, value] = command.to_be_bytes();
                let [effect, value] = match field {
                    Field::High => [effect, around(value >> 4, 16) << 4 | value & 0xf],
                    Field::Low => [effect, value & 0xf0 | around(value & 0xf, 16)],
                    // The letters go to Z.
                    _ => [around(effect, 36), value],
                };
                self.change_cell(|step| step.set_command(u16::from_be_bytes([effect, value])));
            }
        }
    }

    fn show_over(&self, over: &Cover, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match over {
            Cover::Sure { doubt, selected } => {
                let rows;
                let (title, icon, thing) = match doubt {
                    Doubt::New | Doubt::Example | Doubt::Open(_) => {
                        (words.lose_changes, Icon::Pencil, self.song_label(words))
                    }
                    Doubt::Clear => (words.empty_it, Icon::Trash, self.pattern_label(words)),
                    Doubt::Paste => (words.replace_it, Icon::Trash, self.pattern_label(words)),
                    Doubt::Replace(_) => (words.replace_it, Icon::Sound, self.instrument_label(self.instrument, words)),
                    Doubt::Rows(last) => {
                        let [before, after] = words.cut_rows;
                        rows = line(format_args!("{before}{last}{after}"));
                        (rows.as_str(), Icon::Trash, self.song_label(words))
                    }
                };
                let answers = doubt.answers(words);
                let question = Question {
                    icon,
                    thing: Name(thing.as_str()),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                show(&View::new(title, Content::Question(question)));
            }
            Cover::Told(notice) => {
                let tell = |icon, (heading, body): Told, show: &mut dyn FnMut(&View<'_>)| {
                    let message = Message { picture: Picture::Icon(icon), heading, body, progress: None };
                    show(&View::new(words.title, Content::Message(message)));
                };
                match notice {
                    // A person can do something about this one.
                    Notice::File(Fault::Content(Error { fault: Wrong::TooMany, .. })) => {
                        tell(Icon::Warning, words.too_large, show);
                    }
                    Notice::File(fault) => {
                        show(&View::new(words.title, Content::Message(fault.message(language))));
                    }
                    Notice::Saved => tell(Icon::Check, (words.saved, ""), show),
                    Notice::Kept => tell(Icon::Info, words.kept, show),
                    Notice::NoPin => tell(Icon::Pins, words.no_pin, show),
                    Notice::NoRoom => tell(Icon::Warning, words.no_room, show),
                    Notice::OrderFull => tell(Icon::Warning, words.order_full, show),
                    Notice::InstrumentsFull => tell(Icon::Warning, words.instruments_full, show),
                    Notice::LoopTooShort => tell(Icon::Turn, words.loop_too_short, show),
                }
            }
        }
    }

    fn pattern_label(&self, words: &Words) -> Line {
        line(format_args!("{} {}", words.pattern, self.pattern()))
    }

    fn show_list(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(item) = self.item(at) {
                self.show_row(item, language, show);
            }
        };
        let list = Content::List(List { count: self.count(), selected: self.selected(), row: &row, empty: None });
        let label = match self.place {
            Place::Home if self.file.is_some() => self.song_label(words),
            Place::Home => line(format_args!("{}", words.title)),
            Place::Position => line(format_args!("{} {}", words.position, self.position() + 1)),
            Place::Instrument => self.instrument_label(self.instrument, words),
            Place::Step => line(format_args!("{} {:X}", (words.groups)(Group::Program), self.step)),
            Place::Cell => line(format_args!("{}", words.step)),
            Place::CellEffect | Place::StepEffect => line(format_args!("{}", words.effect)),
            Place::Order => line(format_args!("{}", words.order)),
            Place::Instruments => line(format_args!("{}", words.instruments)),
            Place::Group => line(format_args!("{}", (words.groups)(self.group))),
            Place::Song | Place::Grid | Place::Help => line(format_args!("{}", words.song)),
        };
        match self.place {
            Place::Home if self.file.is_some() => show(&View::new(Name(label.as_str()), list)),
            Place::Instrument => show(&View::new(Name(label.as_str()), list)),
            _ => show(&View::new(label.as_str(), list)),
        }
    }
}

/// A song from elsewhere on the card is saved among the songs of the app, with a name that the person gives.
fn own(file: Line) -> Option<Line> {
    match file.as_str().strip_prefix(FOLDER) {
        Some(name) => Some(line(format_args!("{name}"))),
        None => Some(file).filter(|file| !file.as_str().starts_with('/')),
    }
}

/// The loudest that a step can say.
const LOUDEST: u8 = 30;
const NEW_VOLUME: u8 = LOUDEST;

impl App for FlizzerTracker {
    const ABOUT: About = About {
        id: "flizzer_tracker",
        name: Both { english: "Flizzer Tracker", portuguese: "Flizzer Tracker" },
        purpose: Both {
            english: "Makes music for four channels, step by step",
            portuguese: "Faz música para quatro canais, passo a passo",
        },
        group: Apps::Media,
        folder: "flizzer_tracker",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/LTVA1/flizzer_tracker",
            authors: "LTVA",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = scenes::ALL;

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self {
            song: Song::default(),
            player: Player::default(),
            file: None,
            has_changed: false,
            is_kept: false,
            place: Place::Home,
            selections: [0; Place::COUNT],
            help: Scroll::default(),
            over: None,
            wish: None,
            cursor: Cursor::default(),
            is_editing: false,
            from: Place::Home,
            note: MIDDLE,
            instrument: 0,
            volume: NEW_VOLUME,
            clipboard: None,
            group: Group::Wave,
            step: 0,
            hears: MIDDLE,
            is_on_pin: file::is_on_pin(with.files),
            wakes: None,
            seen: (0, 0),
        };
        if file::has_kept(with.files) {
            match file::read_kept(with.files, &mut app.song) {
                Ok(from) => {
                    (app.file, app.has_changed, app.is_kept) = (from, true, true);
                    app.tell(Notice::Kept);
                }
                Err(fault) => {
                    app.tell(Notice::File(fault));
                }
            }
        }
        let Some(file) = file.map(|file| line(format_args!("{file}"))) else { return app };
        if name_of(file.as_str(), file::INSTRUMENT) == name_of(file.as_str(), "") {
            app.replace_song(Doubt::Open(file), with);
        } else {
            app.over = None;
            // It takes no place of another one.
            let last = app.song.instruments().len() as u8 - 1;
            match app.song.add_instrument() {
                Some(new) => app.instrument = new,
                None if app.song.instrument(last) == Some(&Instrument::NEW) => app.instrument = last,
                None => {
                    app.tell(Notice::InstrumentsFull);
                    return app;
                }
            }
            app.place = Place::Instrument;
            app.load_instrument(&file, with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if let Some(over) = &self.over {
            return self.show_over(over, language, show);
        }
        match self.place {
            Place::Grid => {
                let (song, player) = (&self.song, &self.player);
                let grid = Grid { song, player, cursor: self.cursor, is_editing: self.is_editing, language };
                let draw = |canvas: &mut Canvas<'_>| grid.draw(canvas);
                show(&View::new("", Content::Drawing(&draw)));
            }
            Place::Help => {
                show(&View::new(words.help, Content::Page(Page::new(words.all_help, &self.help))));
            }
            _ => self.show_list(language, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &mut self.over {
            Some(Cover::Told(_)) => {
                return if matches!(touch, Touch::Press(_)) {
                    self.over = None;
                    Change::Returned
                } else {
                    Change::Stay
                };
            }
            Some(Cover::Sure { doubt, selected }) => {
                if !is_ok {
                    *selected = step(*selected, 2, touch);
                    return Change::Moved;
                }
                let doubt = (*selected == 1).then(|| doubt.clone());
                self.over = None;
                return doubt.map_or(Change::Returned, |doubt| self.go_on(doubt, with));
            }
            None => {}
        }
        match self.place {
            Place::Grid => self.touch_grid(touch, with),
            Place::Help => {
                self.help.touch(touch);
                Change::Stay
            }
            _ => self.touch_list(touch, is_ok, with),
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if self.over.take().is_some() {
            return Some(Change::Returned);
        }
        let was_song = self.player.plays == Plays::Song;
        self.stop(with);
        self.place = match self.place {
            Place::Home => return None,
            Place::Grid if was_song || self.is_editing => {
                self.is_editing = false;
                return Some(Change::Keys);
            }
            Place::Grid => {
                if self.from == Place::Position {
                    self.selections[Place::Order as usize] = self.player.position.into();
                }
                self.from
            }
            Place::Cell => Place::Grid,
            Place::CellEffect => Place::Cell,
            Place::Position => Place::Order,
            Place::Instrument => Place::Instruments,
            Place::Group => Place::Instrument,
            Place::Step => Place::Group,
            Place::StepEffect => Place::Step,
            Place::Order | Place::Instruments | Place::Song | Place::Help => Place::Home,
        };
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        let Some(wish) = self.wish.take() else { return Change::Returned };
        let change = match (wish, answer) {
            (Wish::OpenSong, Answer::File(file)) => return self.replace_song(Doubt::Open(file.clone()), with),
            (Wish::SaveSong, Answer::Name(name)) => {
                return match file_named(name, file::SONG, None) {
                    Ok(file) => self.save_song(file, Over::Nothing, with),
                    Err(trouble) => self.tell(Notice::File(trouble.into())),
                };
            }
            (Wish::OpenInstrument, Answer::File(file)) => {
                let is_new = self.shown_instrument() == Some(&Instrument::NEW);
                let doubt = Doubt::Replace(file.clone());
                return if is_new { self.go_on(doubt, with) } else { self.ask(doubt) };
            }
            (Wish::SaveInstrument, Answer::Name(name)) => {
                let Some(own) = self.shown_instrument() else { return Change::Returned };
                let folder = line(format_args!("{}", file::INSTRUMENTS));
                let saved = file_named(name, file::INSTRUMENT, Some(&folder))
                    .and_then(|file| file::save_instrument(with.files, file.as_str(), Over::Nothing, own));
                return self.tell(saved.map_or_else(|trouble| Notice::File(trouble.into()), |()| Notice::Saved));
            }
            (Wish::SongName, Answer::Text(name)) => {
                self.song.name = named(name);
                self.changed();
                Change::Moved
            }
            (Wish::InstrumentName, Answer::Text(name)) => {
                if let Some(own) = self.song.instrument_mut(self.instrument) {
                    own.name = named(name);
                }
                self.changed();
                Change::Moved
            }
            (Wish::Channel(channel), Answer::Number(number)) => self.set_channel(channel, number),
            (Wish::Param(param), Answer::Hex(&[value])) => {
                if let Some(own) = self.song.instrument_mut(self.instrument) {
                    param.set(own, value);
                }
                self.changed();
                Change::Moved
            }
            (Wish::StepValue, Answer::Hex(&[value])) => self.set_step_value(value),
            (Wish::Speed, Answer::Number(number)) => {
                self.song.speed = number as u8;
                self.changed();
                Change::Moved
            }
            (Wish::Rate, Answer::Number(number)) => {
                self.song.rate = number as u8;
                self.changed();
                Change::Moved
            }
            (Wish::Rows, Answer::Number(number)) => self.set_rows(number as u16),
            (Wish::Volume, Answer::Number(number)) => {
                self.player.master = number as u8;
                Change::Moved
            }
            _ => Change::Moved,
        };
        // The screen that asked is on again, or what came of it is.
        if change == Change::Moved { Change::Returned } else { change }
    }

    fn wakes(&self) -> Option<u32> {
        self.wakes
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if self.player.plays != Plays::Song {
            self.wakes = None;
            return Change::Keys;
        }
        self.wakes = Some(with.now.wrapping_add(LOOK));
        let at = (self.player.position, self.player.row);
        if at == self.seen {
            return Change::Stay;
        }
        self.seen = at;
        Change::Progress
    }

    fn samples(&mut self, into: &mut [i16], _with: &mut With<'_>) -> usize {
        self.player.fill(&self.song, into)
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.player.stop();
        self.keep(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }

    fn keeps_light(&self) -> bool {
        self.player.plays == Plays::Song
    }
}

#[cfg(test)]
mod tests;
