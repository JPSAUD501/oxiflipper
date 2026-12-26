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

use oxiflipper_design::{Icon, Key, Line, Scroll, Signal, Touch, leap};
use oxiflipper_ports::codes::{Name, Step as CounterMoves, Strength};
use oxiflipper_ports::{Limits, Region};
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_ui::{
    Answer, Area, Around, At, Card, Change, Choice, End, Ending, Entry, Nature, Returned, Says, Shown, Sight, Spot,
    Step, To, Told,
};

mod asked;
mod edit;
mod facts;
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
mod pictures;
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
use heard::{Row, Rows};
pub use held::{Hearing, Held, Kept, Moment};
pub use job::{Tools, work};
use lessons::Does;
pub use options::{
    Chosen, CounterStep, Each, FindAbove, Gps, GpsPins, Hertz, Loud, Modulation, Module, ModulePin, Options, Repeats,
    TellBy, WhenFull,
};
pub use recipes::{Brand, Given, Model, Numbers, Part, Recipe};
use record::Samples;
pub use report::{Celsius, Gist, Page, Report, Reports};
use sheet::{Few, Sheet};
use teach::{Clock, Stage};
use trouble::{Problem, Why};
use way::{About, For, Place, Screen, Sent, Way};
pub use work::{
    Changes, Counter, Fault, Finding, Found, Heard, How, Inside, Kind, Learning, List, ListEdit, Listening, Lists,
    Meaning, Opened, Origin, Recording, Repeating, Sending, Serial, Setting, Sky, Strongest, Tables, Wants, Watching,
    What, Where, Which, Work, Wrong,
};

/// Where `.sub` files are, here and in Momentum.
const FOLDER: &str = "/ext/subghz";
const ENDING: &str = ".sub";
/// The recording that has no name yet. It is still there after the device was off.
const DRAFT: &str = "/ext/subghz/.draft.sub";
/// What the last listening heard, for the same reason.
const HEARD: &str = "/ext/subghz/.heard";

const STAY: Step = Step::Here(Change::Stay);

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
    sheet: Sheet,
    /// The folder that is open, inside of the one of the area.
    inside: Inside,
    samples: Samples,
    finder: Finder,
    /// Used not long ago, the last one first.
    lately: [u32; 4],
    /// Nothing came for so long that something may be wrong.
    is_quiet: bool,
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
    from_card: FromCard,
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum HearsFrom {
    Inside,
    Outside,
    /// The one inside, because the one outside went away.
    InsideAgain,
}

/// Whether the list is what the last time heard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FromCard {
    No,
    /// Nobody read it yet.
    Wanted,
    Read,
}

#[derive(Clone, Copy, Default)]
struct Waiting {
    /// So many signals that nobody saved.
    heard: u8,
    has_recording: bool,
    /// Whether that is how it is on the card.
    is_read: bool,
}

#[derive(Clone, Copy)]
enum GoesOn {
    Recording,
    Listening,
}

#[derive(Clone, Copy)]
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
        let setting = Setting { has_sound: false, ..self.listening.setting };
        let (hop, each) = (self.listening.hop, self.each);
        Repeating { setting, hop, each, limits: self.limits, seconds: self.repeats_for }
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
            sheet: Sheet::Nothing,
            inside: Inside::default(),
            samples: Samples::default(),
            finder: Finder::default(),
            lately: [433_920_000, 868_350_000, 315_000_000, 434_420_000],
            is_quiet: false,
            clock: Clock::default(),
            hears_from: HearsFrom::Inside,
            sky: None,
            has_module: None,
            own: Few::default(),
            has_own: false,
            tables: Tables::default(),
            waiting: Waiting::default(),
            from_card: FromCard::No,
            repeats_now: false,
            is_unwatched: false,
            why: None,
            problem: Problem::NOTHING,
            sent: 0,
            closes_after: 0,
            key: [0; 8],
            which: Which::Key(oxiflipper_ports::codes::Key::Ok),
        }
    }

    fn file(path: &str, options: &Options) -> Option<Self> {
        // Two files have no name, and screens of their own.
        Some(match path {
            HEARD => {
                let first = Place::new(Screen::Listen { is_on: false });
                Self { from_card: FromCard::Wanted, ..Self::new(first, options) }
            }
            DRAFT => Self::new(Place::new(Screen::Recorded), options),
            _ => Self { path: Line::whole(path)?, ..Self::new(Place::new(Screen::Gate), options) },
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
    fn count(&self) -> usize {
        match self.screen() {
            Screen::Signals => self.signals().count(),
            Screen::Repeated => self.rows.count(Of::Repeated),
            Screen::Others => self.finder.finds().count(),
            Screen::FinderOptions => finder::OPTIONS,
            Screen::RepeaterOptions => repeater::OPTIONS,
            Screen::Listen { is_on: false } if self.from_card == FromCard::Wanted => 0,
            Screen::Listen { is_on } => {
                let count = self.rows.count(Of::Air);
                if is_on || count == 0 { count } else { count + listen::AFTER.len() }
            }
            Screen::Decode { .. } => self.rows.count(Of::Recording),
            Screen::Found => 3,
            Screen::Names(about) => self.names(about).count(),
            Screen::Edit(about) => self.edits(about).count(),
            Screen::Makers => <Brand as Choice>::ALL.len(),
            Screen::Kinds(brand) => brand.models().len() + usize::from(brand.asks_for_frequency()),
            Screen::Numbers => self.parts().len() + 1,
            Screen::Made(_) => 2,
            Screen::Teaches(_) | Screen::TeachWarning(_) | Screen::Teach(_) | Screen::Worked(_) => self.teach_rows(),
            Screen::Counter => 2,
            Screen::Moves => self.ways().len(),
            Screen::Recorded => 3,
            Screen::More => record::More::ALL.len(),
            Screen::RecordOptions => record::OPTIONS,
            Screen::Folder => self.sheet.folder().map_or(0, Folder::rows),
            Screen::Options => pages::ListenOption::ALL.len(),
            Screen::Ignore => Options::GROUPS,
            Screen::Frequency(of) => self.frequencies(of).count(),
            Screen::AllFrequencies(_) => self.all_frequencies().count(),
            Screen::Reset => 2,
            Screen::Radio => self.radio_options().count(),
            Screen::Region => pages::RegionRow::ALL.len(),
            Screen::Lists => 4,
            Screen::OwnFrequency(..) => pages::OWN,
            Screen::Own(list) => 1 + self.sheet.lists().map_or(0, |lists| lists.of(list).len()),
            _ => 0,
        }
    }

    /// OK, on a screen that it does something on.
    fn press(&mut self, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        match self.screen() {
            Screen::Signals
            | Screen::Listen { .. }
            | Screen::Found
            | Screen::Removed
            | Screen::Decode { .. }
            | Screen::Repeated => self.press_heard(touch, around),
            Screen::Analyzer { .. } | Screen::Others | Screen::FinderOptions => self.press_finder(around.options),
            Screen::Repeater { .. } | Screen::RepeaterOptions => self.press_repeater(around.options),
            Screen::Names(_) | Screen::TypeName(_) => self.press_name(touch, around),
            Screen::Makers | Screen::Kinds(_) | Screen::NoKeys | Screen::Numbers | Screen::Made(_) => {
                self.press_make(around.options)
            }
            Screen::Teaches(_)
            | Screen::TeachWarning(_)
            | Screen::Teach(_)
            | Screen::Worked(_)
            | Screen::DidNotWork(_) => self.press_teach(around.options),
            Screen::TypeNumber(_) => self.type_on(touch, true, around),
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
            | Screen::OwnFrequency(..)
            | Screen::RemovedFrequency(..) => self.press_page(around),
            Screen::Refused | Screen::Broken | Screen::Problem => self.press_trouble(around.options),
            Screen::Position(_) => self.press_position(around.options),
            Screen::Saving(_)
            | Screen::Saved
            | Screen::Taught
            | Screen::Changing(_)
            | Screen::Places(_)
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
                // Whoever comes back listens anew, and has the options again.
                Key::Down if is_press && self.is_quiet => {
                    self.is_quiet = false;
                    Some(self.go(Screen::Analyzer { is_on: true }))
                }
                Key::Down if is_press => Some(self.go(Screen::Options)),
                Key::Right if is_press => Some(self.go_record()),
                _ => Some(Change::Stay.into()),
            },
            (Screen::Gate, _) if is_press => self.turn_gate(key),
            (Screen::Found, _) if is_press => self.turn_found(key, around.settings()),
            (Screen::Teach(stage), _) if stage.does() != Does::Chooses => Some(self.turn_teach(stage, key, is_press)),
            (Screen::Record, Key::Down) if is_press => Some(self.go(Screen::RecordOptions)),
            (Screen::Analyzer { is_on }, _) => Some(if is_press { self.turn_finder(is_on, key) } else { STAY }),
            (Screen::Repeater { is_on }, _) => match key {
                Key::Down if is_press && !is_on => Some(self.go(Screen::RepeaterOptions)),
                _ => Some(STAY),
            },
            // It has many steps, so it goes on while the key is down.
            (Screen::FinderOptions, Key::Left | Key::Right) if !matches!(touch, Touch::Hold(_)) => {
                Some(self.change_finder(key, is_press, around.options))
            }
            (Screen::RepeaterOptions, Key::Left | Key::Right) if is_press => self.change_repeater(key, around.options),
            (Screen::Position(about), _) => Some(if is_press { self.turn_position(about, key) } else { STAY }),
            (Screen::Details(_) | Screen::Places(_) | Screen::Fault | Screen::Bands, _) => {
                self.scroll.touch(touch);
                Some(Change::Stay.into())
            }
            (Screen::TypeFrequency(_), _) => {
                if let Some(dial) = self.sheet.dial_mut() {
                    dial.press(key);
                }
                Some(Change::Moved.into())
            }
            (Screen::TypeName(_) | Screen::TypeCounter | Screen::TypeNumber(_), _) => {
                Some(self.type_on(touch, false, around))
            }
            (Screen::Options | Screen::RecordOptions | Screen::Radio, Key::Left | Key::Right) if is_press => {
                self.change_option(key, around)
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
            _ if self.is_listening() => Some(GoesOn::Listening),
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
        let Radio { moves, limits, module, .. } = self.radio;
        Sending { what, which, how, seed: None, moves, limits, antenna: module.antenna() }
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
            Work::Learn(_) | Work::Others { .. } => self.was_taught(work, failure),
            Work::Recall => {
                self.from_card = FromCard::Read;
                if self.rows.count(Of::Air) > 0 {
                    return Change::Moved.into();
                }
                // Somebody took the card out, or the file away.
                self.fail_instead(match failure {
                    Some(code) => Problem::file(words::DOES_NOT_OPEN, code),
                    None => Problem::nothing_heard(),
                })
            }
            Work::LookBack => {
                // Without a card there is nothing to offer from it.
                let is_known = self.waiting.is_read && failure.is_none();
                self.waiting = Waiting { is_read: true, ..if is_known { self.waiting } else { Waiting::default() } };
                Change::Stay.into()
            }
            Work::Find(_) => match failure {
                _ if self.screen() != (Screen::Analyzer { is_on: true }) => STAY,
                Some(_) => self.fail_instead(Problem::radio(self.why.as_ref())),
                None => self.end_search(),
            },
            Work::Repeat(_) => self.repeated(failure),
            Work::Watch(_) => {
                self.is_unwatched = true;
                STAY
            }
            Work::Roll { .. } => self.was_rolled(failure),
            Work::LookForNames => {
                if self.taken().is_none() {
                    self.set_taken(0);
                }
                Change::Stay.into()
            }
            Work::Save { .. } => self.was_saved(failure),
            Work::Change { .. } => self.was_changed(failure),
            Work::List { .. } => self.was_listed(failure),
            Work::ReadRegion => {
                if self.sheet.region().is_none() {
                    self.sheet = Sheet::NO_REGION;
                }
                Change::Moved.into()
            }
            // Nobody wants the recording that comes after it any more.
            Work::ReadOwn if matches!((ending, self.screen()), (Ending::Stopped, Screen::Record)) => self.leave(),
            Work::ReadOwn => {
                self.has_own = true;
                Change::Moved.into()
            }
            Work::ReadLists => {
                if self.sheet.lists().is_none() {
                    self.sheet.set_lists(Lists::NONE);
                }
                Change::Moved.into()
            }
            Work::ChangeLists(edit) => self.were_changed(*edit, failure),
            // Only a program asks for these.
            Work::RecordTo { .. }
            | Work::Make { .. }
            | Work::Keep { .. }
            | Work::Create { .. }
            | Work::LookForKeys(_)
            | Work::Encrypt { .. } => Change::Stay.into(),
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
                let mut area = Self::new(Place::new(Screen::Signals), options);
                area.way.top_mut().row = row.unwrap_or(0).min(area.count() - 1) as u8;
                Some(area)
            }
            To::Screen(At { entry: "listen", .. }) => new(Screen::Listen { is_on: true }),
            To::Screen(At { entry: "record", .. }) => new(Screen::Record),
            To::Screen(At { entry: "analyzer", .. }) => new(Screen::Analyzer { is_on: true }),
            To::Screen(At { entry: "new.brand", .. }) => Some(Self::new(Self::makers(options), options)),
            To::Screen(At { entry: "saved", .. }) => new(Screen::Folder),
            To::Screen(At { entry: "radio", row, .. }) => {
                let mut area = Self::new(Place::new(Screen::Radio), options);
                area.way.top_mut().row = row.unwrap_or(0).min(area.count() - 1) as u8;
                Some(area)
            }
            To::Screen(At { entry: "repeater", .. }) => new(Screen::Repeater { is_on: false }),
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) => Self::file(path, options),
            To::Use(path) => {
                let mut area = Self::file(path, options)?;
                area.way = Way::new(Place::new(Screen::Gate).sending());
                area.closes_after = around.settings().files.closes_after.get() as u8;
                Some(area)
            }
            To::Screen(_) | To::Errand(_) => None,
        }
    }

    fn nature(&self) -> Nature {
        let place = self.way.top();
        let is_empty = self.rows.count(Of::Air) == 0;
        let says = match (place.sent, place.screen) {
            _ if self.is_sending_recording() => Says::Signal(Signal::Sending),
            (Sent::Now(_) | Sent::ToItsEnd, _) => Says::SendingWhileHeld,
            (_, Screen::Listen { is_on: true }) => Says::Signal(self.listens()),
            (_, Screen::Decode { is_on: true } | Screen::Record | Screen::Analyzer { is_on: true }) => {
                Says::Signal(Signal::Working)
            }
            (Sent::Nothing, Screen::Teach(stage)) if stage.hears() => Says::Signal(Signal::Working),
            (Sent::Done, Screen::Teach(stage)) if stage.hears() || stage.waits().is_some() => {
                Says::Signal(Signal::Done)
            }
            // Also while it waits, because it sends without another key.
            (
                _,
                Screen::Repeater { is_on: true }
                | Screen::Asked(Asked::Send { .. } | Asked::Tell { .. } | Asked::Repeat),
            ) => Says::Signal(Signal::Sending),
            (_, Screen::Asked(_)) => Says::Signal(Signal::Working),
            (
                _,
                Screen::Found | Screen::Recorded | Screen::Saved | Screen::Made(_) | Screen::Taught | Screen::Done(_),
            ) => Says::Signal(Signal::Done),
            (_, Screen::Broken | Screen::Refused | Screen::Problem) => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match (place.sent, place.screen) {
            (_, Screen::Teach(stage)) => self.end_of_stage(stage),
            (Sent::Nothing | Sent::Done, Screen::Gate) if self.closes() => {
                Some(End::Screen(u32::from(self.closes_after) * 1000))
            }
            (Sent::Done, _) => Some(End::Mark(1000)),
            (_, Screen::Saved | Screen::Taught | Screen::Done(_)) => Some(End::Screen(1000)),
            (_, Screen::Removed | Screen::RemovedFrequency(..)) => Some(End::Screen(4000)),
            (Sent::Nothing, Screen::Listen { is_on: true }) if is_empty && !self.is_quiet => Some(End::Mark(20_000)),
            _ => None,
        };
        let is_awaited = matches!(
            place.screen,
            Screen::Asked(_) | Screen::Decode { is_on: true } | Screen::Repeater { is_on: true }
        ) || self.is_sending_recording()
            || matches!((place.sent, place.screen), (Sent::Nothing, Screen::Teach(stage)) if stage.hears() || stage.waits().is_some());
        let keeps = self.goes_on().map(|goes_on| match goes_on {
            GoesOn::Recording => Signal::Working,
            GoesOn::Listening => self.listens(),
        });
        Nature { says, end, is_awaited, stays_open: keeps.is_some(), keeps, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Signals | Screen::Listen { .. } | Screen::Found | Screen::Removed | Screen::Decode { .. } => {
                self.show_heard(to, sight);
            }
            Screen::Analyzer { .. } | Screen::Others | Screen::FinderOptions => self.show_finder(to, sight),
            Screen::Repeater { .. } | Screen::RepeaterOptions => self.show_repeater(to, sight),
            Screen::Repeated => self.show_repeated(to, sight),
            Screen::Position(about) => self.show_position(about, to, sight),
            Screen::Places(about) => self.show_places(about, to, sight),
            Screen::Names(_) | Screen::TypeName(_) | Screen::Saving(_) | Screen::Saved => self.show_name(to, sight),
            Screen::Makers
            | Screen::Kinds(_)
            | Screen::NoKeys
            | Screen::Numbers
            | Screen::TypeNumber(_)
            | Screen::Made(_) => self.show_make(to, sight),
            Screen::Teaches(_)
            | Screen::TeachWarning(_)
            | Screen::Teach(_)
            | Screen::Worked(_)
            | Screen::Taught
            | Screen::DidNotWork(_) => self.show_teach(to, sight),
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
            | Screen::OwnFrequency(..)
            | Screen::ChangingLists(_)
            | Screen::RemovedFrequency(..) => self.show_page(to, sight),
            Screen::Broken | Screen::Fault | Screen::Refused | Screen::Problem => self.show_trouble(to, sight),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        self.clock.now = around.now;
        let is_typing = matches!(self.screen(), Screen::TypeName(_) | Screen::TypeCounter | Screen::TypeNumber(_));
        let step = match touch {
            _ if is_typing => self.type_on(touch, is_ok, around),
            Touch::Release(key) => {
                let is_it = matches!(self.way.top().sent, Sent::Now(sent) if gate::key_of(sent) == key);
                if !is_it {
                    return Change::Stay.into();
                }
                if let Screen::Teach(stage) = self.screen() {
                    return self.let_go_of(stage);
                }
                if self.is_sending_recording() {
                    self.way.top_mut().sent = Sent::ToItsEnd;
                    return Change::Stay.into();
                }
                self.way.top_mut().sent = Sent::Done;
                self.is_old = true;
                Change::Moved.into()
            }
            _ if is_ok => self.press(touch, around),
            Touch::Press(Key::Back) => match self.screen() {
                Screen::Record => self.end_record(),
                Screen::Analyzer { is_on: true } => self.end_search(),
                Screen::Repeater { is_on: true } => self.end_repeater(),
                Screen::Teach(stage) => self.step_back(stage),
                Screen::Worked(stage) => self.ask_later(stage),
                _ => self.leave(),
            },
            Touch::Hold(key) if self.screen() == Screen::Buttons => self.hold_button(key),
            // Only Back ends it.
            Touch::Press(_) | Touch::Repeat(_) if self.is_sending_recording() => Change::Stay.into(),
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
            self.set_radio(Radio::of(around.options));
        }
        step
    }

    fn end(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        self.clock.now = around.now;
        let closes = self.closes();
        let place = self.way.top_mut();
        match (place.sent, place.screen) {
            (_, Screen::Teach(stage)) => return self.end_stage(stage),
            (Sent::Nothing | Sent::Done, Screen::Gate) if closes => return Step::Leave,
            (Sent::Done, _) => place.sent = Sent::Nothing,
            (_, Screen::Listen { is_on: true }) => self.is_quiet = true,
            (_, Screen::Saved) => return self.leave_thing(),
            (_, Screen::Taught) => return self.end_lesson(),
            (_, Screen::Removed | Screen::RemovedFrequency(..)) => return self.leave(),
            (_, Screen::Done(_)) => return Step::Leave,
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn stop(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        self.clock.now = around.now;
        let is_top = matches!(self.screen(), Screen::Listen { .. } | Screen::Decode { .. });
        let was_sending = self.way.top().sent.is_going();
        match self.work() {
            _ if matches!(self.screen(), Screen::Asked(_)) => return Step::Leave,
            Some(Work::Send(_) | Work::Learn(_) | Work::Others { .. }) if let Screen::Teach(stage) = self.screen() => {
                return self.stop_stage(stage);
            }
            Some(Work::Record(_)) => return self.end_record(),
            Some(Work::Find(_)) => return self.end_search(),
            Some(Work::Repeat(_)) => return self.end_repeater(),
            Some(Work::Watch(_)) => {
                self.is_unwatched = true;
                return STAY;
            }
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
        let sending = match place.sent {
            Sent::Now(key) => Some((key, How::Held)),
            Sent::ToItsEnd => Some((oxiflipper_ports::codes::Key::Ok, How::Times(1))),
            Sent::Nothing | Sent::Done => None,
        };
        if let Some((key, how)) = sending {
            let about = match place.screen {
                Screen::Gate | Screen::Buttons | Screen::Folder => About::File,
                Screen::Recorded => About::Draft,
                Screen::Teach(stage) => return self.taught_by(stage),
                _ => About::Heard,
            };
            return Some(Work::Send(self.sending(self.what(about)?, Which::Key(key), how)));
        }
        let work = match place.screen {
            Screen::Asked(asked) => self.asked_work(asked),
            Screen::Saving(about) => {
                self.what(about).map(|what| Work::Save { what, name: Line::of(self.chosen_name()) })
            }
            Screen::Names(About::New) if !self.has_numbers() => {
                self.making().map(|(model, _)| Work::Roll { model, typed: None })
            }
            Screen::TypeNumber(part) => self.check_typed(part),
            Screen::Signals if !self.waiting.is_read => Some(Work::LookBack),
            Screen::Listen { is_on: false } if self.from_card == FromCard::Wanted => Some(Work::Recall),
            // Before the recording begins, which would be cut in two by it.
            Screen::Record | Screen::Options | Screen::RepeaterOptions if !self.has_own => Some(Work::ReadOwn),
            Screen::Analyzer { is_on: true } => Some(Work::Find(self.radio.finding)),
            Screen::Repeater { is_on: true } => Some(Work::Repeat(self.radio.repeating())),
            Screen::Teach(stage) => self.stage_work(stage),
            Screen::Changing(to) => Some(Work::Change { path: self.path.clone(), to: to.into() }),
            Screen::ChangingLists(edit) => Some(Work::ChangeLists(edit)),
            Screen::Decode { is_on: true } => Some(Work::Decode { what: self.decoded(), opens: None }),
            Screen::Folder if self.sheet.folder().is_none() => Some(Work::List { folder: self.inside.clone() }),
            Screen::Names(_) if self.taken().is_none() => Some(Work::LookForNames),
            Screen::Region | Screen::Bands if self.sheet.region().is_none() => Some(Work::ReadRegion),
            Screen::Lists | Screen::Own(_) | Screen::Frequency(_) | Screen::AllFrequencies(_)
                if self.sheet.lists().is_none() =>
            {
                Some(Work::ReadLists)
            }
            _ => None,
        };
        let look = || {
            // A lesson has no time for it, and shows nothing that a sending changes.
            let is_lesson =
                matches!(place.screen, Screen::Teach(_) | Screen::Worked(_) | Screen::DidNotWork(_) | Screen::Taught);
            let about = self.about().filter(|_| self.facts().is_none() || self.is_old && !is_lesson)?;
            Some(Work::Open { what: self.what(about)? })
        };
        let goes_on = || match self.goes_on()? {
            GoesOn::Recording => Some(Work::Record(self.recording())),
            GoesOn::Listening => Some(Work::Listen(self.radio.listening)),
        };
        let watch = || {
            let watching = match place.screen {
                Screen::Radio => self.radio.watching,
                Screen::Position(_) | Screen::Places(_) => Watching { looks_outside: false, ..self.radio.watching },
                _ => return None,
            };
            let has_any = watching.gps.is_some() || watching.looks_outside;
            (has_any && !self.is_unwatched).then_some(Work::Watch(watching))
        };
        work.or_else(look).or_else(goes_on).or_else(watch)
    }

    fn begins(&mut self, work: &Work) {
        self.why = None;
        match work {
            Work::Listen(_) => (self.hears_from, self.from_card) = (HearsFrom::Inside, FromCard::No),
            Work::Record(how) | Work::RecordTo { how, .. } => {
                if how.after.is_none() {
                    self.samples = Samples::default();
                }
                self.hears_from = HearsFrom::Inside;
            }
            Work::Recall => {
                self.rows = Rows::default();
                self.opened_of = self.opened_of.filter(|(about, _)| *about != About::Heard);
            }
            Work::Find(_) => self.begin_search(),
            Work::Repeat(_) => {
                self.rows.forget_all(Of::Repeated);
                (self.sent, self.repeats_now) = (0, false);
            }
            Work::Decode { .. } => self.rows.forget_all(Of::Recording),
            Work::List { .. } => self.sheet = Sheet::Folder(Folder::default()),
            Work::Others { .. } => self.sheet = Sheet::Copies(Folder::default()),
            Work::Send(_) => self.sent = 0,
            Work::Change { .. } => self.is_old = true,
            Work::ReadOwn => self.own = Few::default(),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        self.clock.now = around.now;
        let found = match told {
            Told::Found(found) => found,
            Told::Progress { done, total } => {
                self.samples.told(done, total);
                return Change::Progress.into();
            }
            Told::Over(ending) => return self.over(work, ending),
        };
        match found {
            Found::Heard(heard) if matches!(work, Work::Learn(_)) => self.heard_old(&heard),
            Found::Seed(seed) => self.heard_seed(seed),
            Found::Heard(heard) => {
                let of = match work {
                    Work::Recall => {
                        // It is no news.
                        self.rows.hear(&heard, Of::Air);
                        return STAY;
                    }
                    Work::Record(_) => {
                        self.samples.known = Some(heard.at);
                        Of::Air
                    }
                    Work::Decode { .. } => Of::Recording,
                    Work::Repeat(_) => Of::Repeated,
                    _ => Of::Air,
                };
                self.hear(&heard, of)
            }
            Found::Waiting { heard, has_recording } => {
                self.waiting = Waiting { heard, has_recording, is_read: true };
                let last = self.count() - 1;
                let top = self.way.top_mut();
                top.row = top.row.min(last as u8);
                Change::Moved.into()
            }
            Found::Near { strength, now } => self.found_near(strength, now),
            Found::Frequency(found) => self.found_frequency(found, around.options),
            Found::Repeats(is_on) => {
                self.repeats_now = is_on;
                Change::Progress.into()
            }
            Found::Sky(sky) => self.look_up(sky),
            Found::HasModule(has_module) => {
                self.has_module = Some(has_module);
                Change::Progress.into()
            }
            Found::Forgotten(at) => {
                self.forget(at);
                Change::Moved.into()
            }
            Found::Joined { into, gone, times } => {
                self.rows.join(into, gone, times);
                if self.heard == gone {
                    self.heard = into;
                }
                self.forget(gone);
                self.opened_of = self.opened_of.filter(|of| *of != (About::Heard, into));
                Change::Moved.into()
            }
            Found::Named { at, name } => {
                self.rows.save(at, name.as_str());
                Change::Progress.into()
            }
            Found::Full => {
                self.rows.fill(true);
                self.quiet();
                Change::Heard(Signal::Failed).into()
            }
            Found::IsOutside => {
                self.hears_from = HearsFrom::Outside;
                Change::Progress.into()
            }
            Found::IsInside => {
                self.hears_from = HearsFrom::InsideAgain;
                Change::Heard(Signal::Failed).into()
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
                    Work::Open { what: What::File(_) } | Work::Change { .. } | Work::Create { .. } => (About::File, 0),
                    _ => (About::Draft, 0),
                };
                match &opened.kind {
                    Kind::Code { code, .. } => self.key = code.key().to_be_bytes(),
                    Kind::Report(Report::Weather(reading)) => self.key = reading.data.to_be_bytes(),
                    Kind::Report(Report::Tire(tire)) => self.key = tire.data.to_be_bytes(),
                    _ => {}
                }
                if matches!(opened.kind, Kind::Report(_)) && self.screen() == Screen::Gate {
                    // There is nothing to send, and what it says is what the person wants to see.
                    self.way.replace(Screen::Details(About::File));
                }
                (self.opened, self.opened_of, self.is_old) = (Some(opened), Some(about), false);
                Change::Moved.into()
            }
            Found::Rolled(numbers) => self.rolled(numbers),
            Found::Taken(names) => {
                self.set_taken(names);
                Change::Moved.into()
            }
            Found::NameTaken(name) => match &mut self.sheet {
                Sheet::New { free, .. } | Sheet::Plain { free, .. } => {
                    *free = Some(name);
                    STAY
                }
                _ => self.offer(&name),
            },
            Found::File { name, is_folder } => {
                if let Sheet::Folder(folder) | Sheet::Copies(folder) = &mut self.sheet {
                    folder.push(name.as_str(), is_folder);
                }
                Change::Stay.into()
            }
            Found::Sent(count) => {
                self.sent = count;
                if let Work::Repeat(_) = work { Change::Progress.into() } else { STAY }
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
            Found::NoModulation => {
                self.why = Some(Why::NoModulation);
                Change::Stay.into()
            }
            Found::Own(name) => {
                self.own.add(name);
                Change::Moved.into()
            }
            Found::Fault(fault) => {
                self.why = Some(Why::Fault(fault));
                Change::Stay.into()
            }
            Found::Region(region) => {
                self.sheet = Sheet::Region { region, waits: [0; Region::BANDS] };
                Change::Moved.into()
            }
            Found::Waits(minutes) => {
                if let Sheet::Region { waits, .. } = &mut self.sheet {
                    *waits = minutes;
                }
                Change::Moved.into()
            }
            Found::Tables(tables) => {
                self.tables = tables;
                STAY
            }
            Found::Known(known) => self.found_known(work, known),
            Found::Lists(lists) => {
                self.sheet.set_lists(lists);
                Change::Moved.into()
            }
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        match with {
            Returned::Answer(Answer::Path(path)) => {
                self.path = path.clone();
                self.opened_of = None;
                self.list_again();
                Change::Returned.into()
            }
            Returned::Answer(Answer::Deleted | Answer::Trashed(_)) => {
                self.opened_of = None;
                self.list_again();
                self.leave_thing()
            }
            Returned::Left | Returned::Answer(_) => {
                // Only a key begins these, so nobody does them any more.
                match self.screen() {
                    // It may be done or not, so the names are looked at again. What was typed stays.
                    Screen::Saving(_) => self.look_for_names_again(),
                    Screen::Changing(_) => self.is_old = true,
                    Screen::ChangingLists(_) => self.sheet = Sheet::Nothing,
                    _ => return Change::Returned.into(),
                }
                self.leave()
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
            Place { screen: Screen::Gate | Screen::Details(About::File), .. } => Some(spot.about(self.path.clone())),
            _ => None,
        }
    }

    fn is_unsaved(&self) -> bool {
        let is_typing = matches!(self.screen(), Screen::TypeName(_) | Screen::TypeCounter | Screen::TypeNumber(_));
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
            // Nothing is there yet.
            Screen::Asked(Asked::Create { .. } | Asked::Encrypt { .. }) => self.answer_of_failed(),
            Screen::Asked(asked) | Screen::Done(asked) => self.answer(asked),
            _ => self.answer_of_failed(),
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::each(give);
    }
}
