// SPDX-License-Identifier: GPL-3.0-only

//! Work in blocks with breaks between them. Its settings are in the file of Momentum's Flipp Pomodoro.

#![no_std]
#![forbid(unsafe_code)]

mod art;
pub mod hints;
mod icon;
mod session;
mod settings;
pub mod stage;
mod tunes;
mod words;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Name, Page, Picture, Question, Row, Scroll, Signal, Touch,
    View, step,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Clock, Group, Language, Origin, Rgb, Scene, Step, Trouble, With};
use oxiflipper_timepiece::{Alarm, Elapsed, Face, minutes};

use session::Session;
use settings::{Call, Settings};
use stage::{Kind, Stage};
use words::{WORDS, Words};

/// How long a hint stays, in milliseconds, as in Momentum.
const HINT: u32 = 30_000;
/// How long the light has the color of a stage, and how long the vibration of a round is, as in Momentum.
const LIT: u16 = 1_000;
const SHAKE: u16 = 250;
/// How long the display is dark in each round of the call that is a light.
const DARK: u32 = 1_000;

pub struct Pomodoro {
    settings: Settings,
    /// What the card has of them.
    saved: Settings,
    stage: Stage,
    /// How long this stage is. The settings may say something else by now.
    minutes: u8,
    run: Elapsed,
    finished: u32,
    /// The one of `finished`, in days since 1970.
    day: u32,
    alarm: Option<Alarm>,
    /// The display is dark until then, to be seen as it is lit again.
    dark: Option<u32>,
    /// Something is over the screen, since the last key, so only a call gets to the person.
    is_covered: bool,
    screen: Screen,
    menu: usize,
    hint: usize,
}

enum Screen {
    Time,
    Hint { until: u32 },
    Menu,
    Settings { selected: usize, is_from_menu: bool },
    Sure { doubt: Doubt, selected: usize },
    How(Scroll),
    Problem(Trouble),
}

#[derive(Clone, Copy)]
enum Doubt {
    Skip,
    StartOver,
}

#[derive(Clone, Copy)]
enum Entry {
    Time,
    Skip,
    Settings,
    How,
    StartOver,
}

const MENU: [Entry; 5] = [Entry::Time, Entry::Skip, Entry::Settings, Entry::How, Entry::StartOver];

/// The rows of the settings: one for each [`Kind`], and how the end is told.
const SETTINGS: usize = Kind::ALL.len() + 1;

fn day(clock: &Clock) -> u32 {
    clock.time.seconds() / (24 * 60 * 60)
}

/// The one that comes first, by a clock that goes round.
fn first(one: Option<u32>, other: Option<u32>) -> Option<u32> {
    match (one, other) {
        (Some(one), Some(other)) => Some(if one.wrapping_sub(other) as i32 <= 0 { one } else { other }),
        (one, other) => one.or(other),
    }
}

const fn color(kind: Kind) -> Rgb {
    match kind {
        Kind::Focus => Rgb::GREEN,
        Kind::ShortBreak => Rgb::RED,
        Kind::LongBreak => Rgb::BLUE,
    }
}

impl Pomodoro {
    /// In milliseconds.
    fn left(&self) -> u32 {
        (u32::from(self.minutes) * 60_000).saturating_sub(self.run.gone())
    }

    fn is_over(&self) -> bool {
        self.left() == 0
    }

    fn is_new(&self) -> bool {
        self.run.gone() == 0 && !self.run.is_running()
    }

    /// Goes to a stage, which waits there to be started.
    fn go_to(&mut self, stage: Stage) {
        self.stage = stage;
        self.minutes = self.settings.minutes(stage.kind());
        self.run = Elapsed::default();
        self.alarm = None;
    }

    /// The count is of one day.
    fn see_day(&mut self, clock: &Clock) {
        if self.day != day(clock) {
            (self.day, self.finished) = (day(clock), 0);
        }
    }

    fn save_session(&self, with: &mut With<'_>) {
        // At its end a stage is done, so the next one is where to go on.
        let (stage, minutes, gone) = if self.is_over() {
            (self.stage.next(), self.settings.minutes(self.stage.next().kind()), 0)
        } else {
            (self.stage, self.minutes, self.run.gone() / 1000)
        };
        let session = Session { day: self.day, finished: self.finished, stage, minutes, gone };
        // Without a card the app does all but keep it, and the settings say when there is none.
        let _ = session::save(with.files, &session);
    }

    fn save_settings(&mut self, with: &mut With<'_>) -> Result<(), Trouble> {
        if self.saved != self.settings {
            self.settings.save(with.files)?;
            self.saved = self.settings;
        }
        Ok(())
    }

    /// The time of this stage is up.
    fn end(&mut self, with: &mut With<'_>) -> Change {
        self.run.stop(with.now);
        self.see_day(&with.clock);
        if self.stage.kind() == Kind::Focus {
            self.finished += 1;
        }
        if let Screen::Settings { .. } = self.screen {
            // What cannot be saved now is saved as the app closes.
            let _ = self.save_settings(with);
        }
        self.screen = Screen::Time;
        self.save_session(with);
        let call = self.settings.call;
        if call == Call::GoesOn {
            self.go_to(self.stage.next());
            self.run.start(with.now);
        }
        self.alarm = Some(match call {
            Call::GoesOn | Call::Once => Alarm::new(with.now, 3000).times(1),
            Call::FourTimes => Alarm::new(with.now, 3000).times(4),
            Call::Light => Alarm::new(with.now, 2 * DARK),
            Call::Vibration => Alarm::new(with.now, 1000),
            Call::SoftBeep => Alarm::new(with.now, 2000),
            Call::LoudBeep => Alarm::new(with.now, 3000),
        });
        Change::Opened
    }

    fn call(&mut self, with: &mut With<'_>) -> Change {
        self.alarm = self.alarm.filter(|alarm| alarm.wakes().is_some());
        match self.settings.call {
            Call::GoesOn => {
                tunes::play(with.sound, self.stage.kind());
                Change::Says(Signal::Done)
            }
            Call::Once | Call::FourTimes => {
                tunes::play(with.sound, self.stage.next().kind());
                Change::Says(Signal::Attention)
            }
            // Behind the lock, or under the panel, nothing else gets to the person.
            _ if self.is_covered => Change::Says(Signal::Attention),
            Call::Light => {
                with.device.backlight(Some(0));
                self.dark = Some(with.now.wrapping_add(DARK));
                self.shine(with)
            }
            Call::Vibration => {
                with.device.vibrate(&[SHAKE]);
                self.shine(with)
            }
            Call::SoftBeep => {
                tunes::beep_softly(with.sound);
                self.shine(with)
            }
            Call::LoudBeep => {
                tunes::beep_loudly(with.sound);
                self.shine(with)
            }
        }
    }

    /// The light has the color of what comes next.
    fn shine(&self, with: &mut With<'_>) -> Change {
        with.device.blink(color(self.stage.next().kind()), LIT);
        Change::Progress
    }

    /// Whether it was calling. Nothing of it goes on.
    fn stop_calling(&mut self, with: &mut With<'_>) -> bool {
        let was_calling = self.alarm.take().is_some();
        if was_calling {
            with.sound.stop();
            with.device.vibrate(&[]);
            self.lighten(with);
        }
        was_calling
    }

    fn lighten(&mut self, with: &mut With<'_>) {
        if self.dark.take().is_some() {
            with.device.backlight(None);
        }
    }

    /// The next stage, which begins at once.
    fn begin_next(&mut self, with: &mut With<'_>) -> Change {
        self.go_to(self.stage.next());
        self.run.start(with.now);
        self.screen = Screen::Time;
        tunes::play(with.sound, self.stage.kind());
        with.device.blink(color(self.stage.kind()), LIT);
        Change::Opened
    }

    /// The next stage, before this one is over. It runs when this one did, and nothing is heard.
    fn skip(&mut self, with: &mut With<'_>) -> Change {
        let is_running = self.run.is_running();
        self.go_to(self.stage.next());
        if is_running {
            self.run.start(with.now);
        }
        self.screen = Screen::Time;
        Change::Opened
    }

    /// Only a block of work that has begun is worth a question.
    fn ask_to_skip(&mut self, with: &mut With<'_>) -> Change {
        if self.is_over() {
            return self.begin_next(with);
        }
        if self.is_new() || self.stage.kind() != Kind::Focus {
            return self.skip(with);
        }
        self.screen = Screen::Sure { doubt: Doubt::Skip, selected: 0 };
        Change::Opened
    }

    fn start_over(&mut self) -> Change {
        self.go_to(Stage::default());
        self.screen = Screen::Time;
        Change::Opened
    }

    fn open_settings(&mut self, is_from_menu: bool) -> Change {
        self.screen = Screen::Settings { selected: 0, is_from_menu };
        Change::Opened
    }

    fn open_hint(&mut self, with: &mut With<'_>) -> Change {
        // Never the same one again right after itself.
        self.hint = (self.hint + 1 + with.random.below(hints::COUNT as u32 - 1) as usize) % hints::COUNT;
        self.screen = Screen::Hint { until: with.now.wrapping_add(HINT) };
        Change::Opened
    }

    fn touch_time(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match touch {
            _ if is_ok && self.is_over() => self.begin_next(with),
            _ if is_ok && self.run.is_running() => {
                self.run.stop(with.now);
                self.save_session(with);
                Change::Keys
            }
            _ if is_ok => {
                self.run.start(with.now);
                Change::Keys
            }
            Touch::Press(Key::Down) => self.open_hint(with),
            Touch::Press(Key::Right) => self.ask_to_skip(with),
            Touch::Press(Key::Left) => self.open_settings(false),
            _ => Change::Stay,
        }
    }

    fn touch_menu(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if !is_ok {
            self.menu = step(self.menu, MENU.len(), touch);
            return Change::Moved;
        }
        match MENU[self.menu] {
            Entry::Time => {
                self.screen = Screen::Time;
                Change::Returned
            }
            Entry::Skip => self.ask_to_skip(with),
            Entry::Settings => self.open_settings(true),
            Entry::How => {
                self.screen = Screen::How(Scroll::default());
                Change::Opened
            }
            Entry::StartOver if self.is_new() && self.stage == Stage::default() => self.start_over(),
            Entry::StartOver => {
                self.screen = Screen::Sure { doubt: Doubt::StartOver, selected: 0 };
                Change::Opened
            }
        }
    }

    fn touch_settings(&mut self, selected: usize, touch: Touch, is_ok: bool, is_from_menu: bool) -> Change {
        let is_more = match touch {
            _ if is_ok => true,
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => true,
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => false,
            _ => {
                self.screen = Screen::Settings { selected: step(selected, SETTINGS, touch), is_from_menu };
                return Change::Moved;
            }
        };
        match Kind::ALL.get(selected) {
            Some(kind) => {
                self.settings.step(*kind, is_more);
                if self.is_new() {
                    self.minutes = self.settings.minutes(self.stage.kind());
                }
            }
            None => self.settings.step_call(is_more),
        }
        Change::Moved
    }

    fn show_time(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let left = self.left();
        let title = words.stage(self.stage);
        let digits = minutes(left.div_ceil(1000));
        let is_running = self.run.is_running();
        let action = match () {
            () if is_running => words.pause,
            () if self.is_over() || self.is_new() => words.start,
            () => words.go_on,
        };
        let pictures = if self.stage.kind() == Kind::Focus { &art::WORK } else { &art::REST };
        let before = if self.is_over() { words.now } else { words.next };
        Face {
            title: title.as_str(),
            digits: digits.as_str(),
            // One after the other with each second, and only while the time goes on.
            picture: Some(if is_running { &pictures[self.run.gone() as usize / 1000 % 2] } else { &pictures[0] }),
            under: &[words.about(before, self.stage.next()).as_str()],
            action: Some(Action::press(action)),
            back: Some(words.menu),
            more: Some(words.hint),
            ..Face::default()
        }
        .show(show);
    }

    fn show_menu(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match MENU[at] {
                Entry::Time => Row::new(words.timer, Action::press(words.open)).icon(Icon::Clock),
                Entry::Skip => Row::of(Action::press(words.skip)).icon(Icon::Play),
                Entry::Settings => Row::new(words.settings, Action::press(words.open)).icon(Icon::Settings),
                Entry::How => Row::new(words.how, Action::press(words.open)).icon(Icon::Info),
                Entry::StartOver => Row::of(Action::press(words.again)).icon(Icon::Turn),
            });
        };
        let title = Line::from_format(format_args!("{} {}", words.today, self.finished));
        let list = List { count: MENU.len(), selected: self.menu, row: &row, empty: None };
        show(&View::new(title.as_str(), Content::List(list)));
    }

    fn show_settings(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let change = Action::press(words.change);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match Kind::ALL.get(at) {
            Some(kind) => {
                let minutes = Line::from_format(format_args!("{} min", self.settings.minutes(*kind)));
                show(Row::new(words.kinds[at], change).detail(Detail::Choice(minutes.as_str().into())));
            }
            None => {
                let call = words.call(self.settings.call);
                show(Row::new(words.at_the_end, change).detail(Detail::Choice(call.into())));
            }
        };
        let list = List { count: SETTINGS, selected, row: &row, empty: None };
        show(&View::new(words.settings, Content::List(list)));
    }
}

impl App for Pomodoro {
    const ABOUT: About = About {
        id: "flipp_pomodoro",
        name: Both { english: "Pomodoro", portuguese: "Pomodoro" },
        purpose: Both {
            english: "Blocks of work with breaks between them",
            portuguese: "Blocos de trabalho com descansos entre eles",
        },
        group: Group::Tools,
        folder: "pomodoro_timer",
        old_folder: None,
        origin: Origin::Behavior { source: "https://github.com/Th3Un1q3/flipp_pomodoro", authors: "Th3Un1q3" },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene {
            name: "it runs",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Ok), Step::Wait(754_000), Step::Press(Key::Up)],
        },
        Scene {
            name: "it stands still",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Ok), Step::Wait(754_000), Step::Press(Key::Ok)],
        },
        Scene { name: "a hint", card: Card::In(&[]), steps: &[Step::Press(Key::Down)] },
        Scene {
            name: "to skip a block",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Ok), Step::Wait(5_000), Step::Press(Key::Right)],
        },
        Scene { name: "a block is over", card: LAST_SECONDS, steps: &[Step::Press(Key::Ok), Step::Wait(12_000)] },
        Scene {
            name: "the long break",
            card: LAST_SECONDS,
            steps: &[Step::Press(Key::Ok), Step::Wait(12_000), Step::Press(Key::Ok), Step::Wait(3_000)],
        },
        Scene { name: "the menu", card: LAST_SECONDS, steps: &[Step::Press(Key::Back)] },
        Scene {
            name: "to start over",
            card: LAST_SECONDS,
            steps: &[MENU_OPENS, Step::Press(Key::Up), Step::Press(Key::Ok)],
        },
        Scene { name: "the settings", card: Card::In(&[]), steps: &[Step::Press(Key::Left)] },
        Scene {
            name: "another call",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Left), Step::Press(Key::Up), Step::Press(Key::Right)],
        },
        Scene {
            name: "settings that are not saved",
            card: Card::Out,
            steps: &[Step::Press(Key::Left), Step::Press(Key::Right), Step::Press(Key::Back)],
        },
        Scene {
            name: "how it works",
            card: Card::In(&[]),
            steps: &[MENU_OPENS, Step::Press(Key::Up), Step::Press(Key::Up), Step::Press(Key::Ok)],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let settings = Settings::read(with.files);
        let today = day(&with.clock);
        // Another day begins with the first block, and with no block finished.
        let session = session::read(with.files).filter(|session| session.day == today);
        let session =
            session.unwrap_or(Session { minutes: settings.minutes(Kind::Focus), day: today, ..Session::default() });
        Self {
            settings,
            saved: settings,
            stage: session.stage,
            minutes: session.minutes,
            run: Elapsed::stopped_at(session.gone * 1000),
            finished: session.finished,
            day: session.day,
            alarm: None,
            dark: None,
            is_covered: false,
            screen: Screen::Time,
            menu: 0,
            hint: with.random.below(hints::COUNT as u32) as usize,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.screen {
            Screen::Time => self.show_time(words, show),
            Screen::Hint { .. } => {
                let body = hints::hint(self.stage.kind(), self.hint, language);
                let picture = Picture::Icon(Icon::Light);
                let message = Message { picture, heading: "", body, progress: None };
                let action = Some(Action::press(words.another));
                show(&View { action, ..View::new(words.hint, Content::Message(message)) });
            }
            Screen::Menu => self.show_menu(words, show),
            Screen::Settings { selected, .. } => self.show_settings(*selected, words, show),
            Screen::Sure { doubt, selected } => {
                let (title, yes) = match doubt {
                    Doubt::Skip => (words.skip_question, words.skip),
                    Doubt::StartOver => (words.again_question, words.again),
                };
                let stage = words.stage(self.stage);
                let answers = [Action::press(words.keep), Action::press(yes)];
                let (icon, thing) = (Icon::Clock, Name(stage.as_str()));
                let question = Question { icon, thing, words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(title, Content::Question(question)));
            }
            Screen::How(scroll) => {
                show(&View::new(words.how, Content::Page(Page::new(words.about, scroll))));
            }
            Screen::Problem(trouble) => {
                show(&View::new(words.settings, Content::Message(trouble.message(language))));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let is_ok = match self.screen {
            Screen::Time => matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok)),
            _ => is_ok,
        };
        self.is_covered = false;
        self.run.settle(with.now);
        let was_calling = self.stop_calling(with);
        match &mut self.screen {
            // The other keys only say that the person is there.
            Screen::Time if was_calling && !is_ok => Change::Moved,
            Screen::Time => self.touch_time(touch, is_ok, with),
            Screen::Hint { .. } if is_ok => self.open_hint(with),
            Screen::Menu => self.touch_menu(touch, is_ok, with),
            Screen::Settings { selected, is_from_menu } => {
                let (selected, is_from_menu) = (*selected, *is_from_menu);
                self.touch_settings(selected, touch, is_ok, is_from_menu)
            }
            Screen::Sure { doubt, selected } => match (*doubt, *selected) {
                _ if !is_ok => {
                    *selected = step(*selected, 2, touch);
                    Change::Moved
                }
                (Doubt::Skip, 1) => self.skip(with),
                (Doubt::StartOver, 1) => self.start_over(),
                _ => {
                    self.screen = Screen::Time;
                    Change::Returned
                }
            },
            Screen::How(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Hint { .. } | Screen::Problem(_) => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.is_covered = false;
        self.run.settle(with.now);
        if self.stop_calling(with) {
            return Some(Change::Moved);
        }
        self.screen = match self.screen {
            Screen::Menu => return None,
            Screen::Time => {
                self.see_day(&with.clock);
                self.menu = 0;
                self.screen = Screen::Menu;
                return Some(Change::Opened);
            }
            Screen::Settings { is_from_menu, .. } => match self.save_settings(with) {
                Err(trouble) => {
                    self.screen = Screen::Problem(trouble);
                    return Some(Change::Opened);
                }
                Ok(()) if is_from_menu => Screen::Menu,
                Ok(()) => Screen::Time,
            },
            Screen::How(_) => Screen::Menu,
            Screen::Hint { .. } | Screen::Sure { .. } | Screen::Problem(_) => Screen::Time,
        };
        Some(Change::Returned)
    }

    fn wakes(&self) -> Option<u32> {
        let hint = if let Screen::Hint { until } = self.screen { Some(until) } else { None };
        let call = first(self.alarm.as_ref().and_then(Alarm::wakes), self.dark);
        first(first(self.run.next_second(), hint), call)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.run.settle(with.now);
        if self.dark.is_some_and(|until| with.now.wrapping_sub(until) as i32 >= 0) {
            self.lighten(with);
        }
        if self.run.is_running() && self.is_over() {
            return self.end(with);
        }
        if self.alarm.as_mut().is_some_and(|alarm| alarm.is_due(with.now)) {
            return self.call(with);
        }
        match self.screen {
            Screen::Hint { until } if with.now.wrapping_sub(until) as i32 >= 0 => {
                self.screen = Screen::Time;
                Change::Returned
            }
            _ => Change::Stay,
        }
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        self.is_covered = true;
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.run.settle(with.now);
        self.see_day(&with.clock);
        self.save_session(with);
        // There is nobody to tell any more, and they were told as they left the settings.
        let _ = self.save_settings(with);
    }
}

const MENU_OPENS: Step = Step::Press(Key::Back);

/// The fourth block, and what is left of it.
const LAST_SECONDS: Card = Card::In(&[(
    "session.txt",
    "Filetype: Oxiflipper Pomodoro\nVersion: 1\nDay: 20812\nFinished: 3\nStage: 6\nMinutes: 25\nGone: 1490\n",
)]);
