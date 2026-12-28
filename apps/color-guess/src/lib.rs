// SPDX-License-Identifier: GPL-3.0-only

//! The light of the device has a color, and the person guesses its hexadecimal code. Left and Right go from digit to
//! digit, and Up and Down change one.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod colors;
mod draw;
mod icon;
mod left;
mod saved;
mod words;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Line, List, Message, Picture, Row, Signal, Touch, View, step, within,
};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Deed, Glow, Group, Language, License, NotSaved, Origin, Rgb, Scene, Step, Trouble,
    With,
};
use oxiflipper_table::{GAME, Keeper};

use colors::{Guess, Level, closeness, color, distance};
use draw::{Around, draw};
use left::Left;
use saved::{Chosen, Settings};
use words::{WORDS, Words};

const SECOND: u32 = 1_000;
/// How long a guess that is farther is felt, as in Momentum. One that is closer is felt for a moment.
const FARTHER: u16 = 100;

pub struct ColorGuess {
    settings: Settings,
    chosen: Chosen,
    /// Why the settings are not on the card.
    trouble: Option<Trouble>,
    keeper: Keeper<Left>,
    /// Its place in [`Level::ALL`]. It is for the next color.
    level: usize,
    round: Round,
    /// What the person last made.
    made: Guess,
    screen: Screen,
    /// The row of the first list.
    home: usize,
}

struct Round {
    level: usize,
    color: u32,
    guess: Guess,
    /// How long it goes on already, without its pauses.
    time: u32,
    /// Up to when that is counted.
    since: u32,
    /// The person can go on with it: it was not found, and the answer was not shown.
    is_open: bool,
}

enum Screen {
    /// What the game is, as Momentum says it too when it opens.
    Start,
    Home,
    Playing,
    Paused {
        selected: usize,
    },
    Found,
    Answer,
    Making,
}

#[derive(Clone, Copy)]
enum Home {
    GoOn,
    Guess,
    Make,
    Level,
    Vibrate,
    Light,
    NotSaved(NotSaved),
}

#[derive(Clone, Copy)]
enum Choice {
    GoOn,
    Another,
    Level,
    Answer,
}

const CHOICES: [Choice; 4] = [Choice::GoOn, Choice::Another, Choice::Level, Choice::Answer];

/// What a change of a digit did.
enum Hint {
    Closer,
    Farther,
    Found,
    /// It is as far as before.
    Same,
}

impl Round {
    fn distance(&self) -> u32 {
        distance(self.color, color(&self.guess.digits))
    }

    fn count(&mut self, now: u32) {
        self.time = self.time.saturating_add(now.wrapping_sub(self.since));
        self.since = now;
    }

    /// Minutes and seconds.
    fn time(&self) -> Line {
        let seconds = self.time / SECOND;
        Line::from_format(format_args!("{}:{:02}", seconds / 60, seconds % 60))
    }
}

impl ColorGuess {
    /// What the light of the device shows. None is that it is not for this app. The battery does not charge while there
    /// is a color, as in Momentum: the light that says so would mix with it.
    fn light(&self) -> Option<Glow> {
        let color = match self.screen {
            _ if !self.settings.is_lit => return None,
            Screen::Start | Screen::Home => return None,
            Screen::Making => color(&self.made.digits),
            Screen::Playing | Screen::Paused { .. } | Screen::Found | Screen::Answer => self.round.color,
        };
        let [_, red, green, blue] = color.to_be_bytes();
        Some(Glow::new(Rgb::new(red, green, blue)).holding_charge())
    }

    fn start(&mut self, with: &mut With<'_>) -> Change {
        let color = Level::ALL[self.level].color(self.round.color, with.random);
        // A guess is never right before the first key.
        let guess = Guess::of(if color == 0 { 0xFF_FF_FF } else { 0 });
        self.round = Round { level: self.level, color, guess, time: 0, since: with.now, is_open: true };
        (self.screen, self.home) = (Screen::Playing, 0);
        with.device.did(Deed::Played);
        Change::Opened
    }

    fn tell(&self, hint: &Hint, with: &mut With<'_>) -> Change {
        match hint {
            Hint::Found if self.settings.vibrates => Change::Says(Signal::Done),
            Hint::Found => Change::Opened,
            Hint::Closer if self.settings.vibrates => Change::Felt,
            Hint::Farther if self.settings.vibrates => {
                with.device.vibrate(&[FARTHER]);
                Change::Moved
            }
            Hint::Closer | Hint::Farther | Hint::Same => Change::Moved,
        }
    }

    fn play(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        self.round.count(with.now);
        let key = match touch {
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) => return self.pause_round(with),
            Touch::Press(key) | Touch::Repeat(key) => key,
            _ => return Change::Stay,
        };
        let before = self.round.distance();
        if !self.round.guess.touch(key) {
            return Change::Moved;
        }
        let hint = match self.round.distance() {
            0 => {
                (self.screen, self.round.is_open) = (Screen::Found, false);
                self.keep(with);
                with.device.did(Deed::Won);
                Hint::Found
            }
            after if after < before => Hint::Closer,
            after if after > before => Hint::Farther,
            _ => Hint::Same,
        };
        self.tell(&hint, with)
    }

    fn pause_round(&mut self, with: &mut With<'_>) -> Change {
        self.round.count(with.now);
        self.screen = Screen::Paused { selected: 0 };
        self.keep(with);
        Change::Opened
    }

    /// What there is to go on with the next time.
    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.trouble.is_some() {
            self.save(with);
        }
        let Round { level, color, ref guess, time, is_open, .. } = self.round;
        let round = is_open.then(|| left::Round { level, color, guess: colors::color(&guess.digits), time });
        self.keeper.save(&Left { round, made: colors::color(&self.made.digits) }, with.files);
    }

    fn go_on(&mut self, with: &mut With<'_>) -> Change {
        (self.screen, self.round.since) = (Screen::Playing, with.now);
        Change::Returned
    }

    fn change_level(&mut self, touch: Touch) -> Change {
        let by = if touch == Touch::Press(Key::Left) { Level::ALL.len() - 1 } else { 1 };
        self.level = (self.level + by) % Level::ALL.len();
        Change::Moved
    }

    fn rows(&self) -> impl Iterator<Item = Home> + use<> {
        let not_saved = self.trouble.map(NotSaved::Card).or(self.keeper.not_saved()).map(Home::NotSaved);
        let go_on = self.round.is_open.then_some(Home::GoOn);
        let always = [Home::Guess, Home::Make, Home::Level, Home::Vibrate, Home::Light];
        go_on.into_iter().chain(always).chain(not_saved)
    }

    fn save(&mut self, with: &mut With<'_>) {
        let saved = saved::save(with.files, self.chosen);
        self.trouble = saved.err();
        self.settings = saved.unwrap_or(self.chosen.over(self.settings));
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let is_changed = is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right));
        match self.rows().nth(within(self.home, self.rows().count())) {
            Some(Home::GoOn) if is_ok => return self.go_on(with),
            Some(Home::Guess) if is_ok => return self.start(with),
            Some(Home::Make) if is_ok => {
                self.screen = Screen::Making;
                return Change::Opened;
            }
            Some(Home::Level) if is_changed => return self.change_level(touch),
            Some(Home::Vibrate) if is_changed => {
                self.chosen.vibrates = Some(!self.settings.vibrates);
                self.save(with);
                // So that the person knows what it is like.
                if self.settings.vibrates {
                    return Change::Felt;
                }
            }
            Some(Home::Light) if is_changed => {
                self.chosen.is_lit = Some(!self.settings.is_lit);
                self.save(with);
            }
            Some(Home::NotSaved(_)) if is_ok => {
                self.keep(with);
                return NotSaved::tried_again(!self.rows().any(|row| matches!(row, Home::NotSaved(_))));
            }
            _ => self.home = step(self.home, self.rows().count(), touch),
        }
        Change::Moved
    }

    fn touch_options(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let is_changed = is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right));
        match CHOICES[selected % CHOICES.len()] {
            Choice::GoOn if is_ok => self.go_on(with),
            Choice::Another if is_ok => self.start(with),
            Choice::Level if is_changed => self.change_level(touch),
            Choice::Answer if is_ok => {
                (self.screen, self.round.is_open) = (Screen::Answer, false);
                self.keep(with);
                Change::Opened
            }
            _ => {
                self.screen = Screen::Paused { selected: step(selected, CHOICES.len(), touch) };
                Change::Moved
            }
        }
    }

    fn show_home(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let change = Action::press(words.change);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.rows().nth(at) {
            Some(Home::GoOn) => show(Row::of(Action::press(GAME.of(language).go_on))),
            Some(Home::Guess) => show(Row::new(words.guess, Action::press(words.begin))),
            Some(Home::Make) => show(Row::new(words.make, Action::press(words.begin))),
            Some(Home::Level) => show(self.level_row(words)),
            Some(Home::Vibrate) => {
                show(Row::new(words.vibrate, change).detail(Detail::Switch(self.settings.vibrates)));
            }
            Some(Home::Light) => show(Row::new(words.light, change).detail(Detail::Switch(self.settings.is_lit))),
            Some(Home::NotSaved(not_saved)) => show(not_saved.row(language)),
            None => {}
        };
        let list = List { count: self.rows().count(), selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn level_row(&self, words: &'static Words) -> Row<'static> {
        let level = Detail::Choice(words.levels[self.level].into());
        Row::new(words.level, Action::press(words.change)).detail(level)
    }

    fn show_options(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let (words, game) = (WORDS.of(language), GAME.of(language));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match CHOICES[at] {
                Choice::GoOn => Row::of(Action::press(game.go_on)),
                Choice::Another => Row::of(Action::press(words.another)),
                Choice::Level => self.level_row(words),
                Choice::Answer => Row::new(words.answer, Action::press(words.show)),
            });
        };
        let list = List { count: CHOICES.len(), selected, row: &row, empty: None };
        show(&View::new(game.paused, Content::List(list)));
    }
}

/// As people write it: "#A04A00".
fn written(color: u32) -> Line {
    Line::from_format(format_args!("#{color:06X}"))
}

impl App for ColorGuess {
    const ABOUT: About = About {
        id: "color_guess",
        name: Both { english: "Color Guess", portuguese: "Adivinhe a cor" },
        purpose: Both {
            english: "Guess the code of the color that the light shows",
            portuguese: "Adivinhe o código da cor que a luz mostra",
        },
        group: Group::Games,
        folder: "color_guess",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/color_guess",
            authors: "Leedave",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "the first list", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "as a round begins", card: Card::In(&[]), steps: &[OK, OK] },
        Scene { name: "a guess", card: Card::In(&[]), steps: GUESS },
        Scene { name: "a guess with the light off", card: DARK, steps: GUESS },
        Scene { name: "back in a round", card: Card::In(&[]), steps: &[OK, OK, BACK] },
        Scene { name: "the answer", card: Card::In(&[]), steps: &[OK, OK, UP, BACK, UP, OK] },
        Scene { name: "found", card: Card::In(&[]), steps: FOUND },
        Scene { name: "with a round to go on with", card: Card::In(&[]), steps: &[OK, OK, BACK, BACK] },
        Scene { name: "a color of their own", card: Card::In(&[]), steps: MAKE },
        Scene { name: "a color of their own with the light off", card: DARK, steps: &[OK, DOWN, OK] },
        Scene { name: "settings that are not saved", card: Card::Out, steps: &[OK, UP, OK, UP, UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (left, keeper) = Keeper::<Left>::open(with.files);
        let is_open = left.round.is_some();
        let left::Round { level, color, guess, time } =
            left.round.unwrap_or(left::Round { level: 0, color: 0, guess: 0, time: 0 });
        Self {
            settings: saved::read(with.files).unwrap_or_default(),
            chosen: Chosen::default(),
            trouble: None,
            keeper,
            // As in Momentum.
            level: Level::Normal as usize,
            round: Round { level, color, guess: Guess::of(guess), time, since: with.now, is_open },
            made: Guess::of(left.made),
            screen: Screen::Start,
            home: 0,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let round = &self.round;
        let note = if self.settings.is_lit { words.light_on } else { words.light_off };
        let mut tell = |icon, heading: &str, body: &str, then: &str| {
            let message = Message { picture: Picture::Icon(icon), heading, body, progress: None };
            let view = View::new(words.title, Content::Message(message));
            show(&View { action: Some(Action::press(then)), ..view });
        };
        match self.screen {
            Screen::Start => tell(Icon::Light, words.what, words.how, words.begin),
            Screen::Home => self.show_home(language, show),
            Screen::Paused { selected } => self.show_options(selected, language, show),
            Screen::Found => {
                let (color, time) = (written(round.color), round.time());
                let body = format_args!("{} {} {}", color.as_str(), words.in_time, time.as_str());
                tell(Icon::Check, words.found, Line::from_format(body).as_str(), words.another);
            }
            Screen::Answer => {
                let closeness = closeness(round.distance());
                let body = Line::from_format(format_args!("{} {closeness}% {}", words.guess_was, words.close));
                tell(Icon::Eye, written(round.color).as_str(), body.as_str(), words.another);
            }
            Screen::Playing => {
                let closeness = closeness(round.distance());
                let time = round.time();
                let around = Around::Round { time: time.as_str(), level: words.levels[round.level], closeness, note };
                let picture =
                    |canvas: &mut Canvas<'_>| draw(&round.guess.digits, round.guess.at, &around, words, canvas);
                let guess = written(color(&round.guess.digits));
                let title = Line::from_format(format_args!("{} {closeness}% {}", guess.as_str(), words.close));
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
            }
            Screen::Making => {
                let picture = |canvas: &mut Canvas<'_>| {
                    draw(&self.made.digits, self.made.at, &Around::Making { note }, words, canvas)
                };
                show(&View::new(written(color(&self.made.digits)).as_str(), Content::Drawing(&picture)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let change = match self.screen {
            Screen::Start if is_ok => {
                self.screen = Screen::Home;
                Change::Opened
            }
            Screen::Start => Change::Stay,
            Screen::Home => self.touch_home(touch, is_ok, with),
            Screen::Playing => self.play(touch, with),
            Screen::Paused { selected } => self.touch_options(selected, touch, is_ok, with),
            Screen::Found | Screen::Answer if is_ok => self.start(with),
            Screen::Found | Screen::Answer => Change::Stay,
            Screen::Making => match touch {
                Touch::Press(key) | Touch::Repeat(key) => {
                    self.made.touch(key);
                    Change::Moved
                }
                _ => Change::Stay,
            },
        };
        with.device.light(self.light());
        change
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        let change = match self.screen {
            Screen::Start | Screen::Home => return None,
            Screen::Playing => self.pause_round(with),
            _ => {
                self.screen = Screen::Home;
                self.keep(with);
                Change::Returned
            }
        };
        with.device.light(self.light());
        Some(change)
    }

    /// At the next whole second.
    fn wakes(&self) -> Option<u32> {
        matches!(self.screen, Screen::Playing).then(|| self.round.since.wrapping_add(SECOND - self.round.time % SECOND))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.round.count(with.now);
        Change::Progress
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if matches!(self.screen, Screen::Playing) {
            self.pause_round(with);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.trouble.is_some() {
            self.save(with);
        }
        self.pause(with);
        self.keep(with);
    }

    /// The person looks at the light, and not at the keys.
    fn keeps_light(&self) -> bool {
        matches!(self.screen, Screen::Playing)
    }
}

const DARK: Card = Card::In(&[(
    "color_guess.conf",
    "Filetype: Color Guess Config File\nVersion: 1\nHaptic: 1\nLed: 0\nSaveSettings: 1\n",
)]);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const RIGHT: Step = Step::Press(Key::Right);
const GUESS: &[Step] = &[OK, OK, DOWN, DOWN, RIGHT, UP, RIGHT, UP, UP, UP, UP, RIGHT, DOWN, DOWN, DOWN, RIGHT, DOWN];
/// The first color of a scene is 00E090.
const FOUND: &[Step] =
    &[OK, OK, RIGHT, RIGHT, DOWN, DOWN, RIGHT, RIGHT, DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, Step::Wait(2_000)];
const MAKE: &[Step] = &[OK, DOWN, OK, DOWN, RIGHT, DOWN, RIGHT, UP, UP, UP, UP, UP, UP, RIGHT, DOWN, DOWN, RIGHT];
