// SPDX-License-Identifier: GPL-3.0-only

//! Remotes of gates, and other radios under 1 GHz: what is heard is a list of remotes and not of codes, a saved one opens
//! its gate with one key, and what nobody knows is recorded as it is.
//!
//! - `listen`, `gate`, `name`, `edit`, `record`, `folder_list`, `pages` and `trouble` are the screens, each file with
//!   those that belong together. New remotes and the tools get files of their own beside them.
//! - `asked` is what a program asks for, on a screen that says so.
//! - `way` is how the person got to a screen. What several screens are about is in [`Subghz`] itself, so that listening
//!   goes on under the ones that open over it.
//! - `job` does the [`Work`], over the ports of the device.
//!
//! It is begun and not finished, so the device does not show it yet.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Dial, Icon, Key, Keyboard, Line, Scroll, Signal, Touch, leap};
use oxiflipper_ports::{Antenna, Limits, Region};
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_subghz::Step as CounterMoves;
use oxiflipper_ui::{
    Answer, Area, Around, At, Card, Change, End, Ending, Entry, Nature, Returned, Says, Shown, Sight, Spot, Step, To,
    Told,
};

mod asked;
mod edit;
mod facts;
mod folder;
mod folder_list;
mod gate;
mod heard;
mod held;
mod job;
mod listen;
mod name;
mod options;
mod pages;
mod record;
mod scenes;
mod trouble;
mod way;
mod words;
mod work;

use asked::Asked;
use folder::Folder;
use heard::{Of, Row, Rows};
pub use held::{Hearing, Held, Kept, Moment};
pub use job::{Tools, work};
use name::Naming;
pub use options::{CounterStep, Gps, GpsPins, Hertz, Loud, Modulation, Module, ModulePin, Options, Repeats, WhenFull};
use record::Samples;
use trouble::{Problem, Why};
use way::{About, For, Place, Screen, Sent, Way};
pub use work::{
    Counter, Fault, Found, Heard, How, Inside, Kind, List, ListEdit, Listening, Lists, Opened, Recording, Sending,
    Setting, What, Which, Work, Wrong,
};

/// Where `.sub` files are, here and in Momentum.
const FOLDER: &str = "/ext/subghz";
const ENDING: &str = ".sub";
/// The recording that has no name yet. It is still there after the device was off.
const DRAFT: &str = "/ext/subghz/.draft.sub";

pub struct Subghz {
    way: Way,
    /// How the radio is set, from the options of the last touch.
    radio: Radio,
    rows: Rows,
    /// The one of the heard ones that was chosen.
    heard: u8,
    path: Line,
    opened: Option<Opened>,
    /// What that is about, and whether it has to be read again.
    opened_of: Option<(About, u8)>,
    is_old: bool,
    scroll: Scroll,
    typing: Option<Typing>,
    naming: Naming,
    folder: Folder,
    /// The one that is open, inside of the folder of the area.
    inside: Inside,
    samples: Samples,
    lists: Option<Lists>,
    /// None until somebody asked, and then also when nobody told the device where it is.
    region: Option<Option<Region>>,
    /// Used not long ago, the last one first.
    lately: [u32; 4],
    /// Nothing came for so long that something may be wrong.
    is_quiet: bool,
    is_outside: bool,
    why: Option<Why>,
    problem: Problem,
    /// How often a program's signal went out.
    sent: u32,
    /// Of what is open, as a program gets it.
    key: [u8; 8],
    which: Which,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard in")]
enum Typing {
    Letters(Keyboard),
    Digits(Dial<'static>),
}

#[derive(Clone, Copy)]
struct Radio {
    listening: Listening,
    recording: Recording,
    limits: Limits,
    antenna: Antenna,
    moves: CounterMoves,
    names_kind: bool,
}

impl Radio {
    fn of(options: &Options) -> Self {
        Self {
            listening: Listening::of(options),
            recording: Recording::of(options),
            limits: options.limits(),
            antenna: options.module.antenna(),
            moves: options.counter_step.step(),
            names_kind: options.name_by_kind,
        }
    }
}

impl Subghz {
    fn new(first: Place, options: &Options) -> Self {
        Self {
            way: Way::new(first),
            radio: Radio::of(options),
            rows: Rows::default(),
            heard: 0,
            path: Line::default(),
            opened: None,
            opened_of: None,
            is_old: false,
            scroll: Scroll::default(),
            typing: None,
            naming: Naming::default(),
            folder: Folder::default(),
            inside: Inside::default(),
            samples: Samples::default(),
            lists: None,
            region: None,
            lately: [433_920_000, 868_350_000, 315_000_000, 434_420_000],
            is_quiet: false,
            is_outside: false,
            why: None,
            problem: Problem::NOTHING,
            sent: 0,
            key: [0; 8],
            which: Which::Key(oxiflipper_subghz::Key::Ok),
        }
    }

    fn file(path: &str, options: &Options) -> Option<Self> {
        Some(Self { path: Line::whole(path)?, ..Self::new(Place::new(Screen::Gate), options) })
    }

    fn screen(&self) -> Screen {
        self.way.top().screen
    }

    fn row(&self) -> usize {
        self.way.top().row.into()
    }

    fn go(&mut self, screen: Screen) -> Step {
        self.go_to(Place::new(screen))
    }

    fn go_to(&mut self, place: Place) -> Step {
        self.scroll = Scroll::default();
        self.way.push(place);
        Change::Opened.into()
    }

    /// Goes back by one screen, or out of the area.
    fn leave(&mut self) -> Step {
        self.scroll = Scroll::default();
        if self.screen() == Screen::Folder {
            self.go_up();
        }
        if self.way.pop() { Change::Returned.into() } else { Step::Leave }
    }

    /// Goes back to where the thing on the screen came from: a list, or out of the area.
    fn leave_thing(&mut self) -> Step {
        let is_list =
            |screen| matches!(screen, Screen::Listen { .. } | Screen::Decode { .. } | Screen::Folder | Screen::Signals);
        // The list itself may be on top.
        if self.way.pop() && self.way.pop_to(is_list) { Change::Returned.into() } else { Step::Leave }
    }

    fn what(&self, about: About) -> What {
        match about {
            About::Heard => What::Heard(self.heard),
            About::File => What::File(self.path.clone()),
            About::Draft => What::Draft,
        }
    }

    /// What the screen shows the facts of.
    fn about(&self) -> Option<About> {
        self.screen().about()
    }

    /// The facts, when they are about what is on the screen.
    fn facts(&self) -> Option<&Opened> {
        let about = self.about()?;
        self.opened.as_ref().filter(|_| self.opened_of == Some((about, self.of_heard(about))))
    }

    /// A file and a draft are only one, and of what was heard there are many.
    fn of_heard(&self, about: About) -> u8 {
        if about == About::Heard { self.heard } else { 0 }
    }

    /// How many rows the screen has to go through.
    fn count(&self) -> usize {
        match self.screen() {
            Screen::Signals => listen::Signals::ALL.len(),
            Screen::Listen { is_on } => {
                let count = self.rows.count(Of::Air);
                if is_on || count == 0 { count } else { count + listen::AFTER.len() }
            }
            Screen::Decode { .. } => self.rows.count(Of::Recording),
            Screen::Found => 3,
            Screen::Names(about) => self.names(about).count(),
            Screen::Edit(about) => self.edits(about).count(),
            Screen::Counter => 2,
            Screen::Moves => self.ways().len(),
            Screen::Recorded => 3,
            Screen::More => record::More::ALL.len(),
            Screen::RecordOptions => record::OPTIONS,
            Screen::Folder => self.folder.rows(),
            Screen::Options => pages::ListenOption::ALL.len(),
            Screen::Ignore => Options::GROUPS,
            Screen::Frequency(of) => self.frequencies(of).count(),
            Screen::AllFrequencies(_) => self.all_frequencies().count(),
            Screen::Reset => 2,
            Screen::Radio => pages::RadioOption::ALL.len(),
            Screen::Region => 3,
            Screen::Lists => 4,
            Screen::Own(list) => 1 + self.lists.map_or(0, |lists| lists.of(list).len()),
            _ => 0,
        }
    }

    /// OK, on a screen that it does something on.
    fn press(&mut self, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        match self.screen() {
            Screen::Signals | Screen::Listen { .. } | Screen::Found | Screen::Removed | Screen::Decode { .. } => {
                self.press_heard(touch, around)
            }
            Screen::Names(_) | Screen::TypeName(_) => self.press_name(touch, around),
            Screen::Gate | Screen::Buttons => self.press_gate(),
            Screen::Details(_)
            | Screen::Edit(_)
            | Screen::Counter
            | Screen::Moves
            | Screen::Move(_)
            | Screen::TypeCounter
            | Screen::FarAhead => self.press_edit(touch, around),
            Screen::Record | Screen::Recorded | Screen::More | Screen::RecordOptions => self.press_record(around),
            Screen::Folder => self.press_folder(touch),
            Screen::Options
            | Screen::Ignore
            | Screen::Frequency(_)
            | Screen::AllFrequencies(_)
            | Screen::TypeFrequency(_)
            | Screen::Reset
            | Screen::Radio
            | Screen::Region
            | Screen::Allow { .. }
            | Screen::Lists
            | Screen::Own(_)
            | Screen::RemovedFrequency(..) => self.press_page(around),
            Screen::Refused | Screen::Broken | Screen::Problem => self.press_trouble(),
            Screen::Saving(_)
            | Screen::Saved
            | Screen::Changing(_)
            | Screen::Fault
            | Screen::Bands
            | Screen::ChangingLists(_)
            | Screen::Asked(_)
            | Screen::Done(_) => Change::Stay.into(),
        }
    }

    /// An arrow, where it does more than go through the rows.
    fn arrow(&mut self, key: Key, touch: Touch, around: &mut Around<'_, '_, Options>) -> Option<Step> {
        let is_press = matches!(touch, Touch::Press(_));
        match (self.screen(), key) {
            (Screen::Listen { is_on: true }, _) if self.rows.count(Of::Air) == 0 => match key {
                Key::Down if is_press => Some(self.go(Screen::Options)),
                Key::Right if is_press => Some(self.go_record()),
                _ => Some(Change::Stay.into()),
            },
            (Screen::Gate, Key::Down) if is_press => self.open_details(),
            (Screen::Record, Key::Down) if is_press => Some(self.go(Screen::RecordOptions)),
            (Screen::Details(_) | Screen::Fault | Screen::Bands, _) => {
                self.scroll.touch(touch);
                Some(Change::Stay.into())
            }
            (Screen::TypeFrequency(_), _) => {
                if let Some(Typing::Digits(dial)) = &mut self.typing {
                    dial.press(key);
                }
                Some(Change::Moved.into())
            }
            (Screen::TypeName(_) | Screen::TypeCounter, _) => Some(self.type_on(touch, false, around)),
            (Screen::Options | Screen::RecordOptions | Screen::Radio, Key::Left | Key::Right) if is_press => {
                self.change_option(key, around)
            }
            _ => None,
        }
    }

    /// Takes the sending or the listening away that the screen has now, and says whether there was any.
    fn quiet(&mut self) -> bool {
        let top = self.way.top_mut();
        if let Sent::Now(_) = top.sent {
            top.sent = Sent::Nothing;
            return true;
        }
        match &mut top.screen {
            Screen::Decode { is_on } if *is_on => *is_on = false,
            // What goes on under it.
            _ => {
                let on = self.way.back_mut().find_map(|place| match &mut place.screen {
                    Screen::Listen { is_on } if *is_on => Some(is_on),
                    _ => None,
                });
                return on.map(|is_on| *is_on = false).is_some();
            }
        }
        true
    }

    /// The listening that goes on, on this screen or under it.
    fn is_listening(&self) -> bool {
        self.way.back().any(|place| place.screen == Screen::Listen { is_on: true })
    }

    fn has_record(&self) -> bool {
        self.way.back().any(|place| place.screen == Screen::Record)
    }

    fn send(&self, about: About, key: oxiflipper_subghz::Key) -> Work {
        // A recording goes out whole.
        let is_whole = self.facts().is_some_and(|opened| matches!(opened.kind, Kind::Recording { .. }));
        let how = if is_whole { How::Times(1) } else { How::Held };
        Work::Send(Sending {
            what: self.what(about),
            which: Which::Key(key),
            how,
            moves: self.radio.moves,
            limits: self.radio.limits,
            antenna: self.radio.antenna,
        })
    }

    fn is_sending_recording(&self) -> bool {
        matches!(self.way.top().sent, Sent::Now(_))
            && self.facts().is_some_and(|opened| matches!(opened.kind, Kind::Recording { .. }))
    }

    /// The file that the person knows by this name.
    fn title(&self) -> Line {
        Line::of(name_of(self.path.as_str()))
    }

    /// Something was read, or could not be.
    fn over(&mut self, work: &Work, ending: Ending) -> Step {
        let failure = match ending {
            Ending::Failed(code) => Some(code),
            Ending::Done | Ending::Stopped => None,
        };
        if let Screen::Asked(asked) = self.screen() {
            return self.was_done(asked, failure);
        }
        match work {
            Work::Listen(_) => match failure {
                Some(code) if self.is_listening() => {
                    if let Some(step) = self.card_trouble(code) {
                        // It listens again when the card is back, unless there is something to look at.
                        if self.rows.count(Of::Air) > 0 {
                            self.quiet();
                        }
                        return step;
                    }
                    self.quiet();
                    if self.rows.count(Of::Air) == 0 {
                        self.way.pop_to(|screen| matches!(screen, Screen::Listen { .. }));
                        self.way.pop();
                    }
                    self.fail(Problem::radio(self.why.as_ref()))
                }
                _ => Change::Stay.into(),
            },
            Work::Record(_) => self.recorded(failure),
            Work::Decode { .. } => {
                if let Some(code) = failure {
                    if let Some(step) = self.card_trouble(code) {
                        return step;
                    }
                    self.way.pop();
                    return self.fail(Problem::file(words::DOES_NOT_OPEN, code));
                }
                self.quiet();
                Change::Heard(Signal::Done).into()
            }
            Work::Open { what } => match failure {
                Some(code) => self.did_not_open(what, code),
                None => Change::Moved.into(),
            },
            Work::Send(_) => self.was_sent(failure),
            Work::LookForNames => {
                self.naming.taken.get_or_insert(0);
                Change::Stay.into()
            }
            Work::Save { .. } => self.was_saved(failure),
            Work::Change { .. } => self.was_changed(failure),
            Work::List { .. } => self.was_listed(failure),
            Work::ReadRegion => {
                self.region.get_or_insert(None);
                Change::Moved.into()
            }
            Work::ReadLists => {
                self.lists.get_or_insert(Lists::NONE);
                Change::Moved.into()
            }
            Work::ChangeLists(edit) => self.were_changed(*edit, failure),
            // Only a program asks for these.
            Work::RecordTo { .. } | Work::Make { .. } => Change::Stay.into(),
        }
    }
}

/// Without its folders and its ending.
fn name_of(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    name.strip_suffix(ENDING).unwrap_or(name)
}

impl Area for Subghz {
    const CARD: Card = Card {
        name: "subghz",
        title: words::SIGNALS,
        icon: Icon::Radio,
        is_in_menu: true,
        entries: &[
            Entry { name: "listen", words: words::LISTEN },
            Entry { name: "record", words: words::RECORD },
            Entry { name: "saved", words: words::SAVED_ONES },
            Entry { name: "radio", words: words::RADIO },
        ],
        files: &[ENDING],
        operations: asked::OPERATIONS,
        guests: &[],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn open(to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<Self> {
        if let (To::Screen(At { entry: "listen", .. }), Some(first)) = (&to, around.options.first()) {
            around.options.frequency = first;
        }
        let options = &*around.options;
        let new = |screen| Some(Self::new(Place::new(screen), options));
        match to {
            To::Screen(At { entry: "", about: "", row }) => {
                let row = row.unwrap_or(0).min(listen::Signals::ALL.len() - 1);
                Some(Self::new(Place::new(Screen::Signals).on_row(row), options))
            }
            To::Screen(At { entry: "listen", .. }) => new(Screen::Listen { is_on: true }),
            To::Screen(At { entry: "record", .. }) => new(Screen::Record),
            To::Screen(At { entry: "saved", .. }) => new(Screen::Folder),
            To::Screen(At { entry: "radio", .. }) => new(Screen::Radio),
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) => Self::file(path, options),
            To::Use(path) => {
                let mut area = Self::file(path, options)?;
                area.way = Way::new(Place::new(Screen::Gate).sending());
                Some(area)
            }
            To::Screen(_) | To::Errand(_) => None,
        }
    }

    fn nature(&self) -> Nature {
        let place = self.way.top();
        let is_empty = self.rows.count(Of::Air) == 0;
        let says = match (place.sent, place.screen) {
            (Sent::Now(_), _) if self.is_sending_recording() => Says::Signal(Signal::Sending),
            (Sent::Now(_), _) => Says::SendingWhileHeld,
            (_, Screen::Listen { is_on: true } | Screen::Decode { is_on: true } | Screen::Record) => {
                Says::Signal(Signal::Working)
            }
            (_, Screen::Asked(Asked::Send { .. })) => Says::Signal(Signal::Sending),
            (_, Screen::Asked(_)) => Says::Signal(Signal::Working),
            (_, Screen::Found | Screen::Recorded | Screen::Saved | Screen::Done(_)) => Says::Signal(Signal::Done),
            (_, Screen::Broken | Screen::Refused | Screen::Problem) => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match (place.sent, place.screen) {
            (Sent::Done, _) => Some(End::Mark(1000)),
            (_, Screen::Saved | Screen::Done(_)) => Some(End::Screen(1000)),
            (_, Screen::Removed | Screen::RemovedFrequency(..)) => Some(End::Screen(4000)),
            (Sent::Nothing, Screen::Listen { is_on: true }) if is_empty && !self.is_quiet => Some(End::Mark(20_000)),
            _ => None,
        };
        let is_awaited =
            matches!(place.screen, Screen::Asked(_) | Screen::Decode { is_on: true }) || self.is_sending_recording();
        // How far it may send is for whoever answers for it.
        let is_only_for_person = match place.screen {
            Screen::Region => place.row > 0,
            Screen::Allow { .. } => true,
            _ => false,
        };
        Nature { says, end, is_awaited, is_only_for_person, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Signals | Screen::Listen { .. } | Screen::Found | Screen::Removed | Screen::Decode { .. } => {
                self.show_heard(to, sight);
            }
            Screen::Names(_) | Screen::TypeName(_) | Screen::Saving(_) | Screen::Saved => self.show_name(to, sight),
            Screen::Gate | Screen::Buttons => self.show_gate(to, sight),
            Screen::Asked(_) | Screen::Done(_) => self.show_asked(to, sight),
            Screen::Details(_)
            | Screen::Edit(_)
            | Screen::Counter
            | Screen::Moves
            | Screen::Move(_)
            | Screen::TypeCounter
            | Screen::FarAhead
            | Screen::Changing(_) => self.show_edit(to, sight),
            Screen::Record | Screen::Recorded | Screen::More | Screen::RecordOptions => self.show_record(to, sight),
            Screen::Folder => self.show_folder(to, sight),
            Screen::Options
            | Screen::Ignore
            | Screen::Frequency(_)
            | Screen::AllFrequencies(_)
            | Screen::TypeFrequency(_)
            | Screen::Reset
            | Screen::Radio
            | Screen::Region
            | Screen::Bands
            | Screen::Allow { .. }
            | Screen::Lists
            | Screen::Own(_)
            | Screen::ChangingLists(_)
            | Screen::RemovedFrequency(..) => self.show_page(to, sight),
            Screen::Broken | Screen::Fault | Screen::Refused | Screen::Problem => self.show_trouble(to, sight),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_typing = matches!(self.screen(), Screen::TypeName(_) | Screen::TypeCounter);
        let step = match touch {
            _ if is_typing => self.type_on(touch, is_ok, around),
            Touch::Release(key) => {
                let is_it = matches!(self.way.top().sent, Sent::Now(sent) if gate::key_of(sent) == key);
                if !is_it || self.is_sending_recording() {
                    return Change::Stay.into();
                }
                self.way.top_mut().sent = Sent::Done;
                self.is_old = true;
                Change::Moved.into()
            }
            _ if is_ok => self.press(touch, around),
            Touch::Press(Key::Back) => match self.screen() {
                Screen::Record => self.end_record(),
                _ => self.leave(),
            },
            Touch::Hold(key) if self.screen() == Screen::Buttons => self.hold_button(key),
            Touch::Press(key) | Touch::Repeat(key) => {
                if let Some(step) = self.arrow(key, touch, around) {
                    step
                } else {
                    let (count, row) = (self.count(), self.row());
                    let top = self.way.top_mut();
                    top.row = leap(row, count.max(1), touch) as u8;
                    top.sent = Sent::Nothing;
                    Change::Moved.into()
                }
            }
            Touch::Hold(_) => Change::Stay.into(),
        };
        // A program may have asked for others.
        if !matches!(self.screen(), Screen::Asked(_)) {
            self.radio = Radio::of(around.options);
        }
        step
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        let place = self.way.top_mut();
        match (place.sent, place.screen) {
            (Sent::Done, _) => place.sent = Sent::Nothing,
            (_, Screen::Listen { is_on: true }) => self.is_quiet = true,
            (_, Screen::Saved) => return self.leave_thing(),
            (_, Screen::Removed | Screen::RemovedFrequency(..)) => return self.leave(),
            (_, Screen::Done(_)) => return Step::Leave,
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        let is_top = matches!(self.screen(), Screen::Listen { .. } | Screen::Decode { .. });
        let was_sending = matches!(self.way.top().sent, Sent::Now(_));
        match self.work() {
            _ if matches!(self.screen(), Screen::Asked(_)) => return Step::Leave,
            Some(Work::Record(_)) => return self.end_record(),
            Some(Work::Send(_) | Work::Listen(_) | Work::Decode { .. }) => {
                self.quiet();
            }
            _ => {
                self.quiet();
                return self.give_up();
            }
        }
        if is_top && !was_sending {
            if self.count() == 0 {
                return self.leave();
            }
            return Change::Opened.into();
        }
        self.is_old |= was_sending;
        Change::Returned.into()
    }

    fn work(&self) -> Option<Work> {
        let place = self.way.top();
        if let Sent::Now(key) = place.sent {
            let about = match place.screen {
                Screen::Gate | Screen::Buttons | Screen::Folder => About::File,
                Screen::Recorded => About::Draft,
                _ => About::Heard,
            };
            return Some(self.send(about, key));
        }
        let work = match place.screen {
            Screen::Asked(asked) => self.asked_work(asked),
            Screen::Saving(about) => {
                Some(Work::Save { what: self.what(about), name: Line::of(self.naming.name.as_str()) })
            }
            Screen::Changing(to) => Some(Work::Change { path: self.path.clone(), to }),
            Screen::ChangingLists(edit) => Some(Work::ChangeLists(edit)),
            Screen::Decode { is_on: true } => Some(Work::Decode { what: self.decoded(), opens: None }),
            Screen::Folder if !self.folder.is_read => Some(Work::List { folder: self.inside.clone() }),
            Screen::Names(_) if self.naming.taken.is_none() => Some(Work::LookForNames),
            Screen::Region | Screen::Bands if self.region.is_none() => Some(Work::ReadRegion),
            Screen::Lists | Screen::Own(_) | Screen::Frequency(_) | Screen::AllFrequencies(_)
                if self.lists.is_none() =>
            {
                Some(Work::ReadLists)
            }
            _ => None,
        };
        let look = || {
            let about = self.about().filter(|_| self.facts().is_none() || self.is_old)?;
            Some(Work::Open { what: self.what(about) })
        };
        let goes_on = || match () {
            () if self.has_record() => Some(Work::Record(self.radio.recording)),
            () if self.is_listening() => Some(Work::Listen(self.radio.listening)),
            () => None,
        };
        work.or_else(look).or_else(goes_on)
    }

    fn begins(&mut self, work: &Work) {
        self.why = None;
        match work {
            Work::Listen(_) => self.is_outside = false,
            Work::Record(_) | Work::RecordTo { .. } => {
                self.samples = Samples::default();
                self.is_outside = false;
            }
            Work::Decode { .. } => self.rows.forget_all(Of::Recording),
            Work::List { .. } => self.folder = Folder::default(),
            Work::Send(_) => self.sent = 0,
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        let found = match told {
            Told::Found(found) => found,
            Told::Progress { done, total } => {
                self.samples.told(done, total);
                return Change::Progress.into();
            }
            Told::Over(ending) => return self.over(work, ending),
        };
        match found {
            Found::Heard(heard) => {
                if let Work::Record(_) = work {
                    self.samples.known = Some(heard.at);
                }
                self.hear(&heard, if let Work::Decode { .. } = work { Of::Recording } else { Of::Air })
            }
            Found::Forgotten(at) => {
                self.forget(at);
                Change::Moved.into()
            }
            Found::Full => {
                self.rows.fill(true);
                self.quiet();
                Change::Heard(Signal::Failed).into()
            }
            Found::IsOutside => {
                self.is_outside = true;
                Change::Progress.into()
            }
            Found::Louder { strength, tenths } => {
                self.samples.add(strength, tenths);
                Change::Progress.into()
            }
            Found::Lost => {
                self.samples.is_cut = true;
                Change::Progress.into()
            }
            Found::Opened(opened) => {
                let about = match work {
                    Work::Open { what: What::Heard(at) } => (About::Heard, *at),
                    Work::Open { what: What::File(_) } => (About::File, 0),
                    _ => (About::Draft, 0),
                };
                if let Kind::Code { code, .. } = &opened.kind {
                    self.key = code.key().to_be_bytes();
                }
                (self.opened, self.opened_of, self.is_old) = (Some(opened), Some(about), false);
                Change::Moved.into()
            }
            Found::Taken(names) => {
                self.naming.taken = Some(names);
                Change::Moved.into()
            }
            Found::NameTaken(name) => self.offer(&name),
            Found::File { name, is_folder } => {
                self.folder.push(name.as_str(), is_folder);
                Change::Stay.into()
            }
            Found::Sent(count) => {
                self.sent = count;
                Change::Stay.into()
            }
            Found::Barred(barred) => {
                self.why = Some(Why::Barred(barred));
                Change::Stay.into()
            }
            Found::NoModule => {
                self.why = Some(Why::NoModule);
                Change::Stay.into()
            }
            Found::NoRadio => {
                self.why = Some(Why::NoRadio);
                Change::Stay.into()
            }
            Found::Fault(fault) => {
                self.why = Some(Why::Fault(fault));
                Change::Stay.into()
            }
            Found::Region(region) => {
                self.region = Some(region);
                Change::Moved.into()
            }
            Found::Lists(lists) => {
                self.lists = Some(lists);
                Change::Moved.into()
            }
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        match with {
            Returned::Answer(Answer::Path(path)) => {
                self.path = path.clone();
                (self.opened_of, self.folder.is_read) = (None, false);
                Change::Returned.into()
            }
            Returned::Answer(Answer::Deleted | Answer::Trashed(_)) => {
                (self.opened_of, self.folder.is_read) = (None, false);
                self.leave_thing()
            }
            Returned::Left | Returned::Answer(_) => {
                // Only a key begins these, so nobody does them any more.
                let is_changing =
                    matches!(self.screen(), Screen::Saving(_) | Screen::Changing(_) | Screen::ChangingLists(_));
                if is_changing {
                    (self.is_old, self.folder.is_read, self.lists) = (true, false, None);
                    return self.leave();
                }
                Change::Returned.into()
            }
            Returned::NotOpened(code) => self.fail(Problem::other(code)),
        }
    }

    fn fold(&self) -> Option<Spot> {
        let spot = Spot::new("subghz");
        // What was heard is nowhere else.
        let has_heard = self.rows.count(Of::Air) + self.rows.count(Of::Recording) > 0;
        if has_heard || self.has_record() {
            return None;
        }
        match self.way.back().last()? {
            Place { screen: Screen::Signals, row, .. } => Some(spot.on_row((*row).into())),
            Place { screen: Screen::Gate, .. } => Some(spot.about(self.path.clone())),
            _ => None,
        }
    }

    fn is_unsaved(&self) -> bool {
        let is_typing = matches!(self.screen(), Screen::TypeName(_) | Screen::TypeCounter);
        let has_draft = self.way.back().any(|place| matches!(place.screen, Screen::Record | Screen::Recorded));
        // What a program listened for, it has.
        let is_asked = matches!(self.screen(), Screen::Asked(_) | Screen::Done(_));
        is_typing || has_draft || !is_asked && self.rows.iter(Of::Air).any(Row::can_be_saved)
    }

    fn ask(request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<Self, ProblemCode> {
        Self::begin_asked(request, around.options)
    }

    fn found(&self) -> JobFound<'_> {
        match self.screen() {
            Screen::Asked(asked) | Screen::Done(asked) => self.answer(asked),
            _ => JobFound::Unknown,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::each(give);
    }
}
