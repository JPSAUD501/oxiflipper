// SPDX-License-Identifier: GPL-3.0-only

//! The scripts that type on a computer: one is read, checked, typed, paused and ended here, and here is with which
//! keyboard and as whom.
//!
//! It is not in the menu. The list of what a computer or a phone can be used with leads here, and so does the file of a
//! script.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Key, Line, Scroll, Signal, Text, Touch, step, within};
use oxiflipper_protocol::oxi::{
    BadusbAssign, BadusbAssignResult, BadusbCheckResult, BadusbLayoutsResult, BadusbShuffleResult, BadusbTrouble,
    BadusbTypeResult, JobFound, Operation, ProblemCode, Request,
};
use oxiflipper_ui::{
    Answer, Area, Around, At, Card, CardTrouble, Change, Door, Ending, Entry, Errand, Kinds, Lead, Nature, Pick,
    Returned, Route, Says, Shown, Sight, Spot, Stays, Step, Title, To, Told, Whole, Wrong as BadAsk,
};

mod chosen;
mod folders;
mod job;
mod keyboards;
mod one;
mod options;
mod show;
mod text;
mod words;
mod work;

pub use job::{Held, Ports, work, work_script};
pub use keyboards::LayoutName;
pub use options::{Digits, Mine, Options, Pair, Way};
pub use work::{Begins, Checked, Doing, End, Folders, Found, Gone, Keys, Letters, Order, State, What, Without, Work};

use chosen::{Choosing, Reached, Setting};
use one::OneScript;
use text::Part;
use words::*;
use work::{TOLD, TROUBLES, duration};

/// Where the scripts are, here and in Momentum.
pub const FOLDER: &str = "/ext/badusb";

/// Where the scripts of BadKB were, an app of firmwares before Momentum. A person may still have some there.
pub const OLD_FOLDER: &str = "/ext/badkb";

/// The end of the name of a script, which any other text has too.
const SCRIPT: &str = ".txt";
/// The keyboards are in it, and no script.
const ASSETS: &str = "/ext/badusb/assets";
const OLD_ASSETS: &str = "/ext/badkb/assets";

/// Puts back what is missing of the files that come with the firmware, the examples among them.
const REPAIR: &str = "update.repair";

#[derive(Stays)]
pub struct Badusb {
    screen: Screen,
    script: Script,
    /// What is typed or paused.
    going: Option<Going>,
    /// The person began at the list here, and goes back there.
    has_list: bool,
    folders: Folders,
    /// They are as [`Self::folders`] says, and need no other look.
    is_looked: bool,
}

impl Default for Badusb {
    fn default() -> Self {
        let script = Script::new(What::default(), Keys::default());
        // Until it is known, the way to the scripts is there.
        let folders = Folders { has_scripts: true, has_old: false };
        Self { screen: Screen::Opening, script, going: None, has_list: false, folders, is_looked: false }
    }
}

/// The one that is open.
#[derive(Stays)]
struct Script {
    what: What,
    keys: Keys,
    way: Way,
    checked: Checked,
    troubles: [BadusbTrouble; TROUBLES],
    /// So many of them are there.
    listed: usize,
    part: Part,
    scroll: Scroll,
    /// A program asked for it, and it goes when it is over.
    is_asked: bool,
    /// It was only opened to choose its keyboard.
    is_for_keyboard: bool,
}

#[derive(Stays)]
struct Going {
    order: Order,
    state: State,
    /// From 0 to 100.
    percent: u8,
    called: Line,
    end: Option<End>,
    /// It cannot go on, because the file is another one.
    is_changed: bool,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
#[derive(Stays)]
enum Screen {
    Start {
        selected: usize,
    },
    /// One is paused, and the person wants another.
    Another,
    /// What is to happen with the old folder, which is asked once.
    Old {
        selected: usize,
    },
    Moving,
    Moved {
        renamed: u32,
    },
    NoneYet,
    Opening,
    LayoutGone(Gone),
    /// This keyboard is on its way to be kept for the script.
    Assigning(LayoutName),
    Script,
    /// This line stopped it, or nothing did yet.
    Trouble {
        by: Option<BadusbTrouble>,
    },
    Troubles {
        selected: usize,
        by: Option<BadusbTrouble>,
    },
    /// One of them, with its line.
    Place {
        selected: usize,
        by: Option<BadusbTrouble>,
        scroll: Scroll,
    },
    Taken {
        by: Text<32>,
        selected: usize,
    },
    Running,
    Paused,
    Stopped,
    Done,
    Lost(Lost),
    Choosing(Choosing),
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Lost {
    Computer,
    Card,
    File,
    /// What the person picks one with. There may be no room for one more screen.
    NotOpened {
        is_full: bool,
    },
    Radio,
    /// A program asked for a keyboard that is not there.
    Layout,
    /// A program asked, and something else has the cable or the radio.
    InUse,
    /// A part of the old folder may be in the new one.
    NotMoved,
    /// The keyboard of a script is not kept, because its path is too long.
    LongPath,
    NotSaved,
}

impl Lost {
    const fn is_of_script(self) -> bool {
        !matches!(self, Self::NotOpened { .. } | Self::NotMoved | Self::LongPath | Self::NotSaved)
    }
}

/// A row of the first list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum First {
    Paused,
    /// The script that ran last.
    Last,
    Scripts,
    Old,
    Options,
}

/// A row of the list of troubles.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wrong {
    /// Another keyboard may have the letters that this one lacks.
    Keyboard,
    Place(usize),
    More,
}

impl Script {
    fn new(what: What, keys: Keys) -> Self {
        Self {
            what,
            keys,
            way: Way::Cable,
            checked: Checked::default(),
            troubles: [BadusbTrouble::default(); TROUBLES],
            listed: 0,
            part: Part::default(),
            scroll: Scroll::down(0),
            is_asked: false,
            is_for_keyboard: false,
        }
    }

    fn troubles(&self) -> &[BadusbTrouble] {
        self.troubles.get(..self.listed).unwrap_or_default()
    }

    /// One more than there is room for is the first that stops the script, and takes the last place.
    fn add(&mut self, trouble: BadusbTrouble) {
        self.troubles[self.listed.min(TROUBLES - 1)] = trouble;
        self.listed = (self.listed + 1).min(TROUBLES);
    }

    /// Those that have no place in [`Self::troubles`].
    fn unlisted(&self) -> u32 {
        self.checked.count.saturating_sub(u32::try_from(self.listed).unwrap_or(u32::MAX))
    }

    fn wrongs(&self) -> impl Iterator<Item = Wrong> + use<> {
        let keyboard = (self.checked.missing.lines > 0).then_some(Wrong::Keyboard);
        let more = (self.unlisted() > 0).then_some(Wrong::More);
        keyboard.into_iter().chain((0..self.listed).map(Wrong::Place)).chain(more)
    }

    /// Its keyboards, to choose one for it alone. A text has nothing to keep one by, so there it is for this time.
    fn keyboards(&self) -> Choosing {
        match &self.what {
            What::File(_) => Choosing::for_script(true, self.checked.own.clone()),
            What::Text(_) => Choosing::for_script(false, self.checked.layout.clone()),
        }
    }

    fn size(&self) -> usize {
        usize::try_from(self.checked.size).unwrap_or(usize::MAX)
    }

    /// Letters are missing on its keyboard, which another one may have, and that is the worst of it.
    fn lacks_letters(&self) -> bool {
        self.checked.missing.lines > 0 && self.checked.can_finish
    }

    /// There are none when it takes longer than anybody could know, or when the script waits for the person somewhere.
    fn seconds_left(&self, done: u32) -> Option<u32> {
        let all = u32::try_from(duration(self.checked.length, self.way).div_ceil(1000)).ok()?;
        all.checked_sub(done).filter(|left| *left > 0 && !self.checked.awaits_person)
    }

    /// What a person has to know before it runs.
    fn has_news(&self) -> bool {
        let Checked { lines, can_finish, ref missing, ref never, .. } = self.checked;
        lines == 0 || !can_finish || missing.lines > 0 || never.lines > 0
    }
}

impl Badusb {
    fn paused(&self) -> Option<&Going> {
        self.going.as_ref().filter(|_| !matches!(self.screen, Screen::Running))
    }

    fn rows(&self, options: &Options) -> impl Iterator<Item = First> + Clone + use<> {
        let has_paused = self.paused().is_some();
        let rows = [
            (First::Paused, has_paused),
            (First::Last, !has_paused && !options.last.as_str().is_empty()),
            (First::Scripts, true),
            (First::Old, self.folders.has_old),
            (First::Options, true),
        ];
        rows.into_iter().filter(|(_, is_there)| *is_there).map(|(row, _)| row)
    }

    fn row(&self, selected: usize, options: &Options) -> First {
        self.rows(options).nth(selected).unwrap_or(First::Options)
    }

    /// The first list, on this row when it is there.
    fn start_at(&mut self, row: First, options: &Options) {
        let selected = self.rows(options).position(|one| one == row).unwrap_or(0);
        self.screen = Screen::Start { selected };
    }

    /// Its text is there before it runs.
    fn open_file(&mut self, path: &str, options: &Options) -> Option<()> {
        let path = Line::whole(path).filter(|path| is_script(path.as_str()))?;
        self.open_script(What::File(path), options);
        Some(())
    }

    fn open_script(&mut self, what: What, options: &Options) {
        (self.script, self.going) = (Script::new(what, usual(options)), None);
        self.screen = Screen::Opening;
    }

    /// Out of the script.
    fn leave(&mut self) -> Step {
        if !self.has_list {
            return Step::Leave;
        }
        self.is_looked = false;
        self.screen = Screen::Start { selected: 0 };
        Change::Returned.into()
    }

    /// Back to the text, or to what is wrong in it.
    fn close(&mut self) -> Step {
        self.going = None;
        if self.script.is_asked || self.script.is_for_keyboard || self.script.checked == Checked::default() {
            return self.leave();
        }
        self.screen = self.page();
        Change::Returned.into()
    }

    fn page(&self) -> Screen {
        if self.script.has_news() { Screen::Trouble { by: None } } else { Screen::Script }
    }

    fn start(&mut self, order: Order) {
        self.screen = Screen::Running;
        let (state, called) = (State::default(), Line::default());
        self.going = Some(Going { order, state, percent: 0, called, end: None, is_changed: false });
    }

    fn lose(&mut self, lost: Lost) -> Step {
        self.screen = Screen::Lost(lost);
        Change::Opened.into()
    }

    fn leave_lost(&mut self) -> Step {
        if matches!(self.screen, Screen::Lost(Lost::NotMoved)) { self.left_old() } else { self.close() }
    }

    fn choose(&mut self, choosing: Choosing) -> Step {
        self.screen = Screen::Choosing(choosing);
        Change::Opened.into()
    }

    /// What came of the options, whose screens are the same wherever they were opened.
    fn chose(&mut self, reached: Reached, options: &Options) -> Step {
        match reached {
            Reached::Here(change) => change.into(),
            Reached::Go(route) => Step::Go(route),
            Reached::Out => match self.has_list {
                true => {
                    self.start_at(First::Options, options);
                    Change::Returned.into()
                }
                false => Step::Leave,
            },
            Reached::Script => self.close(),
            // Another keyboard is another check.
            Reached::ScriptWithUsual => {
                self.script.keys = usual(options);
                self.screen = Screen::Opening;
                Change::Opened.into()
            }
            Reached::ScriptWith(layout) => {
                self.screen = match self.script.what {
                    What::File(_) => Screen::Assigning(layout),
                    What::Text(_) => {
                        self.script.keys.by_hand = layout;
                        Screen::Opening
                    }
                };
                Change::Opened.into()
            }
        }
    }

    fn pick(folder: &str, without: &str) -> Step {
        let files = Kinds::new(&[SCRIPT]).unwrap_or_default();
        let pick = Pick::new(Title::ours(WHICH), files, Line::of(folder));
        let pick = Pick { without: Line::of(without), ..pick };
        Step::Go(Route::Errand(Errand::Pick(pick)))
    }

    /// OK on a row of the first list.
    fn go_to(&mut self, row: First, options: &Options) -> Step {
        let has_paused = self.paused().is_some();
        self.screen = match row {
            First::Paused => Screen::Paused,
            First::Options => return self.choose(Choosing::options(0)),
            First::Last | First::Scripts | First::Old if has_paused => Screen::Another,
            First::Last => {
                self.open_script(What::File(Line::of(options.last.as_str())), options);
                return Change::Opened.into();
            }
            First::Scripts if !self.folders.has_scripts => Screen::NoneYet,
            First::Scripts | First::Old => {
                self.is_looked = false;
                return if row == First::Old { Self::pick(OLD_FOLDER, OLD_ASSETS) } else { Self::pick(FOLDER, ASSETS) };
            }
        };
        Change::Opened.into()
    }

    /// The old folder was moved, or not, and the list is as that left it.
    fn left_old(&mut self) -> Step {
        (self.screen, self.is_looked) = (Screen::Start { selected: 0 }, false);
        Change::Returned.into()
    }

    /// Where in the script the text has to be.
    fn place(&self) -> usize {
        match &self.screen {
            Screen::Place { selected, .. } => {
                let trouble = self.script.troubles().get(*selected);
                trouble.map_or(0, |trouble| usize::try_from(trouble.offset).unwrap_or(usize::MAX))
            }
            _ => self.script.scroll.place(),
        }
    }
}

/// With the keyboard that the script says, or the usual one.
fn usual(options: &Options) -> Keys {
    Keys { by_hand: LayoutName::default(), usual: options.layout.clone() }
}

/// Whether it is a script that types, by where it is. The same end is that of any text.
fn is_script(path: &str) -> bool {
    folders::place_of(path).is_some()
}

impl Area for Badusb {
    const CARD: Card = Card {
        name: "badusb",
        title: BADUSB,
        icon: Icon::Keyboard,
        is_in_menu: false,
        entries: &[Entry { name: "options", words: OPTIONS }, Entry { name: "layout", words: KEYBOARD }],
        files: &["badusb/*.txt", "badkb/*.txt"],
        operations: &[
            Operation::BadusbCheck,
            Operation::BadusbType,
            Operation::BadusbLayouts,
            Operation::BadusbAssign,
            Operation::BadusbShuffle,
        ],
        guests: &[],
    };
    const PARTS: u8 = 2;
    const LEADS: &'static [(Lead, u8)] = &[
        (Lead::File("badusb/*.txt"), 1),
        (Lead::File("badkb/*.txt"), 1),
        (Lead::Operation(Operation::BadusbCheck), 1),
        (Lead::Operation(Operation::BadusbType), 1),
        // It names a file as well, and is work of the first part.
        (Lead::Operation(Operation::BadusbAssign), 0),
    ];
    const DOES: &'static [Operation] = &[Operation::BadusbAssign];
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn part(&self) -> u8 {
        let is_of_script = match &self.screen {
            Screen::Opening
            | Screen::LayoutGone(_)
            | Screen::Script
            | Screen::Trouble { .. }
            | Screen::Troubles { .. }
            | Screen::Place { .. }
            | Screen::Taken { .. }
            | Screen::Running
            | Screen::Paused
            | Screen::Stopped
            | Screen::Done => true,
            Screen::Lost(lost) => lost.is_of_script(),
            Screen::Start { .. }
            | Screen::Another
            | Screen::Old { .. }
            | Screen::Moving
            | Screen::Moved { .. }
            | Screen::NoneYet
            | Screen::Assigning(_)
            | Screen::Choosing(_) => false,
        };
        u8::from(is_of_script)
    }

    /// The methods below are of the first part.
    fn code(part: u8) -> &'static dyn Door<Self> {
        if part == 0 { &Whole } else { &OneScript }
    }

    fn retreat(&mut self, around: &mut Around<'_, '_, Options>) -> bool {
        let step = match &self.screen {
            Screen::Start { .. } => Step::Leave,
            Screen::Choosing(choosing) if choosing.is_of_script() => self.close(),
            Screen::Choosing(_) => self.chose(Reached::Out, around.options),
            _ => self.leave(),
        };
        !matches!(step, Step::Leave)
    }

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        self.screen = match to {
            To::Screen(At { entry: "", about: "", row }) => {
                self.has_list = true;
                Screen::Start { selected: within(row.unwrap_or(0), self.rows(around.options).count()) }
            }
            To::Screen(At { entry: "options", row, .. }) => {
                let row = within(row.unwrap_or(0), Setting::all(around.options.by).len());
                Screen::Choosing(Choosing::options(row))
            }
            To::Screen(At { entry: "layout", about: "", .. }) => Screen::Choosing(Choosing::layouts()),
            // The one of this script alone.
            To::Screen(At { entry: "layout", about: path, .. }) if is_script(path) => {
                self.script.what = What::File(Line::whole(path)?);
                self.script.keys = usual(around.options);
                self.script.is_for_keyboard = true;
                Screen::Opening
            }
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) => {
                return self.open_file(path, around.options);
            }
            To::Screen(_) | To::Use(_) | To::Errand(_) => return None,
        };
        Some(())
    }

    fn nature(&self) -> Nature {
        let says = match &self.screen {
            // Also while it waits for the computer: that is the same work, which one yes let begin.
            Screen::Running => Says::Signal(Signal::Sending),
            Screen::Done | Screen::Moved { .. } => Says::Signal(Signal::Done),
            Screen::Moving => Says::Signal(Signal::Working),
            Screen::Lost(_) | Screen::LayoutGone(_) | Screen::Trouble { by: Some(_) } => Says::Signal(Signal::Failed),
            Screen::Trouble { by: None } if self.script.is_asked => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match &self.screen {
            Screen::Stopped if !self.script.is_asked => Some(oxiflipper_ui::End::Screen(3000)),
            Screen::Stopped | Screen::Moved { renamed: 0 } => Some(oxiflipper_ui::End::Screen(1000)),
            Screen::Done if self.script.is_asked => Some(oxiflipper_ui::End::Screen(1000)),
            Screen::Choosing(choosing) if choosing.is_marked() => Some(oxiflipper_ui::End::Mark(1000)),
            _ => None,
        };
        Nature {
            says,
            end,
            is_awaited: matches!(self.screen, Screen::Running | Screen::Moving),
            is_only_for_person: matches!(self.screen, Screen::Taken { selected: 1, .. }),
            is_meeting: matches!(self.screen, Screen::Running)
                && self.going.as_ref().is_some_and(|going| going.state.doing == Doing::AwaitsComputer),
            ..Nature::STILL
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        self.show_screen(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        // What came up with a key goes with it.
        if !is_ok
            && !matches!((&self.screen, touch), (Screen::Choosing(_), _) | (_, Touch::Press(_) | Touch::Repeat(_)))
        {
            return Change::Stay.into();
        }
        match &mut self.screen {
            Screen::Start { .. } if is_back => Step::Leave,
            Screen::Start { selected } => {
                let selected = *selected;
                if is_ok {
                    return self.go_to(self.row(selected, around.options), around.options);
                }
                let selected = step(selected, self.rows(around.options).count(), touch);
                self.screen = Screen::Start { selected };
                Change::Moved.into()
            }
            Screen::Old { selected } if is_ok || is_back => {
                let is_wanted = is_ok && *selected == 1;
                around.options.old_asked = true;
                if !is_wanted {
                    return self.left_old();
                }
                self.screen = Screen::Moving;
                Change::Opened.into()
            }
            Screen::Old { selected } => {
                *selected = step(*selected, 2, touch);
                Change::Moved.into()
            }
            Screen::Moved { .. } if is_ok || is_back => self.left_old(),
            Screen::NoneYet if is_ok && around.has(REPAIR) => {
                self.start_at(First::Scripts, around.options);
                self.is_looked = false;
                Step::Go(Route::to(REPAIR))
            }
            Screen::NoneYet if is_ok || is_back => {
                self.start_at(First::Scripts, around.options);
                Change::Returned.into()
            }
            Screen::Assigning(_) if is_back => self.close(),
            Screen::Another if is_ok => {
                (self.going, self.screen) = (None, Screen::Start { selected: 0 });
                Change::Returned.into()
            }
            Screen::Another if is_back => {
                self.screen = Screen::Start { selected: 1 };
                Change::Returned.into()
            }
            Screen::Lost(Lost::Layout) if is_ok && !self.script.is_asked => self.choose(self.script.keyboards()),
            Screen::Lost(_) if is_ok || is_back => self.leave_lost(),
            Screen::Choosing(choosing) => {
                let reached = choosing.touch(touch, is_ok, around);
                self.chose(reached, around.options)
            }
            _ => Change::Stay.into(),
        }
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Moved { .. } => self.left_old(),
            Screen::Choosing(choosing) => {
                choosing.unmark();
                Change::Moved.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Start { .. } => {
                self.is_looked = true;
                Change::Stay.into()
            }
            Screen::Moving => self.left_old(),
            Screen::Assigning(_) => self.close(),
            Screen::Choosing(choosing) => {
                choosing.stop();
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::Start { .. } if !self.is_looked => Some(Work::Look),
            Screen::Moving => Some(Work::Move),
            Screen::Assigning(layout) => match &self.script.what {
                What::File(path) => Some(Work::Assign { path: path.clone(), layout: layout.clone() }),
                What::Text(_) => None,
            },
            Screen::Choosing(choosing) => choosing.work(),
            _ => None,
        }
    }

    fn begins(&mut self, work: &Work) {
        if let (Work::Layouts, Screen::Choosing(choosing)) = (work, &mut self.screen) {
            choosing.begins();
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        match told {
            Told::Found(found) => self.found_out(found, around),
            Told::Progress { .. } => Change::Stay.into(),
            Told::Over(ending) => {
                let code = match ending {
                    Ending::Done => None,
                    Ending::Failed(code) => Some(code),
                    Ending::Stopped => return Change::Stay.into(),
                };
                if let (Work::Move | Work::Assign { .. } | Work::Layouts, Some(code)) = (work, code)
                    && let Some(trouble) = CardTrouble::of(code)
                {
                    return Step::Card(trouble);
                }
                match (work, code) {
                    // What is wrong with the card is said where the person goes to a script.
                    (Work::Look, _) => {
                        self.is_looked = true;
                        Change::Stay.into()
                    }
                    // What was found put its screen there.
                    (Work::Move, None) => Change::Stay.into(),
                    (Work::Move, Some(_)) => self.lose(Lost::NotMoved),
                    (Work::Assign { .. }, None) if self.script.is_for_keyboard => Step::Leave,
                    (Work::Assign { .. }, None) => {
                        self.script.keys = usual(around.options);
                        self.screen = Screen::Opening;
                        Change::Opened.into()
                    }
                    (Work::Assign { .. }, Some(ProblemCode::Invalid)) => self.lose(Lost::Layout),
                    (Work::Assign { .. }, Some(ProblemCode::TooLong)) => self.lose(Lost::LongPath),
                    (Work::Assign { .. }, Some(_)) => self.lose(Lost::NotSaved),
                    (Work::Layouts | Work::Shuffle, _) => {
                        if let Screen::Choosing(choosing) = &mut self.screen {
                            choosing.stop();
                        }
                        Change::Moved.into()
                    }
                    (Work::Open { .. } | Work::Read { .. } | Work::Type(_), _) => Change::Stay.into(),
                }
            }
        }
    }

    fn again(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        Change::Opened.into()
    }

    fn returned(&mut self, with: Returned<'_>, around: &mut Around<'_, '_, Options>) -> Step {
        match with {
            Returned::Answer(Answer::Path(path)) => {
                self.open_script(What::File(path.clone()), around.options);
                Change::Opened.into()
            }
            Returned::Left | Returned::Answer(_) => Change::Returned.into(),
            Returned::NotOpened(code) => {
                if let Screen::Choosing(choosing) = &mut self.screen {
                    choosing.did_not_open(code);
                } else {
                    self.screen = Screen::Lost(Lost::NotOpened { is_full: code == ProblemCode::TooManyOpen });
                }
                Change::Opened.into()
            }
        }
    }

    fn fold(&self) -> Option<Spot> {
        let spot = Spot::new("badusb");
        match (&self.screen, &self.script.what) {
            _ if self.going.is_some() => None,
            (Screen::Start { selected }, _) => Some(spot.on_row(*selected)),
            (Screen::Script | Screen::Trouble { by: None }, What::File(path)) if !self.has_list => {
                Some(spot.about(path.clone()))
            }
            (Screen::Choosing(choosing), _) if !self.has_list => {
                Some(Spot::new("badusb.options").on_row(choosing.row()?))
            }
            _ => None,
        }
    }

    /// A paused script goes on where it was.
    fn is_unsaved(&self) -> bool {
        self.paused().is_some() && !matches!(self.screen, Screen::Stopped | Screen::Done | Screen::Lost(_))
    }

    fn does(request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Option<Result<Work, ProblemCode>> {
        let Request::BadusbAssign(BadusbAssign { path, layout }) = request else { return None };
        let path = Line::whole(path).filter(|path| is_script(path.as_str())).ok_or(ProblemCode::NotFound);
        let layout = LayoutName::whole(layout).ok_or_else(|| around.refuses(BadAsk::value("layout")));
        Some(path.and_then(|path| Ok(Work::Assign { path, layout: layout? })))
    }

    fn gave(found: &Found) -> Option<JobFound<'_>> {
        match found {
            Found::Kept(layout) => Some(JobFound::BadusbAssign(BadusbAssignResult { layout: layout.as_str() })),
            _ => None,
        }
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        match request {
            Request::BadusbLayouts => self.screen = Screen::Choosing(Choosing::layouts()),
            Request::BadusbShuffle => self.screen = Screen::Choosing(Choosing::shuffling(around.options.by)),
            _ => return Err(ProblemCode::Unsupported),
        }
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        if let Screen::Choosing(choosing) = &self.screen {
            if let Some(now) = choosing.was_shuffled() {
                return JobFound::BadusbShuffle(BadusbShuffleResult { now });
            }
            return choosing.on_card().map_or(JobFound::Unknown, |on_card| {
                JobFound::BadusbLayouts(BadusbLayoutsResult { on_card: on_card.whole(), damaged: on_card.damaged() })
            });
        }
        if let Some(Going { state: State { line, seconds, .. }, .. }) = self.going {
            return JobFound::BadusbType(BadusbTypeResult { line, seconds });
        }
        let Script { checked, way, .. } = &self.script;
        JobFound::BadusbCheck(BadusbCheckResult {
            lines: checked.lines,
            seconds: u32::try_from(duration(checked.length, *way).div_ceil(1000)).unwrap_or(u32::MAX),
            can_finish: checked.can_finish,
            troubles: self.script.troubles().get(..TOLD).unwrap_or(self.script.troubles()),
            count: checked.count,
            missing: checked.missing.all.as_str(),
            never_typed: checked.never.all.as_str(),
            shown_as: checked.shown_as(),
            stops_at: checked.stops_at,
        })
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        show::scenes(give);
    }

    fn scenes_with(give: &mut dyn FnMut(&'static str, Self, Options)) {
        Choosing::scenes_with(&mut |words, choosing, options| {
            give(words, Self { screen: Screen::Choosing(choosing), ..Self::default() }, options);
        });
    }
}

impl Badusb {
    fn found_out(&mut self, found: Found, around: &mut Around<'_, '_, Options>) -> Step {
        match found {
            Found::Folders(folders) => {
                let Screen::Start { selected } = self.screen else { return Change::Stay.into() };
                // The person stays on the row where they are.
                let row = self.row(selected, around.options);
                (self.folders, self.is_looked) = (folders, true);
                self.start_at(row, around.options);
                if folders.has_old && !around.options.old_asked && self.paused().is_none() {
                    self.screen = Screen::Old { selected: 0 };
                    return Change::Opened.into();
                }
                return Change::Moved.into();
            }
            Found::Moved { renamed } => {
                self.screen = Screen::Moved { renamed };
                return Change::Opened.into();
            }
            Found::Kept(_) => {}
            Found::Layout { name, is_whole } => {
                if let Screen::Choosing(choosing) = &mut self.screen {
                    choosing.found(name.as_str(), is_whole);
                }
            }
            Found::Random(bytes) => {
                if let Screen::Choosing(choosing) = &mut self.screen {
                    choosing.shuffled(bytes, around.options);
                    return Change::Moved.into();
                }
            }
            // The other part hears them.
            Found::Piece { .. }
            | Found::Trouble(_)
            | Found::Checked(_)
            | Found::Called(_)
            | Found::State(_)
            | Found::Ended(_) => {}
        }
        Change::Stay.into()
    }
}
