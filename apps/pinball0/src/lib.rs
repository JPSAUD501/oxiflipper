// SPDX-License-Identifier: GPL-3.0-only

//! Pinball, on tables that are files. A table of up to 8191 bytes fits whole, whatever is on it, as long as it has no
//! more than 16 balls.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod best;
mod draw;
mod game;
mod icon;
mod json;
mod ours;
mod point;
mod scenes;
mod settings;
mod sounds;
mod table;
mod words;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Line, List, Message, Name, Page, Picture, Question, Row, Scroll, Touch,
    View, step, within,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, AtEnd, Both, Change, Files, GameOver, Glow, Group, Language, NotSaved, Origin, Rgb, Scene,
    Shipped, Trouble, With, file_named, name_of,
};

use game::{Event, Game, Phase, TURN};
use ours::{GAMES, OURS, Ours, TABLES};
use point::Point;
use settings::Settings;
use table::{Side, Wrong};
use words::{WORDS, Words};

const ENDS: &str = ".json";
/// With no key for this long the game waits by itself, and the light of the display can go off.
const LEFT_ALONE: u32 = 120_000;
/// Further behind than this the game does not catch up, or it would run away from the person.
const LATE: u32 = 3 * TURN;
/// A tilt puts the light of the display out twice for this long, with as much between the two.
const FLICKER: u16 = 500;
/// How far an arrow moves a ball by hand.
const CARRY: f32 = 20.0;

pub struct Pinball0 {
    screen: Screen,
    settings: Settings,
    menu: usize,
    /// The table that is in `game`.
    chosen: Table,
    game: Game,
    /// The most points before this game, as far as this app knows, and what the card has now.
    best: u32,
    kept: u32,
    /// Why the best is not on the card.
    trouble: Option<Trouble>,
    /// When the game goes on by a turn, and when a key was last used.
    next: u32,
    touched: u32,
    /// What was heard last, and when it is over.
    heard: Option<(Event, u32)>,
    /// Since when the table shows that it tilted.
    tilted: Option<u32>,
}

/// Which table it is.
#[derive(Clone, PartialEq, Eq)]
#[expect(clippy::large_enum_variant, reason = "there is no heap, and there are never more than two of them")]
enum Table {
    Ours(usize),
    /// The file, with its folder.
    Card(Line),
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is only one of them")]
enum Screen {
    Menu,
    Playing,
    Paused {
        selected: usize,
    },
    Over(GameOver),
    /// Whether the game that is paused may go for this one.
    Ending {
        selected: usize,
        then: Table,
    },
    Settings {
        selected: usize,
        trouble: Option<Trouble>,
    },
    Help(Scroll),
    Wrong(Wrong),
    /// Something in the file made no sense, from this line on. The rest can be played.
    LeftOut(u16),
}

/// The rows of the first list.
#[derive(Clone, Copy)]
enum Choice {
    GoOn,
    Ours(usize),
    FromCard,
    Settings,
    Help,
}

/// The rows of a game that does not run.
#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    OtherTable,
    Points,
    Best,
    Balls,
    NotSaved(Trouble),
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

fn count(number: u32) -> Line {
    Line::from_format(format_args!("{number}"))
}

impl Table {
    fn read(&self, game: &mut Game, files: &mut dyn Files) -> Result<(), Wrong> {
        let ours;
        let file = match self {
            Self::Ours(at) => {
                ours = Line::from_format(format_args!("/assets/{}.json", OURS[*at].id));
                &ours
            }
            Self::Card(file) => file,
        };
        game.table.read(&mut |from, piece| files.read(file.as_str(), from, piece))
    }

    /// What the person calls it. Two digits at the start of a file only give the order of Momentum's list.
    fn name(&self, language: Language) -> &str {
        match self {
            Self::Ours(at) => OURS[*at].name.of(language),
            Self::Card(file) => {
                let name = name_of(file.as_str(), ENDS);
                match name.as_bytes() {
                    [b'0'..=b'9', b'0'..=b'9', b'_', _, ..] => name.get(3..).unwrap_or(name),
                    _ => name,
                }
            }
        }
    }

    /// Where its best is.
    fn best(&self) -> Result<Line, Trouble> {
        match self {
            Self::Ours(at) => file_named(OURS[*at].id, ".txt", Some(&line(".best/ours/"))),
            Self::Card(file) => {
                let place = file.as_str().strip_suffix(ENDS).unwrap_or(file.as_str());
                // One that is not in the folder of the app begins with a stroke.
                match place.strip_prefix('/') {
                    Some(place) => file_named(place, ".txt", Some(&line(".best/elsewhere/"))),
                    None => file_named(place, ".txt", Some(&line(".best/card/"))),
                }
            }
        }
    }
}

impl Pinball0 {
    fn choices(&self) -> impl Iterator<Item = Choice> + use<> {
        let go_on = (self.game.phase != Phase::Over).then_some(Choice::GoOn);
        let ours = if self.settings.tests { OURS.len() } else { GAMES };
        go_on.into_iter().chain((0..ours).map(Choice::Ours)).chain([Choice::FromCard, Choice::Settings, Choice::Help])
    }

    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        // Once it is over, what there is beside another game.
        let rows: &[Entry] = match self.screen {
            Screen::Over(_) => &[Entry::OtherTable],
            _ => &[Entry::GoOn, Entry::NewGame, Entry::Points, Entry::Best, Entry::Balls],
        };
        rows.iter().copied().chain(self.trouble.map(Entry::NotSaved))
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        self.start(with)
    }

    fn open_screen(&mut self, screen: Screen) -> Change {
        self.screen = screen;
        Change::Opened
    }

    /// Asks first when a game would be lost.
    fn choose(&mut self, table: Table, with: &mut With<'_>) -> Change {
        if self.game.is_under_way() {
            return self.open_screen(Screen::Ending { selected: 0, then: table });
        }
        self.load(table, with)
    }

    fn load(&mut self, table: Table, with: &mut With<'_>) -> Change {
        self.keep(with);
        (self.game.phase, self.game.score) = (Phase::Over, 0);
        (self.chosen, self.best, self.kept, self.trouble) = (table, 0, 0, None);
        if let Err(wrong) = self.chosen.read(&mut self.game, with.files) {
            if self.settings.sound {
                with.sound.play(sounds::WRONG);
            }
            return self.open_screen(Screen::Wrong(wrong));
        }
        // With no card there is still a game. It is only said when there is something to keep.
        let best = self.chosen.best().and_then(|file| best::read(with.files, &file)).unwrap_or(0);
        (self.best, self.kept) = (best, best);
        match self.game.table.left_out {
            Some(line) => self.open_screen(Screen::LeftOut(line)),
            None => self.start(with),
        }
    }

    fn start(&mut self, with: &With<'_>) -> Change {
        self.best = self.best.max(self.game.score);
        self.game.start();
        self.go_on(with)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.game.let_go();
        (self.next, self.touched) = (with.now.wrapping_add(TURN), with.now);
        self.open_screen(Screen::Playing)
    }

    /// The points, when they are the most there were on this table.
    fn keep(&mut self, with: &mut With<'_>) {
        let points = self.best.max(self.game.score);
        // What the card did not take before is tried again.
        if points > self.kept || self.trouble.is_some() {
            match self.chosen.best().and_then(|file| best::keep(with.files, &file, points)) {
                Ok(best) => (self.kept, self.trouble) = (best, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
            if self.kept > points {
                self.best = self.kept;
            }
        }
    }

    /// There are no turns while nothing moves, and the time counts all the same.
    fn catch_up(&mut self, now: u32) {
        if self.game.is_still() {
            let behind = now.wrapping_sub(self.next) as i32;
            self.game.stood_still(behind.max(0) as u32 / TURN);
            self.next = now;
        }
    }

    fn stop(&mut self, with: &mut With<'_>) {
        self.catch_up(with.now);
        self.game.let_go();
        self.steady(with);
        self.keep(with);
        self.screen = Screen::Paused { selected: 0 };
    }

    /// What is heard and what the light shows. What matters less never cuts it short: a flipper is no reason not to hear
    /// that the ball is lost.
    fn tell(&mut self, event: Event, with: &mut With<'_>) {
        if self.heard.is_some_and(|(other, until)| event < other && until.wrapping_sub(with.now) as i32 > 0) {
            return;
        }
        if let Some((color, time)) = sounds::light(event).filter(|_| self.settings.light) {
            with.device.blink(color, time);
        }
        let notes = sounds::notes(event);
        if self.settings.sound && !notes.is_empty() {
            with.sound.play(notes);
            let length = notes.iter().filter_map(|note| note.milliseconds).map(u32::from).sum();
            self.heard = Some((event, with.now.wrapping_add(length)));
        }
        if event == Event::Tilted {
            self.tilted = Some(with.now);
            if self.settings.vibration {
                with.device.vibrate(&[FLICKER; 3]);
            }
            self.flicker(with);
        }
    }

    /// The display and the light of a table that tilted.
    fn flicker(&mut self, with: &mut With<'_>) {
        let Some(since) = self.tilted else { return };
        match with.now.wrapping_sub(since) / u32::from(FLICKER) {
            _ if self.game.phase != Phase::Tilted || !self.settings.light => self.steady(with),
            0 | 2 => {
                with.device.backlight(Some(0));
                with.device.light(Some(Glow::new(Rgb::RED)));
            }
            1 => {
                with.device.backlight(None);
                with.device.light(None);
            }
            _ => self.steady(with),
        }
    }

    fn steady(&mut self, with: &mut With<'_>) {
        if self.tilted.take().is_some() {
            with.device.backlight(None);
            with.device.light(None);
            with.device.vibrate(&[]);
        }
    }

    fn play(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let now = with.now;
        // A key that something lies on is not a person.
        if !matches!(touch, Touch::Repeat(_)) {
            self.touched = now;
        }
        self.catch_up(now);
        let by_hand = self.settings.tests && self.game.phase == Phase::Waiting;
        let carry = |x, y| Point::new(x, y) * CARRY;
        let event = match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) if by_hand => return self.carry(carry(-1.0, 0.0)),
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) if by_hand => return self.carry(carry(1.0, 0.0)),
            Touch::Press(Key::Up) | Touch::Repeat(Key::Up) if by_hand => return self.carry(carry(0.0, -1.0)),
            Touch::Press(Key::Down) | Touch::Repeat(Key::Down) if by_hand => return self.carry(carry(0.0, 1.0)),
            Touch::Press(Key::Left) => self.game.hold(Side::Left, true),
            Touch::Press(Key::Right) => self.game.hold(Side::Right, true),
            Touch::Release(Key::Left) => self.game.hold(Side::Left, false),
            Touch::Release(Key::Right) => self.game.hold(Side::Right, false),
            Touch::Press(Key::Ok) => self.game.release(),
            Touch::Press(Key::Up) => self.game.push(),
            Touch::Release(Key::Up) => {
                self.game.end_push();
                None
            }
            _ => return Change::Stay,
        };
        if let Some(event) = event {
            self.tell(event, with);
        }
        let is_felt = matches!(event, Some(Event::Released | Event::Pushed));
        if is_felt && self.settings.vibration { Change::Felt } else { Change::Progress }
    }

    fn carry(&mut self, by: Point) -> Change {
        self.game.carry(by);
        Change::Progress
    }

    fn touch_menu(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if !is_ok {
            self.menu = step(self.menu, self.choices().count(), touch);
            return Change::Moved;
        }
        match self.choices().nth(self.menu) {
            Some(Choice::GoOn) => self.go_on(with),
            Some(Choice::Ours(at)) => self.choose(Table::Ours(at), with),
            Some(Choice::FromCard) => {
                let words = WORDS.of(with.language);
                Change::Ask(Ask::File { title: words.from_card, ends: ENDS, empty: words.none_yet })
            }
            Some(Choice::Settings) => {
                // The card may be another one by now. Without one they stay as they are.
                self.settings = settings::read(with.files).unwrap_or(self.settings);
                self.open_screen(Screen::Settings { selected: 0, trouble: None })
            }
            Some(Choice::Help) => self.open_screen(Screen::Help(Scroll::default())),
            None => Change::Stay,
        }
    }

    fn touch_list(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.screen {
            Screen::Paused { selected } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            Screen::Paused { selected } => within(*selected, count),
            Screen::Over(ending) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) => at,
                AtEnd::Aside(_) => return Change::Stay,
                AtEnd::Screen(change) => return change,
            },
            _ => return Change::Stay,
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::OtherTable) => self.open_menu(),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    /// The first row is there or not, and the table that was played stays the one that is selected.
    fn open_menu(&mut self) -> Change {
        let chosen = |choice: Choice| match (choice, &self.chosen) {
            (Choice::GoOn, _) => true,
            (Choice::Ours(at), Table::Ours(other)) => at == *other,
            (Choice::FromCard, Table::Card(_)) => true,
            _ => false,
        };
        self.menu = self.choices().position(chosen).unwrap_or(0);
        self.screen = Screen::Menu;
        Change::Returned
    }

    fn change_setting(&mut self, at: usize, with: &mut With<'_>) -> Change {
        let changes: fn(&mut Settings, &Settings) = match at {
            0 => |all, before| all.sound = !before.sound,
            1 => |all, before| all.light = !before.light,
            2 => |all, before| all.vibration = !before.vibration,
            3 => |all, before| all.tests = !before.tests,
            // The row that says why they are not saved.
            _ => |all, before| {
                (all.sound, all.light) = (before.sound, before.light);
                (all.vibration, all.tests) = (before.vibration, before.tests);
            },
        };
        // What else is in the file stays, also when the card came after the app opened.
        let saved = settings::read(with.files).and_then(|mut all| {
            changes(&mut all, &self.settings);
            settings::save(with.files, all)?;
            Ok(all)
        });
        match saved {
            Ok(all) => self.settings = all,
            Err(_) => {
                let before = self.settings;
                changes(&mut self.settings, &before);
            }
        }
        let trouble = saved.err();
        self.screen = Screen::Settings { selected: within(at, settings_rows(trouble)), trouble };
        if at < settings_rows(None) { Change::Moved } else { NotSaved::tried_again(trouble.is_none()) }
    }

    fn show_menu(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.choices().nth(at) {
            Some(Choice::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Choice::Ours(at)) => {
                let Ours { name, .. } = &OURS[at];
                show(Row::new(*name.of(language), Action::press(words.play)));
            }
            Some(Choice::FromCard) => show(Row::of(Action::press(words.from_card)).detail(Detail::More)),
            Some(Choice::Settings) => show(Row::of(Action::press(words.settings)).detail(Detail::More)),
            Some(Choice::Help) => show(Row::of(Action::press(words.help)).detail(Detail::More)),
            None => {}
        };
        let list = List { count: self.choices().count(), selected: self.menu, row: &row, empty: None };
        show(&View::new(*Self::ABOUT.name.of(language), Content::List(list)));
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // It takes the place of the one that is there.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::OtherTable) => show(Row::of(Action::press(words.other_table))),
            Some(Entry::Points) => show(Row::fact(words.points, count(self.game.score).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, count(self.best.max(self.game.score)).as_str())),
            Some(Entry::Balls) => show(Row::fact(words.balls, count(self.game.lives.max(0) as u32).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_settings(
        &self,
        selected: usize,
        trouble: Option<Trouble>,
        language: Language,
        show: &mut dyn FnMut(&View<'_>),
    ) {
        let words = WORDS.of(language);
        let change = Action::press(words.change);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match (at, trouble) {
            (0, _) => show(Row::new(words.sound, change).detail(Detail::Switch(self.settings.sound))),
            (1, _) => show(Row::new(words.light, change).detail(Detail::Switch(self.settings.light))),
            (2, _) => show(Row::new(words.vibration, change).detail(Detail::Switch(self.settings.vibration))),
            (3, _) => show(Row::new(words.test_mode, change).detail(Detail::Switch(self.settings.tests))),
            (_, Some(trouble)) => show(NotSaved::Card(trouble).row(language)),
            _ => {}
        };
        let list = List { count: settings_rows(trouble), selected, row: &row, empty: None };
        show(&View::new(words.settings, Content::List(list)));
    }

    /// Something about the table, under its name.
    fn show_message(&self, message: Message<'_>, language: Language, plays: bool, show: &mut dyn FnMut(&View<'_>)) {
        let mut view = View::new(Name(self.chosen.name(language)), Content::Message(message));
        view.action = plays.then_some(Action::press(WORDS.of(language).play));
        show(&view);
    }

    fn show_wrong(&self, wrong: Wrong, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let around =
            |[before, after]: [&str; 2], number: i32| Line::from_format(format_args!("{before}{number}{after}"));
        let body = match wrong {
            Wrong::Card(trouble) => return self.show_message(trouble.message(language), language, false, show),
            Wrong::TooLong => line(words.too_long),
            Wrong::NoBall => line(words.no_ball),
            Wrong::Mistake(at) => around(words.mistake, at.into()),
            Wrong::TooLarge(at) => around(words.too_large, at.into()),
            Wrong::TooManyBalls(at) => around(words.too_many_balls, at.into()),
            Wrong::NobodyWaits(number) => around(words.nobody_waits, number.into()),
            Wrong::NobodySends(number) => around(words.nobody_sends, number.into()),
        };
        self.show_message(warning(words.unreadable, body.as_str()), language, false, show);
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, language: Language, words: &Words) -> Line {
        Line::from_format(format_args!("{}, {}: {}", self.chosen.name(language), words.points, self.game.score))
    }
}

const fn settings_rows(trouble: Option<Trouble>) -> usize {
    4 + trouble.is_some() as usize
}

const fn warning<'a>(heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None }
}

impl App for Pinball0 {
    const ABOUT: About = About {
        id: "pinball0",
        name: Both { english: "Pinball0", portuguese: "Pinball0" },
        purpose: Both {
            english: "Pinball, also on tables that you make",
            portuguese: "Pinball, também em mesas que você faz",
        },
        group: Group::Games,
        folder: "pinball0",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/pinball0",
            authors: "rdefeo",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &["apps_data/pinball0/*.json"];

    const SCENES: &'static [Scene] = scenes::SCENES;
    const FILES: &'static [Shipped] = &TABLES;

    const CLOSED: Option<Self> = Some(Self {
        screen: Screen::Menu,
        settings: Settings::FIRST,
        menu: 0,
        chosen: Table::Ours(0),
        game: Game::new(),
        best: 0,
        kept: 0,
        trouble: None,
        next: 0,
        touched: 0,
        heard: None,
        tilted: None,
    });

    fn begin(&mut self, file: Option<&str>, with: &mut With<'_>) {
        self.settings = settings::read(with.files).unwrap_or(Settings::FIRST);
        (self.next, self.touched) = (with.now, with.now);
        if let Some(file) = file {
            self.load(Table::Card(line(file)), with);
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.screen {
            Screen::Menu => self.show_menu(language, show),
            Screen::Playing => {
                let picture = |canvas: &mut Canvas<'_>| draw::draw(&self.game, words, canvas);
                show(&View::new(self.title(language, words).as_str(), Content::Drawing(&picture)));
            }
            Screen::Paused { selected } => self.show_list(words.paused, *selected, language, show),
            Screen::Over(ending) => {
                let rows = self.entries().count();
                let (title, not_saved) = (Name(self.chosen.name(language)), self.trouble.map(NotSaved::Card));
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show(title, rows, not_saved, language, show),
                }
            }
            Screen::Ending { selected, .. } => {
                let answers = [Action::press(words.keep), Action::press(words.end)];
                let thing = Name(self.chosen.name(language));
                let question =
                    Question { icon: Icon::Warning, thing, words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(words.end_it, Content::Question(question)));
            }
            Screen::Settings { selected, trouble } => self.show_settings(*selected, *trouble, language, show),
            Screen::Help(scroll) => show(&View::new(words.help, Content::Page(Page::new(words.about, scroll)))),
            Screen::Wrong(wrong) => self.show_wrong(*wrong, language, show),
            Screen::LeftOut(at) => {
                let [before, after] = words.left_out_body;
                let body = Line::from_format(format_args!("{before}{at}{after}"));
                self.show_message(warning(words.left_out, body.as_str()), language, true, show);
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &mut self.screen {
            Screen::Menu => self.touch_menu(touch, is_ok, with),
            Screen::Playing => self.play(touch, with),
            Screen::Paused { .. } | Screen::Over(_) => self.touch_list(touch, is_ok, with),
            Screen::Ending { selected, .. } if !is_ok => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::Ending { selected: 0, .. } => self.open_menu(),
            Screen::Ending { then, .. } => {
                let table = then.clone();
                self.load(table, with)
            }
            Screen::Settings { selected, .. } if is_ok => {
                let at = *selected;
                self.change_setting(at, with)
            }
            Screen::Settings { selected, trouble } => {
                *selected = step(*selected, settings_rows(*trouble), touch);
                Change::Moved
            }
            Screen::Help(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::LeftOut(_) if is_ok => self.start(with),
            Screen::Wrong(_) | Screen::LeftOut(_) => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.screen, Screen::Playing)
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if let Screen::Over(ending) = &mut self.screen
            && let Some(change) = ending.back()
        {
            return Some(change);
        }
        match self.screen {
            Screen::Menu => None,
            Screen::Playing => {
                self.stop(with);
                Some(Change::Opened)
            }
            Screen::Settings { .. } => {
                // The test tables may be in the list now, or not any more.
                let settings = |choice| matches!(choice, Choice::Settings);
                self.menu = self.choices().position(settings).unwrap_or(0);
                self.screen = Screen::Menu;
                Some(Change::Returned)
            }
            Screen::Help(_) => {
                self.screen = Screen::Menu;
                Some(Change::Returned)
            }
            _ => Some(self.open_menu()),
        }
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.choose(Table::Card(file.clone()), with),
            _ => Change::Returned,
        }
    }

    fn wakes(&self) -> Option<u32> {
        let Screen::Playing = self.screen else { return None };
        // While nothing moves it is only to see whether the person is still there.
        Some(if self.game.is_still() { self.touched.wrapping_add(LEFT_ALONE) } else { self.next })
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if with.now.wrapping_sub(self.touched) >= LEFT_ALONE {
            self.stop(with);
            return Change::Opened;
        }
        self.next = self.next.wrapping_add(TURN);
        if with.now.wrapping_sub(self.next) as i32 > LATE as i32 {
            self.next = with.now.wrapping_add(TURN);
        }
        let event = self.game.turn();
        if let Some(event) = event {
            self.tell(event, with);
        }
        self.flicker(with);
        if event != Some(Event::Over) {
            return Change::Progress;
        }
        self.keep(with);
        self.open_screen(Screen::Over(GameOver::scored(self.game.score, self.best)))
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if self.is_playing() {
            self.stop(with);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }

    fn keeps_light(&self) -> bool {
        self.is_playing()
    }
}
