// SPDX-License-Identifier: GPL-3.0-only

//! Remotes of gates, and other radios under 1 GHz: what is heard is a list of remotes and not of codes, a saved one opens
//! its gate with one key, and what nobody knows is recorded as it is.
//!
//! - `listen`, `gate`, `name`, `make`, `teach`, `edit`, `record`, `folder_list`, `pages`, `finder`, `repeater`, `position`
//!   and `trouble` are the screens, each file with those that belong together.
//! - `report` is what is heard and is no remote: weather sensors, tires and pages. `say` puts it into words.
//! - `recipes` is the table of the remotes that the device can make, and `lessons` the one of how a receiver learns them.
//! - `asked` is what a program asks for, on a screen that says so.
//! - `way` is how the person got to a screen. What several screens are about is in [`Subghz`] itself, so that listening
//!   goes on under the ones that open over it, and `sheet` is what only the screen on top needs.
//! - `job` does the [`Work`], over the ports of the device.
//!
//! It is begun and not finished, so the device does not show it yet.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Key, Line, Scroll, Signal, Touch};
use oxiflipper_ports::Limits;
use oxiflipper_ports::codes::{Name, Step as CounterMoves, Strength};
use oxiflipper_protocol::oxi::Operation;
use oxiflipper_ui::{Area, Around, Card, Change, Choice, Door, Ending, Entry, Lead, Shown, Sight, Stays, Step, To};

mod asked;
mod edit;
pub mod facts;
mod finder;
mod folder;
mod folder_list;
mod gate;
mod heard;
mod held;
mod job;
mod lessons;
mod listen;
mod make;
mod name;
mod options;
mod pages;
mod part;
mod pictures;
mod pieces;
mod position;
mod recipes;
mod record;
mod repeater;
mod report;
mod say;
mod scenes;
mod sheet;
mod teach;
mod trouble;
mod way;
mod words;
mod work;

use asked::Asked;
use finder::Finder;
use folder::Folder;
pub use heard::Of;
use heard::Rows;
pub use held::{HeardWith, Hearing, Held, Kept, Moment};
pub use job::{
    CommandJob, Tools, begins, chooses, counts, decodes_for_program, does, drafts, encrypts_for_command, fails, finds,
    hears, hears_for_program, keeps_for_program, learns, listens_for_command, looks_for_command, looks_for_program,
    looks_inside, makes, makes_for_program, names, names_recording, opens, reads_for_program, records,
    records_for_program, saves, searches, sends_files_for_command, sends_for_command, sends_for_program, sets, settles,
    teaches, teaches_for_program, tells, tells_saved, tunes, work, writes_for_program,
};
pub use lessons::Course;
use lessons::Does;
use name::Offered;
pub use options::{
    Chosen, CounterStep, Each, FindAbove, Gps, GpsPins, Hertz, Loud, Modulation, Module, ModulePin, Options, Repeats,
    TellBy, WhenFull,
};
use part::{ASKED, Cut, Group, WAS_HEARD, any, has};
pub use recipes::{Brand, Given, Model, Numbers, Part, Recipe};
use record::Samples;
pub use report::{Again, Celsius, Gist, Page, Remembers, Report, Reports};
use sheet::{Few, Sheet};
use teach::{Clock, Stage};
use trouble::{Problem, Why};
use way::{About, For, Place, Screen, Sent, Way};
pub use work::{
    Burst, Changes, Counter, Fault, Finding, Found, Gives, Goes, Heard, How, Inside, Kind, Learning, List, ListEdit,
    Listening, Lists, Meaning, Opened, Origin, Recording, Repeating, Sending, Serial, Setting, Sky, Stream, Strongest,
    Tables, Wants, Watching, What, Where, Which, Work, Wrong,
};

/// Where `.sub` files are, here and in Momentum.
const FOLDER: &str = "/ext/subghz";
const ENDING: &str = ".sub";
/// The recording that has no name yet. It is still there after the device was off.
const DRAFT: &str = "/ext/subghz/.draft.sub";
/// What was heard, for the same reason.
const HEARD: &str = "/ext/subghz/.heard";

#[derive(Stays)]
pub struct Subghz {
    way: Way,
    /// How the radio is set, from the options of the last touch.
    radio: Radio,
    /// The part of the code that did something here last.
    on: u8,
    rows: Rows,
    /// The one of the heard ones that was chosen.
    heard: u8,
    path: Line,
    opened: Option<Opened>,
    /// What that is about, and whether it has to be read again.
    opened_of: Option<(About, u8)>,
    is_old: bool,
    scroll: Scroll,
    sheet: Sheet,
    /// The folder that is open, inside of the one of the area.
    inside: Inside,
    samples: Samples,
    finder: Finder,
    /// Used not long ago, the last one first.
    lately: [u32; 4],
    /// Nothing came for so long that something may be wrong.
    is_quiet: bool,
    /// How strong what it hears is right now, from 0 to 4.
    bars: u8,
    clock: Clock,
    hears_from: HearsFrom,
    /// None while the GPS is off, or before it said anything.
    sky: Option<Sky>,
    /// None until somebody looked for the radio outside.
    has_module: Option<bool>,
    /// The modulations of the person, once they were read.
    own: Few<Name, 8>,
    has_own: bool,
    /// What a program was told of the card.
    tables: Tables,
    /// What the last time left.
    waiting: Waiting,
    log: Log,
    /// A time before this one heard some of the list, maybe somewhere else.
    has_older: bool,
    goes_next: Option<Goes>,
    /// The card does not have all of the list.
    is_due: bool,
    /// Nobody sends right now, so the card can get that while the person wants to listen.
    rests: bool,
    /// What the repeater heard goes out now.
    repeats_now: bool,
    /// Nobody watches the GPS and the radio outside for this screen any more.
    is_unwatched: bool,
    why: Option<Why>,
    problem: Problem,
    /// How often a program's signal went out.
    sent: u32,
    /// So many seconds after it was used from the favorites, as the person chose, but never while it sends. 0 is not at all.
    closes_after: u8,
    /// Of what is open, as a program gets it.
    key: [u8; 8],
    which: Which,
}

/// The radio that hears.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum HearsFrom {
    Inside,
    Outside,
    /// The one inside, because the one outside went away.
    InsideAgain,
}

/// Where the list of what is heard is, beside the screen. One goes on from one listening to the next, also when the device
/// was off meanwhile, until the person begins another one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Log {
    /// The card may have one, which nobody read yet.
    Unread,
    /// The card has all of it.
    Kept,
    /// Nowhere, because no card takes it. It goes when the person leaves.
    NotKept,
    /// The person wants to begin another one.
    Over,
}

impl Log {
    /// Something has to be done with the card before anybody listens.
    const fn is_to_come(self) -> bool {
        matches!(self, Self::Unread | Self::Over)
    }
}

#[derive(Clone, Copy, Default, Stays)]
struct Waiting {
    /// So many signals that nobody saved.
    heard: u8,
    has_recording: bool,
    /// Whether that is how it is on the card.
    is_read: bool,
}

#[derive(Clone, Copy, Stays)]
enum GoesOn {
    Recording,
    Listening,
}

#[derive(Clone, Copy, Stays)]
struct Radio {
    /// To record and to repeat are set in the same way.
    listening: Listening,
    /// What a recording begins with.
    above: Option<Strength>,
    finding: Finding,
    watching: Watching,
    /// How often the repeater sends each one.
    each: u32,
    /// For so many seconds, when a program wants it to end.
    repeats_for: Option<u32>,
    limits: Limits,
    module: Module,
    gps: Gps,
    moves: CounterMoves,
    names_kind: bool,
}

impl Radio {
    fn of(options: &Options) -> Self {
        Self {
            listening: Listening::of(options),
            above: options.above.strength(),
            finding: Finding::of(options),
            watching: Watching::of(options),
            each: options.repeat_each.times(),
            repeats_for: None,
            limits: options.limits(),
            module: options.module,
            gps: options.gps,
            moves: options.counter_step.step(),
            names_kind: options.name_by_kind,
        }
    }

    const fn recording(&self, after: Option<u32>) -> Recording {
        Recording { setting: self.listening.setting, above: self.above, after }
    }

    const fn repeating(&self) -> Repeating {
        // What it hears would be heard twice.
        let setting = self.listening.setting.silent();
        let (hop, each) = (self.listening.hop, self.each);
        Repeating { setting, hop, each, limits: self.limits, seconds: self.repeats_for }
    }
}

impl Default for Subghz {
    fn default() -> Self {
        Self::new(Place::new(Screen::Signals), &Options::default())
    }
}

impl Subghz {
    fn new(first: Place, options: &Options) -> Self {
        Self {
            way: Way::new(first),
            radio: Radio::of(options),
            on: 0,
            rows: Rows::default(),
            heard: 0,
            path: Line::default(),
            opened: None,
            opened_of: None,
            is_old: false,
            scroll: Scroll::default(),
            sheet: Sheet::Nothing,
            inside: Inside::default(),
            samples: Samples::default(),
            finder: Finder::default(),
            lately: [433_920_000, 868_350_000, 315_000_000, 434_420_000],
            is_quiet: false,
            bars: 0,
            clock: Clock::default(),
            hears_from: HearsFrom::Inside,
            sky: None,
            has_module: None,
            own: Few::default(),
            has_own: false,
            tables: Tables::default(),
            waiting: Waiting::default(),
            log: Log::Unread,
            has_older: false,
            goes_next: None,
            is_due: false,
            rests: false,
            repeats_now: false,
            is_unwatched: false,
            why: None,
            problem: Problem::nothing(),
            sent: 0,
            closes_after: 0,
            key: [0; 8],
            which: Which::Key(oxiflipper_ports::codes::Key::Ok),
        }
    }

    /// The screen that a file opens on.
    fn file(&mut self, path: &str) -> Option<Screen> {
        // Two files have no name, and screens of their own.
        Some(match path {
            HEARD => Screen::Listen { is_on: false },
            DRAFT => Screen::Recorded,
            _ => {
                self.path = Line::whole(path)?;
                Screen::Gate
            }
        })
    }

    fn screen(&self) -> Screen {
        self.way.top().screen
    }

    /// Whether the screen that is on goes by itself. What the person opened from there stays.
    fn closes(&self) -> bool {
        self.closes_after > 0 && self.way.is_first()
    }

    fn row(&self) -> usize {
        self.way.top().row.into()
    }

    fn go(&mut self, screen: Screen) -> Step {
        self.go_to(Place::new(screen))
    }

    /// Opens the list, on the newest of what is in it when it listens.
    fn go_listen(&mut self, is_on: bool) -> Step {
        let count = self.rows.count(Of::Air);
        if count == 0 {
            self.log = Log::Unread;
        }
        let place = Place::new(Screen::Listen { is_on });
        self.go_to(if is_on { place.on_row(count.saturating_sub(1)) } else { place })
    }

    fn go_to(&mut self, place: Place) -> Step {
        self.scroll = Scroll::default();
        self.is_unwatched = false;
        self.way.push(place);
        Change::Opened.into()
    }

    /// Goes back by one screen, or out of the area.
    fn leave(&mut self) -> Step {
        self.scroll = Scroll::default();
        (self.is_unwatched, self.waiting.is_read) = (false, false);
        if self.screen() == Screen::Folder {
            self.go_up();
        }
        if !self.way.pop() {
            return Step::Leave;
        }
        self.check_old();
        Change::Returned.into()
    }

    /// Goes back to where the thing on the screen came from: a list, or out of the area.
    fn leave_thing(&mut self) -> Step {
        let is_list = |screen| {
            matches!(
                screen,
                Screen::Listen { .. } | Screen::Decode { .. } | Screen::Repeated | Screen::Folder | Screen::Signals
            )
        };
        self.waiting.is_read = false;
        // The list itself may be on top.
        if self.way.pop() && self.way.pop_to(is_list) { Change::Returned.into() } else { Step::Leave }
    }

    /// None for a new remote that has no numbers yet.
    fn what(&self, about: About) -> Option<What> {
        Some(match about {
            About::Heard => What::Heard(self.heard),
            About::File => What::File(self.path.clone()),
            About::Draft => What::Draft,
            About::New => {
                let (model, numbers) = self.making()?;
                What::New { model, numbers: numbers? }
            }
        })
    }

    /// What the screen shows the facts of.
    fn about(&self) -> Option<About> {
        self.screen().about().filter(|about| *about != About::New)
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
    fn count<C: Cut>(&self) -> usize {
        match self.screen().group() {
            Group::Start | Group::List | Group::NewList | Group::Found | Group::Inside | Group::Repeated
                if const { any::<C>(WAS_HEARD) } =>
            {
                self.heard_rows()
            }
            Group::Finder if const { has::<C>(Group::Finder) } => self.finder_rows(),
            Group::Repeater => repeater::OPTIONS,
            Group::Names if const { has::<C>(Group::Names) } => self.name_rows(),
            Group::Details | Group::Counter if const { any::<C>(&[Group::Details, Group::Counter]) } => {
                self.edit_rows()
            }
            Group::New if const { has::<C>(Group::New) } => self.make_rows(),
            Group::Lesson if const { has::<C>(Group::Lesson) } => self.teach_rows(),
            Group::Record | Group::Recorded if const { any::<C>(&[Group::Record, Group::Recorded]) } => {
                self.record_rows()
            }
            Group::Saved => self.sheet.folder().map_or(0, Folder::rows),
            Group::Options | Group::Frequency | Group::Radio | Group::Lists => self.page_rows::<C>(),
            _ => 0,
        }
    }

    /// OK, on a screen that it does something on.
    fn press<C: Cut>(&mut self, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        match self.screen().group() {
            Group::Start | Group::List | Group::NewList | Group::Found | Group::Inside | Group::Repeated
                if const { any::<C>(WAS_HEARD) } =>
            {
                self.press_heard::<C>(touch, around)
            }
            Group::Finder if const { has::<C>(Group::Finder) } => self.press_finder(around.options),
            Group::Repeater if const { has::<C>(Group::Repeater) } => self.press_repeater(around.options),
            Group::Names if const { has::<C>(Group::Names) } => self.press_name(around),
            Group::New if const { has::<C>(Group::New) } => self.press_make(around.options),
            Group::Lesson if const { has::<C>(Group::Lesson) } => self.press_teach(around.options),
            Group::Gate if const { has::<C>(Group::Gate) } => self.press_gate(),
            Group::Details if const { has::<C>(Group::Details) } => self.press_edit(around),
            Group::Position if const { has::<C>(Group::Position) } => self.press_position(around.options),
            Group::Counter if const { has::<C>(Group::Counter) } => self.press_counter(),
            Group::Record | Group::Recorded if const { any::<C>(&[Group::Record, Group::Recorded]) } => {
                self.press_record(around)
            }
            Group::Saved if const { has::<C>(Group::Saved) } => self.press_folder(touch),
            Group::Options | Group::Frequency | Group::Radio | Group::Lists => self.press_page::<C>(around),
            Group::Trouble if const { has::<C>(Group::Trouble) } => self.press_trouble(around.options),
            _ => Change::Stay.into(),
        }
    }

    /// An arrow, where it does more than go through the rows.
    fn arrow<C: Cut>(&mut self, key: Key, touch: Touch, around: &mut Around<'_, '_, Options>) -> Option<Step> {
        let is_press = matches!(touch, Touch::Press(_));
        match (self.screen(), key) {
            (Screen::Listen { .. }, _) if const { has::<C>(Group::List) } && self.log.is_to_come() => {
                Some(Change::Stay.into())
            }
            (Screen::Listen { is_on: true }, _) if const { has::<C>(Group::List) } && self.rows.count(Of::Air) == 0 => {
                match key {
                    // Whoever comes back listens anew, and has the options again.
                    Key::Down if is_press && self.is_quiet => {
                        self.is_quiet = false;
                        Some(self.go(Screen::Analyzer { is_on: true }))
                    }
                    Key::Down if is_press => Some(self.go(Screen::Options)),
                    Key::Right if is_press => Some(self.go_record()),
                    _ => Some(Change::Stay.into()),
                }
            }
            (Screen::Gate, _) if const { has::<C>(Group::Gate) } && is_press => self.turn_gate(key),
            (Screen::Found, _) if const { has::<C>(Group::Found) } && is_press => {
                self.turn_found(key, around.settings())
            }
            (Screen::Teach(stage), _) if const { has::<C>(Group::Lesson) } && stage.does() != Does::Chooses => {
                Some(self.turn_teach(stage, key, is_press))
            }
            (Screen::Record, Key::Down) if is_press => Some(self.go(Screen::RecordOptions)),
            (Screen::Analyzer { is_on }, _) if const { has::<C>(Group::Finder) } => {
                Some(if is_press { self.turn_finder(is_on, key) } else { Change::Stay.into() })
            }
            (Screen::Repeater { is_on }, _) => match key {
                Key::Down if is_press && !is_on => Some(self.go(Screen::RepeaterOptions)),
                _ => Some(Change::Stay.into()),
            },
            // It has many steps, so it goes on while the key is down.
            (Screen::FinderOptions, Key::Left | Key::Right)
                if const { has::<C>(Group::Finder) } && !matches!(touch, Touch::Hold(_)) =>
            {
                Some(self.change_finder(key, is_press, around.options))
            }
            (Screen::RepeaterOptions, Key::Left | Key::Right) if const { has::<C>(Group::Repeater) } && is_press => {
                self.change_repeater(key, around.options)
            }
            (Screen::Position(about), _) if const { has::<C>(Group::Position) } => {
                Some(if is_press { self.turn_position(about, key) } else { Change::Stay.into() })
            }
            (Screen::Details(_) | Screen::Places(_) | Screen::Fault | Screen::Bands, _) => {
                self.scroll.touch(touch);
                Some(Change::Stay.into())
            }
            (Screen::TypeFrequency(_), _) if const { has::<C>(Group::Frequency) } => {
                if let Some(dial) = self.sheet.dial_mut() {
                    dial.press(key);
                }
                Some(Change::Moved.into())
            }
            (Screen::Options | Screen::RecordOptions | Screen::Radio, Key::Left | Key::Right)
                if const { any::<C>(&[Group::Options, Group::Record, Group::Radio]) } && is_press =>
            {
                self.change_option::<C>(key, around)
            }
            _ => None,
        }
    }

    /// Takes the sending or the listening away that the screen has now, and says whether there was any.
    fn quiet(&mut self) -> bool {
        let top = self.way.top_mut();
        if top.sent.is_going() {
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

    /// On this screen or under it, whenever the screen does not need the radio for something else.
    fn goes_on(&self) -> Option<GoesOn> {
        match self.screen() {
            // What it shows is not disturbed by the same remote, and the radio is free to look again.
            Screen::Analyzer { .. } | Screen::Others | Screen::FinderOptions => None,
            _ if self.has_record() => Some(GoesOn::Recording),
            _ if self.is_listening() && !self.log.is_to_come() => Some(GoesOn::Listening),
            _ => None,
        }
    }

    /// It waits for the GPS, and hears the remotes meanwhile.
    fn listens(&self) -> Signal {
        let is_without_place = self.radio.listening.gps.is_some() && self.here().is_none();
        if is_without_place { Signal::Waiting } else { Signal::Working }
    }

    /// The modulation after this one, or the one before it: ours, and then those of the person.
    fn next_modulation(&self, now: Chosen, is_next: bool) -> Chosen {
        let own = || self.own.all().iter().copied().map(Chosen::Own);
        let all = || Modulation::ALL.iter().copied().map(Chosen::Ours).chain(own());
        let count = all().count();
        let at = match (all().position(|other| other == now), is_next) {
            (Some(at), true) => (at + 1) % count,
            (None, true) => 0,
            (at, false) => at.unwrap_or(0).checked_sub(1).unwrap_or(count - 1),
        };
        all().nth(at).unwrap_or(now)
    }

    /// As the options of the radio want it.
    fn sending(&self, what: What, which: Which, how: How) -> Sending {
        let Radio { listening: Listening { setting: Setting { antenna, copies, .. }, .. }, moves, limits, .. } =
            self.radio;
        Sending { what, which, how, seed: None, moves, limits, antenna, copies }
    }

    /// Whether this screen has a recording, and it goes out.
    fn is_sending_recording(&self) -> bool {
        let is_recording = self.facts().is_some_and(|opened| matches!(opened.kind, Kind::Recording { .. }));
        self.way.top().sent.is_going() && (is_recording || self.screen() == Screen::Recorded)
    }

    /// The file that the person knows by this name.
    fn title(&self) -> Line {
        Line::of(name_of(self.path.as_str()))
    }

    /// Something was read, or could not be.
    fn over<C: Cut>(&mut self, work: &Work, ending: Ending) -> Step {
        let failure = match ending {
            Ending::Failed(code) => Some(code),
            Ending::Done | Ending::Stopped => None,
        };
        if const { any::<C>(ASKED) }
            && let Screen::Asked(asked) = self.screen()
        {
            return self.was_done::<C>(asked, failure);
        }
        match work {
            Work::Listen(_) if const { has::<C>(Group::Listening) } => match failure {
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
                    self.fail(Problem::radio(self.why.as_ref(), code))
                }
                _ => Change::Stay.into(),
            },
            Work::Record(_) if const { has::<C>(Group::Recording) } => self.recorded(failure),
            Work::Decode { .. } if const { has::<C>(Group::Inside) } => {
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
            Work::Open { what } if const { any::<C>(&[Group::OpensHeard, Group::OpensFile]) } => match failure {
                Some(code) => self.did_not_open(what, code),
                None => Change::Moved.into(),
            },
            Work::Send(_) if const { any::<C>(&[Group::SendsHeard, Group::SendsFile]) } => self.was_sent(failure),
            Work::Learn(_) | Work::Others { .. } if const { any::<C>(&[Group::Learns, Group::LooksForCopies]) } => {
                self.was_taught(work, failure)
            }
            Work::Settle { .. } if const { has::<C>(Group::Settles) } => {
                (self.is_due, self.rests) = (false, false);
                let Some(code) = failure else { return Change::Moved.into() };
                // It would fail again after the next signal.
                self.quiet();
                self.card_trouble(code).unwrap_or(Change::Moved.into())
            }
            Work::Recall if const { has::<C>(Group::Recalls) } => {
                if failure.is_some() || ending == Ending::Stopped {
                    self.rows.forget_all(Of::Air);
                }
                if ending == Ending::Stopped {
                    return Change::Stay.into();
                }
                self.log = if failure.is_some() { Log::NotKept } else { Log::Kept };
                let count = self.rows.count(Of::Air);
                self.has_older = count > 0;
                let is_on = self.is_listening();
                if is_on {
                    self.way.top_mut().row = count.saturating_sub(1) as u8;
                }
                // To listen needs no card, and the screen says what comes of that.
                if is_on || count > 0 {
                    return Change::Moved.into();
                }
                // Somebody took the card out, or the file away.
                self.fail_instead(match failure {
                    Some(code) => Problem::file(words::DOES_NOT_OPEN, code),
                    None => Problem::nothing_heard(),
                })
            }
            Work::StartOver if const { has::<C>(Group::Recalls) } => {
                if ending != Ending::Stopped {
                    self.log = if failure.is_some() { Log::NotKept } else { Log::Kept };
                }
                Change::Moved.into()
            }
            Work::Remove(at) if const { has::<C>(Group::Removes) } => {
                if ending != Ending::Stopped {
                    self.forget(*at);
                }
                Change::Moved.into()
            }
            Work::LookBack if const { has::<C>(Group::Start) } => {
                // Without a card there is nothing to offer from it.
                let is_known = self.waiting.is_read && failure.is_none();
                self.waiting = Waiting { is_read: true, ..if is_known { self.waiting } else { Waiting::default() } };
                Change::Stay.into()
            }
            Work::Find(_) if const { has::<C>(Group::Finder) } => match failure {
                _ if self.screen() != (Screen::Analyzer { is_on: true }) => Change::Stay.into(),
                Some(code) => self.fail_instead(Problem::radio(self.why.as_ref(), code)),
                None => self.end_search(),
            },
            Work::Repeat(_) if const { has::<C>(Group::Repeater) } => self.repeated(failure),
            Work::Watch(_) if const { any::<C>(&[Group::Radio, Group::Position]) } => {
                self.is_unwatched = true;
                Change::Stay.into()
            }
            Work::Roll { .. } if const { has::<C>(Group::New) } => self.was_rolled(failure),
            Work::LookForNames { .. } if const { has::<C>(Group::LooksForNames) } => {
                if self.offered().is_none() {
                    self.set_offered(Offered::default());
                }
                Change::Stay.into()
            }
            Work::Save { .. } if const { has::<C>(Group::Names) } => self.was_saved::<C>(failure),
            Work::Change { .. } if const { has::<C>(Group::Counter) } => self.was_changed(failure),
            Work::List { .. } if const { has::<C>(Group::Saved) } => self.was_listed(failure),
            Work::ReadRegion if const { has::<C>(Group::Radio) } => {
                if self.sheet.region().is_none() {
                    self.sheet = Sheet::no_region();
                }
                Change::Moved.into()
            }
            // Nobody wants the recording that comes after it any more.
            Work::ReadOwn if matches!((ending, self.screen()), (Ending::Stopped, Screen::Record)) => self.leave(),
            Work::ReadOwn => {
                self.has_own = true;
                Change::Moved.into()
            }
            Work::ReadLists if const { any::<C>(&[Group::Lists, Group::Frequency]) } => {
                if self.sheet.lists().is_none() {
                    self.sheet.set_lists(Lists::NONE);
                }
                Change::Moved.into()
            }
            Work::ChangeLists(edit) if const { has::<C>(Group::Lists) } => self.were_changed(*edit, failure),
            // Only a program asks for the others, or they are of another part.
            _ => Change::Stay.into(),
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
            Entry { name: "analyzer", words: words::FREQUENCY },
            Entry { name: "new.brand", words: make::NEW },
            Entry { name: "saved", words: words::SAVED_ONES },
            Entry { name: "radio", words: words::RADIO },
            Entry { name: "repeater", words: words::REPEATER },
        ],
        files: &[ENDING],
        operations: asked::OPERATIONS,
        guests: &[],
    };
    const PARTS: u8 = part::COUNT;
    const LEADS: &'static [(Lead, u8)] = part::LEADS;
    /// When a name is taken, whatever is open says which one is free.
    const ENDS_ELSEWHERE: &'static [Operation] = &[Operation::SubghzCreate, Operation::SubghzEncrypt];
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn part(&self) -> u8 {
        self.part_of_screen()
    }

    fn code(part: u8) -> &'static dyn Door<Self> {
        part::door(part)
    }

    fn retreat(&mut self, _: &mut Around<'_, '_, Options>) -> bool {
        self.go_back_without_it()
    }

    /// This and the ones below are for whoever has all of the code.
    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        Self::code(self.part()).open(self, to, around)
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        Self::code(self.part()).show(self, to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        Self::code(self.part()).touch(self, touch, is_ok, around)
    }

    fn is_unsaved(&self) -> bool {
        Self::code(self.part()).is_unsaved(self)
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::each(give);
    }
}
