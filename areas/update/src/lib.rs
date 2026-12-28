// SPDX-License-Identifier: GPL-3.0-only

//! The update of the firmware from a package on the card, the copies of the settings, and the files that came with the
//! version in use. Whoever installs is the updater, after a restart: these screens find a package, check all of it, ask
//! the person, and say afterwards how it went.
//!
//! It is begun and not finished: nothing changes the radio stack, and the screens say that it stays.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Drawing, Icon, Key, Line, Scroll, Signal, Text, Touch, leap, step};
use oxiflipper_packages::{
    self as packages, Against, Agreed, Last, Outcome, Package, Packages, Place, RadioStack, VERSION, Version,
};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, SettingsRestoreResult, SettingsSaveResult, UpdateCheckResult,
    UpdateInstallResult, UpdateLastResult, UpdateListResult, UpdateProblem, UpdateRepairResult,
};
use oxiflipper_ui::{
    Area, Around, At, Card, CardProblem, CardTrouble, Change, Door, Ending, Entry, Errand, Kinds, Language, Lead,
    Nature, NoOptions, Returned, Route, Says, SdCard, Shown, Sight, Spot, Stays, Step, Thing, To, Told, Wrong,
};
use oxiflipper_update::{Part, Problem, Reason, Repaired, Restored, Step as Stage};
use oxiflipper_updating::{Reader, Rest, Speed};

mod doing;
mod draw;
mod guests;
mod part;
mod scenes;
mod show;
mod words;
mod work;

use doing::MOST_CHANGED;
pub use doing::{install, look, recover, repair, restore, wait_for_cable, work};
pub use guests::INSTALLS;
pub use work::{Found, Recovery, Work};

#[derive(Stays)]
pub struct Update {
    screen: Screen,
    /// It began at the first screen, which has all the others under it. If not, Back leaves from where it began.
    is_whole: bool,
    packages: Packages,
    /// The card was looked through, so `packages` is all that there is.
    has_looked: bool,
    /// The package that the person looks at, or that is being checked.
    chosen: Option<Package>,
    /// The person chose it in the list of versions, and goes back there.
    is_picked: bool,
    /// All of it was read, and it can be installed: the KB that its files take.
    fits: Option<u32>,
    /// All of what speaks against it, when something does.
    against: Option<Against>,
    /// There was an update before, so there is something to tell about it.
    has_last: bool,
    last: Option<Last>,
    /// What the work found that its end shows. A screen that changed before the end would stop the work there.
    end: Option<End>,
    /// The newest version there is, when a program that knows it said so.
    newest: Option<Version>,
    /// For a picture, which shows the same version whatever this one is.
    is_made_up: bool,
    language: Language,
    /// How fast this card was the last time.
    speed: Speed,
    /// What a program asked for, for the answer.
    asked: Option<Operation>,
    /// The text of that answer.
    said: Text<480>,
    /// The files did not open over this screen, and the person has to know why nothing happened.
    not_opened: Option<ProblemCode>,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the texts in")]
#[derive(Stays)]
enum Screen {
    Look {
        for_versions: bool,
    },
    Describe,
    /// The page of a package: what it is, how long it takes, and what is new in it.
    Ready {
        text: Text<STORY>,
        is_there: bool,
        scroll: Scroll,
    },
    Nothing,
    /// The first screen without a card, or with one that cannot be read. What needs none is under it.
    NoCard {
        is_there: bool,
    },
    Unknown {
        selected: usize,
    },
    Battery,
    Refused(Trouble),
    /// The package is of another firmware, and none of ours is there that has what installs it.
    NoUpdater,
    /// For a program that only wants to know.
    Check {
        percent: u8,
    },
    /// The person wants it installed, and nothing has changed yet.
    Going {
        rest: Rest,
        /// When the first of it was read, and how many KB that was.
        began: Option<(u32, u32)>,
        agreed: Agreed,
        reader: Reader,
    },
    Stopped(Option<Trouble>),
    Install {
        rest: Rest,
        agreed: Agreed,
        reader: Reader,
    },
    Failed(Trouble),
    Problem {
        trouble: Trouble,
        scroll: Scroll,
        before: Before,
    },
    /// Reads how the last update ended, to say it as it is over or to show all that is known about it.
    Ending {
        is_new: bool,
    },
    Done,
    Last {
        scroll: Scroll,
    },
    More {
        selected: usize,
    },
    Versions {
        selected: usize,
    },
    Backups {
        backups: Backups,
        is_there: bool,
        selected: usize,
    },
    Save {
        to: Option<Place>,
    },
    Saved,
    /// The settings were not saved.
    Unsaved,
    AskRestore {
        name: Text<40>,
        selected: usize,
    },
    Restore {
        from: Place,
    },
    Restored {
        has_own: bool,
    },
    NotRestored(ProblemCode),
    Repair,
    Repairing {
        replaces: bool,
        percent: Option<u8>,
        names: Names,
    },
    AskChanged {
        names: Names,
        done: Repaired,
        selected: usize,
    },
    Changed {
        names: Names,
        done: Repaired,
        selected: usize,
    },
    /// So many that the person changed were left as they are.
    Repaired {
        done: Repaired,
        left: u32,
    },
    /// The package is of another build, so the parts of the firmware that it has are no use.
    PartsMissing,
    RepairStopped,
    /// There is no package of this version, or something else was wrong.
    NotRepaired(ProblemCode),
    Help {
        scroll: Scroll,
    },
    /// The device starts again for a computer. The picture stays, because the chip draws nothing.
    Recovery(Recovery),
    NotRestarted(Recovery),
    /// What is new in a version that is installed, one thing at a time.
    Pages(Slide),
}

/// One thing that is new, in a sentence, a picture or both.
#[derive(Stays)]
struct Slide {
    before: BeforePages,
    /// Counted from 0.
    at: u8,
    /// How many there are. Nobody knows before the first of them.
    count: u8,
    text: Text<192>,
    width: u8,
    height: u8,
    /// So many bytes of `rows` came.
    filled: u16,
    is_there: bool,
    rows: [u8; 1024],
}

impl Slide {
    fn first(before: BeforePages) -> Self {
        let text = Text::default();
        Self { before, at: 0, count: 0, text, width: 0, height: 0, filled: 0, is_there: false, rows: [0; 1024] }
    }

    fn picture(&self) -> Option<Drawing<'_>> {
        Drawing::of(self.width.into(), self.height.into(), &self.rows)
    }
}

/// What a work found, as far as nothing else keeps it.
#[derive(Clone, Copy, Stays)]
enum End {
    Against(Against),
    NotBegun(Problem),
    Saved { bytes: u32 },
    Restored(Restored),
    Repaired(Repaired),
}

/// The screen that a [`Screen::Problem`] says more about.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Before {
    Refused,
    Stopped,
    Failed,
    Done,
}

/// The screen that [`Screen::Pages`] was opened from.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum BeforePages {
    More,
    Done,
}

/// What went wrong, with the code that Momentum has for it.
#[derive(Clone, Debug, Stays)]
struct Trouble {
    problem: Problem,
    code: Text<8>,
}

impl Trouble {
    /// Whether the same package can never be installed here, whatever the person does with it.
    const fn is_final(&self) -> bool {
        matches!(self.problem.reason, Reason::OtherModel(_) | Reason::TooOld(_))
    }
}

impl From<Problem> for Trouble {
    fn from(problem: Problem) -> Self {
        Self { problem, code: code(&problem) }
    }
}

fn code(problem: &Problem) -> Text<8> {
    let (step, percent) = problem.code();
    Text::from_format(format_args!("{step}-{percent}"))
}

fn for_program<'a>(problem: &Problem, code: &'a str) -> UpdateProblem<'a> {
    UpdateProblem {
        step: problem.step.name(),
        reason: problem.reason.name(),
        file: problem.part.map_or("", Part::name),
        code,
    }
}

/// Where a file waits that an update or a repair took the place of.
const TRASH: &str = "files.trash";

/// The longest text of what is new, in bytes, with the marks before its lines and what is said under them.
const STORY: usize = 1024 + 128;

type Names = [Option<Place>; MOST_CHANGED];

/// The newest copies of the settings.
#[derive(Default, Stays)]
struct Backups {
    names: [Option<Text<40>>; Self::MOST],
    is_cut: bool,
}

impl Backups {
    const MOST: usize = 12;

    fn push(&mut self, name: Text<40>) {
        let is_before = |there: &Text<40>| rank(name.as_str()) > rank(there.as_str());
        let Some(place) = self.names.iter().position(|there| there.as_ref().is_none_or(is_before)) else {
            self.is_cut = true;
            return;
        };
        self.is_cut |= self.names[Self::MOST - 1].is_some();
        self.names[place..].rotate_right(1);
        self.names[place] = Some(name);
    }

    fn count(&self) -> usize {
        self.names.iter().flatten().count()
    }

    fn get(&self, at: usize) -> Option<&str> {
        self.names.get(at)?.as_ref().map(Text::as_str)
    }
}

/// Those with a date go before others, and the newest first.
fn rank(name: &str) -> (Option<&str>, &str) {
    (name.strip_prefix(COPY), name)
}

/// Before the date in the name of a copy.
const COPY: &str = "settings-";

/// A row of [`Screen::More`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    News,
    Versions,
    Backup,
    Repair,
    Last,
    Help,
}

/// The screens of one part, with the works that they start. Each has a function of its own that draws it and one that does
/// its works, because a device has no room for all of them at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    /// What only reads the card, and the copy of the settings.
    Look,
    /// From the question to the restart.
    Install,
    /// The settings of a copy.
    Restore,
    /// The files that came with this version.
    Repair,
}

impl Default for Update {
    fn default() -> Self {
        Self::new(Screen::Look { for_versions: false }, true)
    }
}

impl Update {
    /// The one that has the screen which is on.
    pub const fn group(&self) -> Group {
        match &self.screen {
            Screen::Look { .. }
            | Screen::Describe
            | Screen::Ready { .. }
            | Screen::Nothing
            | Screen::NoCard { .. }
            | Screen::Ending { .. }
            | Screen::Done
            | Screen::Last { .. }
            | Screen::More { .. }
            | Screen::Versions { .. }
            | Screen::Backups { .. }
            | Screen::Save { .. }
            | Screen::Saved
            | Screen::Unsaved
            | Screen::AskRestore { .. }
            | Screen::Pages(_)
            | Screen::Help { .. } => Group::Look,
            Screen::Unknown { .. }
            | Screen::Battery
            | Screen::Refused(_)
            | Screen::NoUpdater
            | Screen::Check { .. }
            | Screen::Going { .. }
            | Screen::Stopped(_)
            | Screen::Install { .. }
            | Screen::Failed(_)
            | Screen::Problem { .. }
            | Screen::Recovery(_)
            | Screen::NotRestarted(_) => Group::Install,
            Screen::Restore { .. } | Screen::Restored { .. } | Screen::NotRestored(_) => Group::Restore,
            Screen::Repair
            | Screen::Repairing { .. }
            | Screen::AskChanged { .. }
            | Screen::Changed { .. }
            | Screen::Repaired { .. }
            | Screen::PartsMissing
            | Screen::RepairStopped
            | Screen::NotRepaired(_) => Group::Repair,
        }
    }

    fn new(screen: Screen, is_whole: bool) -> Self {
        Self {
            screen,
            is_whole,
            packages: Packages::default(),
            has_looked: false,
            chosen: None,
            is_picked: false,
            fits: None,
            against: None,
            has_last: false,
            last: None,
            end: None,
            newest: None,
            is_made_up: false,
            language: Language::English,
            speed: Speed::default(),
            asked: None,
            said: Text::default(),
            not_opened: None,
        }
    }

    /// The version in use.
    const fn here(&self) -> &'static str {
        if self.is_made_up { scenes::HERE } else { VERSION }
    }

    /// For a package that is not read yet.
    fn is_about(&mut self, place: Place) {
        self.chosen = Some(Package::at(place));
    }

    fn items(&self) -> impl Iterator<Item = Item> {
        let (has_news, has_last) = (self.story(BeforePages::More).is_some(), self.has_last);
        let all = [Item::News, Item::Versions, Item::Backup, Item::Repair, Item::Last, Item::Help];
        all.into_iter().filter(move |item| match item {
            Item::News => has_news,
            Item::Last => has_last,
            _ => true,
        })
    }

    /// The package of the version in use, when it says what was new in it, and whether it is for who had another firmware.
    fn story(&self, before: BeforePages) -> Option<(&Place, bool)> {
        match before {
            BeforePages::Done => {
                let last = self.last.as_ref()?;
                Some((last.story.as_ref()?, last.asked.is_none()))
            }
            BeforePages::More => {
                let package = self.packages.of(packages::version(self.here())?)?;
                package.news.map(|_| (&package.place, false))
            }
        }
    }

    /// Whether this is the first screen, with all the others under it.
    fn is_home(&self) -> bool {
        self.is_whole && !self.is_picked
    }

    /// The first screen, once the device looked.
    fn home(&self) -> Screen {
        match &self.chosen {
            Some(_) => self.ready(),
            None if self.has_looked => Screen::Nothing,
            None => Screen::Look { for_versions: false },
        }
    }

    /// The page of the package that was chosen. What is new in it comes a moment later.
    fn ready(&self) -> Screen {
        let is_there = self.chosen.as_ref().is_none_or(|package| package.news.is_none());
        let mut text = Text::default();
        if is_there {
            self.say_unsigned(&mut text);
        }
        Screen::Ready { text, is_there, scroll: Scroll::default() }
    }

    /// Nobody signs a package yet. It is the last thing on the page, because it is the same for all of them.
    fn say_unsigned(&self, text: &mut Text<STORY>) {
        let _ = words::UNSIGNED.of(self.language).chars().all(|letter| text.push(letter));
    }

    fn going(agreed: Agreed, reader: Reader) -> Screen {
        Screen::Going { rest: Rest::default(), began: None, agreed, reader }
    }

    fn to(&mut self, screen: Screen) -> Step {
        self.screen = screen;
        Change::Opened.into()
    }

    fn back_to(&mut self, screen: Screen) -> Step {
        self.screen = screen;
        Change::Returned.into()
    }

    /// From one of the screens that [`Screen::More`] leads to.
    fn back_to_more(&mut self, item: Item) -> Step {
        if !self.is_whole {
            return Step::Leave;
        }
        let selected = self.items().position(|there| there == item).unwrap_or(0);
        self.back_to(Screen::More { selected })
    }

    /// From one of the screens that come after the package. One that cannot be installed has no screen that offers it.
    fn back_to_package(&mut self) -> Step {
        match &self.chosen {
            Some(Package { wrong: None, name, .. }) if !name.as_str().is_empty() => {
                let screen = self.ready();
                self.back_to(screen)
            }
            _ => self.back_from_package(),
        }
    }

    fn back_from_package(&mut self) -> Step {
        if !self.is_picked {
            return Step::Leave;
        }
        let place = self.chosen.take().map(|package| package.place);
        let selected = self.packages.iter().position(|there| Some(&there.place) == place.as_ref()).unwrap_or(0);
        self.is_picked = false;
        self.choose_newest();
        self.back_to(Screen::Versions { selected })
    }

    fn back(&mut self) -> Step {
        match &self.screen {
            Screen::Ready { .. } => self.back_from_package(),
            Screen::Unknown { .. }
            | Screen::Battery
            | Screen::Refused(_)
            | Screen::NoUpdater
            | Screen::Stopped(_)
            | Screen::Failed(_) => self.back_to_package(),
            Screen::Problem { before, trouble, .. } => {
                let trouble = trouble.clone();
                let screen = match before {
                    Before::Refused => Screen::Refused(trouble),
                    Before::Stopped => Screen::Stopped(Some(trouble)),
                    Before::Failed => Screen::Failed(trouble),
                    Before::Done => Screen::Done,
                };
                self.back_to(screen)
            }
            Screen::Pages(Slide { before: BeforePages::More, .. }) => self.back_to_more(Item::News),
            Screen::Pages(_) => self.back_to(Screen::Done),
            Screen::More { .. } => {
                let home = self.home();
                self.back_to(home)
            }
            Screen::Versions { .. } => self.back_to_more(Item::Versions),
            Screen::Backups { .. } => self.back_to_more(Item::Backup),
            Screen::Last { .. } => self.back_to_more(Item::Last),
            Screen::Help { .. } => self.back_to_more(Item::Help),
            Screen::Saved
            | Screen::Unsaved
            | Screen::AskRestore { .. }
            | Screen::Restored { .. }
            | Screen::NotRestored(_) => self.back_to(Screen::backups()),
            Screen::Changed { .. } => {
                let screen = core::mem::replace(&mut self.screen, Screen::Repair);
                let Screen::Changed { names, done, .. } = screen else { return Change::Stay.into() };
                self.back_to(Screen::AskChanged { names, done, selected: 1 })
            }
            Screen::AskChanged { done, .. } => {
                let screen = Screen::repaired(*done, done.changed);
                self.to(screen)
            }
            Screen::Repair
            | Screen::Repaired { .. }
            | Screen::PartsMissing
            | Screen::RepairStopped
            | Screen::NotRepaired(_) => self.back_to_more(Item::Repair),
            _ => Step::Leave,
        }
    }

    fn choose_newest(&mut self) {
        let here = packages::version(self.here());
        self.chosen = self.packages.newest().filter(|package| package.version() > here).cloned();
    }

    fn ok(&mut self, reader: Reader) -> Step {
        match &self.screen {
            // Another firmware takes the place of all of this, so that one is a question.
            Screen::Ready { .. } if self.chosen.as_ref().is_some_and(|package| package.version().is_none()) => {
                self.to(Screen::Unknown { selected: 0 })
            }
            Screen::Unknown { selected: 0 } => self.back_to_package(),
            Screen::Ready { .. } | Screen::Unknown { .. } | Screen::Battery | Screen::Stopped(_) => {
                // The page said that nobody signed it, and that the options stay when it expects others.
                self.to(Self::going(Agreed { unsigned: true, other_options: true }, reader))
            }
            Screen::Refused(trouble) if trouble.is_final() => self.back(),
            Screen::Refused(_) | Screen::NoUpdater => self.to(Screen::Describe),
            // The one that did not work may still be on the card, and then its page offers it again.
            Screen::Failed(_) => {
                if self.chosen.is_none() {
                    let Some(place) = self.last.as_ref().and_then(Last::package) else { return Step::Leave };
                    self.chosen = Some(Package::at(place));
                }
                self.to(Screen::Describe)
            }
            Screen::More { selected } => {
                let Some(item) = self.items().nth(*selected) else { return Change::Stay.into() };
                let screen = match item {
                    Item::News => Screen::Pages(Slide::first(BeforePages::More)),
                    Item::Versions if self.has_looked => Screen::Versions { selected: 0 },
                    Item::Versions => Screen::Look { for_versions: true },
                    Item::Backup => Screen::backups(),
                    // The row said that it does it.
                    Item::Repair => Screen::repairing(false),
                    Item::Last => Screen::Ending { is_new: false },
                    Item::Help => Screen::Help { scroll: Scroll::default() },
                };
                self.to(screen)
            }
            Screen::Versions { selected } => {
                let Some(package) = self.packages.get(*selected).cloned() else { return Change::Stay.into() };
                self.is_picked = true;
                self.open_package(package)
            }
            Screen::Backups { selected: 0, .. } => self.to(Screen::Save { to: None }),
            Screen::Backups { backups, selected, .. } => {
                let Some(name) = backups.get(selected - 1).map(Text::of) else { return Change::Stay.into() };
                self.to(Screen::AskRestore { name, selected: 0 })
            }
            Screen::AskRestore { selected: 0, .. } | Screen::AskChanged { selected: 0, .. } => self.back(),
            Screen::AskRestore { name, .. } => {
                let from = Text::from_format(format_args!("backup/{}.tar", name.as_str()));
                self.to(Screen::Restore { from })
            }
            Screen::Repair => self.to(Screen::repairing(false)),
            Screen::AskChanged { selected: 1, .. } => {
                let screen = core::mem::replace(&mut self.screen, Screen::Repair);
                let Screen::AskChanged { names, done, .. } = screen else { return Change::Stay.into() };
                self.to(Screen::Changed { names, done, selected: 0 })
            }
            Screen::AskChanged { .. } => self.to(Screen::repairing(true)),
            Screen::Done if self.is_without_files() => self.to(Screen::repairing(false)),
            Screen::Done if self.story(BeforePages::Done).is_some() => {
                self.to(Screen::Pages(Slide::first(BeforePages::Done)))
            }
            Screen::Done
            | Screen::Saved
            | Screen::Unsaved
            | Screen::Restored { .. }
            | Screen::NotRestored(_)
            | Screen::Repaired { .. }
            | Screen::PartsMissing
            | Screen::RepairStopped
            | Screen::NotRepaired(_)
            | Screen::NotRestarted(_) => self.back(),
            _ => Change::Stay.into(),
        }
    }

    fn keeps_radio(&self) -> bool {
        self.chosen.as_ref().is_some_and(|package| package.radio != RadioStack::AsItIs)
    }

    /// The battery stops it too, beside what the screen is about.
    fn is_battery_low(&self) -> bool {
        self.against.is_some_and(|against| against.battery.is_some())
    }

    /// The key that leads to the trash, on a screen that is about something in it or that would have room without it.
    fn trash_key(&self, has_page: bool, card: Option<SdCard>) -> Option<Key> {
        let last = || self.last.as_ref().filter(|last| last.thrown > 0);
        match &self.screen {
            _ if !has_page => None,
            Screen::Done => last().filter(|last| last.problem.is_none()).map(|_| Key::Down),
            Screen::Last { .. } => last().map(|_| Key::Ok),
            Screen::Refused(Trouble { problem: Problem { reason: Reason::NoRoom(_), .. }, .. }) => {
                matches!(card, Some(SdCard::Ready { has_trash: true, .. })).then_some(Key::Ok)
            }
            _ => None,
        }
    }

    /// The file that is selected in the list of those that were changed.
    fn changed_file(&self) -> Option<Thing> {
        let Screen::Changed { names, selected, .. } = &self.screen else { return None };
        let path = names.get(*selected)?.as_ref()?.as_str();
        let name = path.rsplit('/').next().unwrap_or(path);
        Some(Thing { path: Line::from_format(format_args!("/ext/{path}")), name: Line::of(name), parts: Kinds::none() })
    }

    /// The firmware of the last update is there, and its files are not.
    fn is_without_files(&self) -> bool {
        self.last.as_ref().is_some_and(|last| last.result == Some(Outcome::WithoutFiles))
    }

    /// The screen that offers a package, or that says what is wrong with it.
    fn open_package(&mut self, package: Package) -> Step {
        let screen = match package.wrong {
            Some(reason) => Screen::Refused(description(reason).into()),
            None => {
                self.chosen = Some(package);
                let screen = self.ready();
                return self.to(screen);
            }
        };
        self.chosen = Some(package);
        self.to(screen)
    }

    /// What Down opens, where the picture says that it does.
    fn below(&self) -> Option<Screen> {
        let (trouble, before) = match &self.screen {
            Screen::Done => (self.last.as_ref()?.problem?.into(), Before::Done),
            Screen::Refused(trouble) => (trouble.clone(), Before::Refused),
            Screen::Stopped(Some(trouble)) => (trouble.clone(), Before::Stopped),
            Screen::Failed(trouble) => (trouble.clone(), Before::Failed),
            _ => return None,
        };
        Some(Screen::Problem { trouble, scroll: Scroll::default(), before })
    }

    /// Whether Right leads to [`Screen::More`] from here.
    fn has_more(&self) -> bool {
        self.is_home() && matches!(self.screen, Screen::Ready { .. } | Screen::Nothing | Screen::NoCard { .. })
    }

    /// A key on one of the pages of what is new. OK goes on to the next one, and leaves at the last.
    fn turn_page(&mut self, touch: Touch, is_ok: bool) -> Step {
        let Screen::Pages(slide) = &mut self.screen else { return Change::Stay.into() };
        let goes_on = is_ok || matches!(touch, Touch::Press(Key::Ok | Key::Right));
        slide.at = match touch {
            Touch::Press(Key::Back) => return self.back(),
            Touch::Press(Key::Left) if slide.at > 0 => slide.at - 1,
            _ if goes_on && slide.at + 1 < slide.count => slide.at + 1,
            // Right is not a way out, and before the first page is there nobody knows whether it is the last.
            _ if goes_on && slide.is_there && touch != Touch::Press(Key::Right) => {
                return if slide.before == BeforePages::Done { Step::Leave } else { self.back() };
            }
            _ => return Change::Stay.into(),
        };
        (slide.is_there, slide.width, slide.height) = (false, 0, 0);
        slide.text = Text::default();
        Change::Moved.into()
    }

    /// A key that only moves something.
    fn move_by(&mut self, touch: Touch) -> Step {
        let rows = self.rows();
        match &mut self.screen {
            Screen::More { selected }
            | Screen::Versions { selected }
            | Screen::Backups { selected, .. }
            | Screen::Changed { selected, .. } => *selected = leap(*selected, rows, touch),
            Screen::Unknown { selected }
            | Screen::AskRestore { selected, .. }
            | Screen::AskChanged { selected, .. } => {
                *selected = step(*selected, rows, touch);
            }
            Screen::Problem { scroll, .. }
            | Screen::Last { scroll }
            | Screen::Ready { scroll, .. }
            | Screen::Help { scroll } => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    /// Of a list or a question.
    fn rows(&self) -> usize {
        match &self.screen {
            Screen::More { .. } => self.items().count(),
            Screen::Versions { .. } => self.packages.count() + usize::from(self.packages.is_cut),
            Screen::Backups { backups, .. } => 1 + backups.count() + usize::from(backups.is_cut),
            Screen::Changed { names, done, .. } => {
                let count = names.iter().flatten().count();
                count + usize::from(done.changed as usize > count)
            }
            Screen::AskChanged { .. } => 3,
            Screen::Unknown { .. } | Screen::AskRestore { .. } => 2,
            _ => 0,
        }
    }

    /// The card went away or was not read, in one of the works that only look at it.
    fn not_read(&mut self, code: ProblemCode) -> Step {
        if matches!(self.screen, Screen::Look { for_versions: false }) {
            return self.to(Screen::NoCard { is_there: code != ProblemCode::NoCard });
        }
        Step::Card(CardTrouble::of(code).unwrap_or(CardProblem::Unusable.into()))
    }

    /// The end of a work that did what it was there for, with what it found.
    fn over(&mut self, work: &Work) -> Step {
        let end = self.end.take();
        let screen = match (work, end) {
            (Work::Look, _) => {
                self.has_looked = true;
                self.choose_newest();
                self.say_packages();
                if matches!(self.screen, Screen::Look { for_versions: true }) {
                    Screen::Versions { selected: 0 }
                } else {
                    self.home()
                }
            }
            (Work::Describe { .. }, _) => match self.chosen.as_ref().and_then(|package| package.wrong) {
                Some(reason) => Screen::Refused(description(reason).into()),
                None => self.ready(),
            },
            (Work::Install { .. }, Some(End::NotBegun(problem))) => Screen::Stopped(Some(problem.into())),
            (Work::Install { .. }, Some(End::Against(Against { problem: Some(problem), .. })))
                if matches!(problem.reason, Reason::CardRead | Reason::CardWrite) =>
            {
                Screen::Stopped(Some(problem.into()))
            }
            (_, Some(End::Against(Against { problem: Some(problem), .. }))) => Screen::Refused(problem.into()),
            (_, Some(End::Against(Against { has_no_updater: true, .. }))) => Screen::NoUpdater,
            (Work::Install { .. }, Some(End::Against(against))) => {
                if against.battery.is_some() {
                    Screen::Battery
                } else {
                    self.ready()
                }
            }
            (Work::Check { .. } | Work::WaitForCable, _) => {
                let news = self.chosen.as_ref().and_then(|package| package.news.map(|language| (package, language)));
                self.said = news.map_or_else(Text::default, |(package, language)| {
                    let (folder, name) = (package.folder(), packages::news_in(language));
                    let between = if folder.is_empty() { "" } else { "/" };
                    Text::from_format(format_args!("/ext/{folder}{between}{name}"))
                });
                self.ready()
            }
            (Work::News { .. }, _) => {
                self.end_story();
                return Change::Progress.into();
            }
            (Work::Page { .. }, _) => {
                if let Screen::Pages(slide) = &mut self.screen {
                    slide.is_there = true;
                }
                return Change::Progress.into();
            }
            (Work::Backups, _) => {
                if let Screen::Backups { is_there, .. } = &mut self.screen {
                    *is_there = true;
                }
                return Change::Opened.into();
            }
            (Work::Last, _) => {
                let problem = self.last.as_ref().and_then(|last| last.problem);
                self.said = problem.map_or_else(Text::default, |problem| Text::of(code(&problem).as_str()));
                match (&self.screen, self.last.as_ref().map(|last| last.result)) {
                    (Screen::Ending { is_new: true }, Some(Some(Outcome::Failed))) => {
                        Screen::Failed(problem.unwrap_or(nobody_knows()).into())
                    }
                    (Screen::Ending { is_new: true }, Some(_)) => Screen::Done,
                    _ => Screen::Last { scroll: Scroll::default() },
                }
            }
            (Work::Save { .. }, Some(End::Saved { .. })) => {
                self.end = end;
                Screen::Saved
            }
            (Work::Restore { .. }, Some(End::Restored(Restored { has_own, .. }))) => {
                self.end = end;
                Screen::Restored { has_own }
            }
            (Work::Repair { replaces }, Some(End::Repaired(done))) => {
                let Screen::Repairing { names, .. } = &mut self.screen else { return Change::Stay.into() };
                let names = core::mem::take(names);
                self.said = Text::default();
                for name in names.iter().flatten() {
                    say_line(&mut self.said, format_args!("/ext/{}\n", name.as_str()));
                }
                self.end = end;
                if done.changed == 0 || *replaces {
                    Screen::repaired(done, 0)
                } else {
                    Screen::AskChanged { names, done, selected: 0 }
                }
            }
            (Work::Recovery(which), _) => Screen::NotRestarted(*which),
            // It said nothing that a screen could show, so the shell stops it there.
            _ => return Change::Stay.into(),
        };
        self.to(screen)
    }

    fn failed(&mut self, work: &Work, code: ProblemCode) -> Step {
        if let (Work::Save { .. } | Work::Restore { .. } | Work::Repair { .. }, Some(trouble)) =
            (work, CardTrouble::of(code))
        {
            return Step::Card(trouble);
        }
        // Other things have the memory, and only the person can close them.
        if code == ProblemCode::TooManyOpen {
            self.not_opened = Some(code);
            return match work {
                Work::Restore { .. } => self.back_to(Screen::backups()),
                Work::Repair { .. } => self.back_to(Screen::Repair),
                _ => self.back_to_package(),
            };
        }
        let screen = match (work, code) {
            (Work::Describe { .. } | Work::Check { .. } | Work::Install { .. }, ProblemCode::NotFound) => {
                Screen::Refused(description(Reason::NotWhole).into())
            }
            (Work::Install { .. }, _) if matches!(self.screen, Screen::Install { .. }) => {
                Screen::Failed(nobody_knows().into())
            }
            (Work::Install { .. }, ProblemCode::Refused) => self.ready(),
            (Work::Install { .. }, _) => Screen::Stopped(Some(Stage::Check.problem(Reason::CardRead).into())),
            (Work::Save { .. }, _) => Screen::Unsaved,
            (Work::Restore { .. }, _) => Screen::NotRestored(code),
            (Work::Repair { .. }, _) => Screen::NotRepaired(code),
            (Work::Recovery(which), _) => Screen::NotRestarted(*which),
            (Work::WaitForCable, _) => self.ready(),
            // The page says enough without it.
            (Work::News { .. }, _) => {
                self.end_story();
                return Change::Progress.into();
            }
            // It is only something nice to see.
            (Work::Page { .. }, _) => return self.back(),
            _ => return self.not_read(code),
        };
        self.to(screen)
    }

    /// All that is new in the package was read.
    fn end_story(&mut self) {
        let Screen::Ready { text, is_there, .. } = &mut self.screen else { return };
        *is_there = true;
        if !text.as_str().is_empty() && !text.as_str().ends_with('\n') {
            text.push('\n');
        }
        let mut whole = core::mem::take(text);
        self.say_unsigned(&mut whole);
        if let Screen::Ready { text, .. } = &mut self.screen {
            *text = whole;
        }
    }

    fn found_one(&mut self, work: &Work, found: Found) -> Step {
        match (work, found) {
            (Work::Look, Found::Package(package)) => self.packages.push(package),
            (Work::Look, Found::Unnamed) => self.packages.is_cut = true,
            (Work::Look, Found::HasLast) => self.has_last = true,
            (_, Found::Package(package)) => self.chosen = Some(package),
            (_, Found::Fits { kilobytes }) => self.fits = Some(kilobytes),
            // It is the same work, and nothing stops it from here on.
            (Work::Install { agreed, reader, .. }, Found::Installing(rest)) => {
                self.screen = Screen::Install { rest, agreed: *agreed, reader: *reader };
                // The same scene goes on, so nothing in it begins again.
                return Change::Progress.into();
            }
            (_, Found::Speed(speed)) => self.speed = speed,
            (_, Found::Text(piece)) => match &mut self.screen {
                Screen::Ready { text, .. } => {
                    let is_start = text.as_str().is_empty() || text.as_str().ends_with('\n');
                    let mark = if is_start { "• " } else { "" };
                    let _ = mark.chars().chain(piece.as_str().chars()).all(|letter| text.push(letter));
                }
                Screen::Pages(slide) => {
                    let _ = piece.as_str().trim_end().chars().all(|letter| slide.text.push(letter));
                }
                _ => {}
            },
            (_, Found::Pages(count)) => {
                if let Screen::Pages(slide) = &mut self.screen {
                    slide.count = count;
                }
            }
            (_, Found::Picture { width, height }) => {
                if let Screen::Pages(slide) = &mut self.screen {
                    (slide.width, slide.height) = (width, height);
                }
            }
            (_, Found::Rows(rows)) => {
                if let Screen::Pages(slide) = &mut self.screen
                    && let Some(to) = slide.rows[slide.filled.into()..].first_chunk_mut()
                {
                    *to = rows;
                    slide.filled += rows.len() as u16;
                }
            }
            (_, Found::Last(last)) => self.last = Some(last),
            (_, Found::Backup(name)) => {
                if let Screen::Backups { backups, .. } = &mut self.screen {
                    backups.push(name);
                }
            }
            (_, Found::Saved { place, bytes }) => {
                self.said = Text::from_format(format_args!("/ext/{}", place.as_str()));
                self.end = Some(End::Saved { bytes });
            }
            (_, Found::Changed(name)) => {
                if let Screen::Repairing { names, .. } = &mut self.screen
                    && let Some(place) = names.iter_mut().find(|place| place.is_none())
                {
                    *place = Some(name);
                }
            }
            (_, Found::Against(against)) => {
                self.against = Some(against);
                self.end = Some(End::Against(against));
            }
            (_, Found::NotBegun(problem)) => self.end = Some(End::NotBegun(problem)),
            (_, Found::Restored(restored)) => self.end = Some(End::Restored(restored)),
            (_, Found::Repaired(done)) => self.end = Some(End::Repaired(done)),
            (_, Found::Installing(_) | Found::Unnamed | Found::HasLast) => {}
        }
        Change::Stay.into()
    }

    fn say_packages(&mut self) {
        self.said = Text::default();
        let is_whole = self.packages.iter().all(|package| {
            let (place, name) = (package.place.as_str(), package.name.as_str());
            say_line(&mut self.said, format_args!("/ext/{place}\t{name}\n"))
        });
        self.packages.is_cut |= !is_whole;
    }
}

/// Says a line whole or not at all, because half a path is another path.
fn say_line(said: &mut Text<480>, line: core::fmt::Arguments<'_>) -> bool {
    let line = Line::from_format(line);
    let has_room = said.as_str().len() + line.as_str().len() <= 480;
    if has_room {
        let _ = line.as_str().chars().all(|letter| said.push(letter));
    }
    has_room
}

/// It ended without a word.
const fn nobody_knows() -> Problem {
    Stage::Package.problem(Reason::Unknown)
}

const fn description(reason: Reason) -> Problem {
    Stage::Package.problem(reason).with(Part::Description)
}

impl Screen {
    fn backups() -> Self {
        Self::Backups { backups: Backups::default(), is_there: false, selected: 0 }
    }

    const fn repaired(done: Repaired, left: u32) -> Self {
        if done.parts_missing > 0 { Self::PartsMissing } else { Self::Repaired { done, left } }
    }

    fn repairing(replaces: bool) -> Self {
        Self::Repairing { replaces, percent: None, names: Names::default() }
    }
}

fn percent(done: u32, total: u32) -> Option<u8> {
    (total > 0).then(|| (u64::from(done.min(total)) * 100 / u64::from(total)) as u8)
}

/// A path that a program or another area gave, from the root of the card.
fn place(path: &str) -> Option<Place> {
    let path = path.strip_prefix("/ext/").or_else(|| path.strip_prefix("/any/"))?;
    Text::whole(path)
}

impl Area for Update {
    const CARD: Card = Card {
        name: "update",
        title: words::UPDATE,
        icon: Icon::Update,
        is_in_menu: false,
        entries: &[
            Entry { name: "versions", words: words::VERSIONS },
            Entry { name: "backup", words: words::BACKUP },
            Entry { name: "repair", words: words::REPAIR_FILES },
            Entry { name: "last", words: words::LAST },
            Entry { name: "done", words: words::ENDED },
            Entry { name: "help", words: words::HELP },
        ],
        files: &[".fuf"],
        operations: &[
            Operation::UpdateList,
            Operation::UpdateCheck,
            Operation::UpdateInstall,
            Operation::UpdateRepair,
            Operation::UpdateLast,
            Operation::SettingsSave,
            Operation::SettingsRestore,
            Operation::DeviceRecovery,
        ],
        guests: &[&INSTALLS],
    };
    const PARTS: u8 = part::COUNT;
    const LEADS: &'static [(Lead, u8)] = part::LEADS;
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn part(&self) -> u8 {
        self.group() as u8
    }

    fn retreat(&mut self, _: &mut Around<'_, '_, NoOptions>) -> bool {
        let step = match &self.screen {
            Screen::Check { .. } | Screen::Going { .. } => self.back_to_package(),
            Screen::Restore { .. } => self.back_to(Screen::backups()),
            Screen::Repairing { .. } => self.back_to_more(Item::Repair),
            _ => self.back(),
        };
        !matches!(step, Step::Leave)
    }

    fn code(part: u8) -> &'static dyn Door<Self> {
        part::door(part)
    }

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        self.is_whole = false;
        self.language = around.settings().language;
        self.screen = match to {
            To::Screen(At { entry, .. }) => match entry {
                "" => {
                    self.is_whole = true;
                    Screen::Look { for_versions: false }
                }
                "versions" => Screen::Look { for_versions: true },
                "backup" => Screen::backups(),
                "repair" => Screen::Repair,
                "last" => Screen::Ending { is_new: false },
                "done" => Screen::Ending { is_new: true },
                "help" => Screen::Help { scroll: Scroll::default() },
                _ => return None,
            },
            To::File(path) => {
                self.is_about(place(path)?);
                Screen::Describe
            }
            To::Use(_) | To::Errand(_) => return None,
        };
        Some(())
    }

    fn nature(&self) -> Nature {
        if self.not_opened.is_some() {
            return Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL };
        }
        let (says, is_awaited) = match &self.screen {
            Screen::Look { .. }
            | Screen::Describe
            | Screen::Check { .. }
            | Screen::Going { .. }
            | Screen::Ending { .. }
            | Screen::Save { .. }
            | Screen::Repairing { .. }
            | Screen::Backups { is_there: false, .. } => (Says::Signal(Signal::Working), true),
            // Half of the settings of one time and half of another are no settings.
            Screen::Install { .. } | Screen::Restore { .. } | Screen::Recovery(_) => (Says::Critical, true),
            Screen::Done | Screen::Saved | Screen::Restored { .. } | Screen::Repaired { .. } => {
                (Says::Signal(Signal::Done), false)
            }
            Screen::Refused(_)
            | Screen::NoUpdater
            | Screen::Stopped(Some(_))
            | Screen::Failed(_)
            | Screen::Battery
            | Screen::Unsaved
            | Screen::PartsMissing
            | Screen::NotRestored(_)
            | Screen::NotRepaired(_)
            | Screen::NotRestarted(_) => (Says::Signal(Signal::Failed), false),
            _ => (Says::Nothing, false),
        };
        Nature { says, is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        Self::code(self.part()).show(self, to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let reader = Reader::of(around.settings());
        self.language = reader.language;
        if self.not_opened.is_some() {
            if is_ok || touch == Touch::Press(Key::Back) {
                self.not_opened = None;
                return Change::Returned.into();
            }
            return Change::Stay.into();
        }
        let trash = self.trash_key(around.has(TRASH), around.card());
        if trash == Some(Key::Ok) && is_ok || trash.is_some_and(|key| key != Key::Ok && touch == Touch::Press(key)) {
            return Step::Go(Route::to(TRASH));
        }
        if is_ok && let Some(file) = self.changed_file().filter(|_| around.has("files")) {
            return Step::Go(Route::Errand(Errand::Details(file)));
        }
        // A picture that fills the display has no words that say what a key does, so OK comes as any other.
        if let Screen::Pages(_) = &self.screen {
            return self.turn_page(touch, is_ok);
        }
        match touch {
            Touch::Press(Key::Back) => self.back(),
            _ if is_ok => self.ok(reader),
            Touch::Press(Key::Right) if self.has_more() => self.to(Screen::More { selected: 0 }),
            Touch::Press(Key::Down) => match self.below() {
                Some(screen) => self.to(screen),
                None => self.move_by(touch),
            },
            _ => self.move_by(touch),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match &self.screen {
            Screen::Going { .. } => self.to(Screen::Stopped(None)),
            Screen::Check { .. } | Screen::Battery => self.back_to_package(),
            Screen::Look { for_versions: true } => self.back_to_more(Item::Versions),
            Screen::Ready { .. } | Screen::Pages(_) | Screen::Backups { .. } => self.back(),
            Screen::Ending { is_new: false } => self.back_to_more(Item::Last),
            Screen::Save { .. } => self.back_to(Screen::backups()),
            Screen::Repairing { .. } => self.to(Screen::RepairStopped),
            Screen::Restore { .. } => self.to(Screen::NotRestored(ProblemCode::Stopped)),
            Screen::Install { .. } => self.to(Screen::Failed(nobody_knows().into())),
            Screen::Recovery(which) => self.to(Screen::NotRestarted(*which)),
            _ => Step::Leave,
        }
    }

    fn work(&self) -> Option<Work> {
        let chosen = || self.chosen.as_ref().map(|package| package.place.clone());
        Some(match &self.screen {
            Screen::Look { .. } => Work::Look,
            Screen::Battery => Work::WaitForCable,
            Screen::Describe => Work::Describe { place: chosen()? },
            Screen::Check { .. } => Work::Check { place: chosen()? },
            Screen::Going { agreed, reader, .. } | Screen::Install { agreed, reader, .. } => {
                Work::Install { place: chosen()?, agreed: *agreed, reader: *reader }
            }
            Screen::Ready { is_there: false, .. } => Work::News { place: chosen()?, language: self.language },
            Screen::Ending { .. } => Work::Last,
            Screen::Pages(Slide { is_there: false, at, before, .. }) => {
                let (place, is_first) = self.story(*before)?;
                Work::Page { place: place.clone(), is_first, at: *at, language: self.language }
            }
            Screen::Backups { is_there: false, .. } => Work::Backups,
            Screen::Save { to } => Work::Save { to: to.clone() },
            Screen::Restore { from } => Work::Restore { from: from.clone() },
            Screen::Repairing { replaces, .. } => Work::Repair { replaces: *replaces },
            Screen::Recovery(which) => Work::Recovery(*which),
            _ => return None,
        })
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match (with, &self.screen) {
            (Returned::NotOpened(code), _) => self.not_opened = Some(code),
            // There may be room now.
            (Returned::Left, Screen::Refused(_)) => return self.back_to_package(),
            _ => {}
        }
        Change::Returned.into()
    }

    /// The first screen looks again. The others have the one that stands in for them.
    fn sd_card(&mut self, card: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match (&self.screen, card) {
            (Screen::NoCard { .. }, SdCard::Ready { .. }) => self.to(Screen::Look { for_versions: false }),
            _ => Change::Stay.into(),
        }
    }

    fn begins(&mut self, work: &Work) {
        self.end = None;
        match (work, &mut self.screen) {
            (Work::Look, _) => (self.packages, self.chosen) = (Packages::default(), None),
            (Work::Check { .. } | Work::Install { .. }, _) => (self.fits, self.against) = (None, None),
            (Work::News { .. }, Screen::Ready { text, .. }) => *text = Text::default(),
            (_, Screen::Backups { backups, .. }) => *backups = Backups::default(),
            (_, Screen::Pages(slide)) => (slide.filled, slide.text) = (0, Text::default()),
            (_, Screen::Repairing { names, .. }) => *names = Names::default(),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match told {
            Told::Progress { done, total } => {
                let now = percent(done, total);
                let (load, known) = (self.chosen.as_ref().map(|package| package.load), self.speed);
                match &mut self.screen {
                    Screen::Check { percent } => *percent = now.unwrap_or(0),
                    Screen::Going { rest, began, .. } => {
                        let (first, before) = *began.get_or_insert((around.now, done));
                        let speed = Speed::of(done.saturating_sub(before), around.now.wrapping_sub(first));
                        *rest = load.unwrap_or_default().at(done, known, speed.unwrap_or(known));
                    }
                    Screen::Repairing { percent, .. } => *percent = now,
                    _ => return Change::Stay.into(),
                }
                Change::Progress.into()
            }
            Told::Found(found) => self.found_one(work, found),
            Told::Over(Ending::Done) => self.over(work),
            Told::Over(Ending::Failed(code)) => self.failed(work, code),
            Told::Over(Ending::Stopped) => Change::Stay.into(),
        }
    }

    fn fold(&self) -> Option<Spot> {
        let spot = match &self.screen {
            Screen::Ready { .. } | Screen::Nothing | Screen::More { .. } if self.is_home() => "update",
            Screen::Versions { .. } => "update.versions",
            Screen::Backups { .. } => "update.backup",
            Screen::Last { .. } => "update.last",
            Screen::Help { .. } => "update.help",
            _ => return None,
        };
        // Under the first screen, Back would lead somewhere else than before.
        (self.is_whole == (spot == "update")).then(|| Spot::new(spot))
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, NoOptions>) -> Result<(), ProblemCode> {
        let place = |path, around: &mut Around<'_, '_, NoOptions>| {
            place(path).ok_or_else(|| around.refuses(Wrong::value("path")))
        };
        self.is_whole = false;
        self.screen = match request {
            Request::UpdateList(asked) => {
                (self.newest, self.is_whole) = (packages::version(asked.newest), true);
                Screen::Look { for_versions: false }
            }
            Request::UpdateCheck(asked) => {
                self.is_about(place(asked.path, around)?);
                Screen::Check { percent: 0 }
            }
            Request::UpdateInstall(asked) => {
                self.is_about(place(asked.path, around)?);
                // The answer to the check says which options the package expects.
                let agreed = Agreed { unsigned: asked.may_be_unsigned, other_options: true };
                Self::going(agreed, Reader::of(around.settings()))
            }
            Request::UpdateRepair(asked) => Screen::repairing(asked.replaces_changed),
            Request::UpdateLast => Screen::Ending { is_new: false },
            Request::SettingsSave(asked) => {
                Screen::Save { to: if asked.path.is_empty() { None } else { Some(place(asked.path, around)?) } }
            }
            Request::SettingsRestore(asked) => Screen::Restore { from: place(asked.path, around)? },
            Request::DeviceRecovery(asked) => {
                Screen::Recovery(if asked.ours { Recovery::Ours } else { Recovery::Chip })
            }
            _ => return Err(ProblemCode::Unsupported),
        };
        self.asked = request.operation();
        self.language = around.settings().language;
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        let has_other_options = self.chosen.as_ref().is_some_and(|package| package.has_other_options);
        let keeps_radio = self.keeps_radio();
        let trouble = match &self.screen {
            Screen::Refused(trouble) | Screen::Stopped(Some(trouble)) | Screen::Failed(trouble) => Some(trouble),
            _ => None,
        };
        let problem = match (trouble, &self.screen) {
            (Some(trouble), _) => Some(for_program(&trouble.problem, trouble.code.as_str())),
            (None, Screen::NoUpdater) => {
                Some(UpdateProblem { step: "package", reason: "no-updater", file: "updater.bin", code: "" })
            }
            _ => None,
        };
        match (self.asked, &self.end) {
            (Some(Operation::UpdateList), _) => JobFound::UpdateList(UpdateListResult {
                version: self.here(),
                packages: self.said.as_str(),
                has_more: self.packages.is_cut,
            }),
            (Some(Operation::UpdateCheck), _) => {
                let missing = match trouble {
                    Some(Trouble { problem: Problem { reason: Reason::NoRoom(missing), .. }, .. }) => *missing,
                    _ => 0,
                };
                JobFound::UpdateCheck(UpdateCheckResult {
                    fits: self.fits.is_some(),
                    problem,
                    name: self.chosen.as_ref().map_or("", |package| package.name.as_str()),
                    kilobytes: self.fits.unwrap_or(missing),
                    has_other_radio: keeps_radio,
                    has_other_options,
                    news: if self.fits.is_some() { self.said.as_str() } else { "" },
                })
            }
            (Some(Operation::UpdateInstall), _) => JobFound::UpdateInstall(UpdateInstallResult {
                problem,
                is_battery_low: self.is_battery_low(),
                keeps_radio,
            }),
            (Some(Operation::UpdateRepair), Some(End::Repaired(Repaired { back, changed, parts, parts_missing }))) => {
                let names = self.said.as_str();
                JobFound::UpdateRepair(UpdateRepairResult {
                    back: *back,
                    changed: *changed,
                    names,
                    parts: *parts,
                    parts_missing: *parts_missing,
                })
            }
            (Some(Operation::UpdateLast), _) => {
                let Some(last) = &self.last else { return JobFound::UpdateLast(UpdateLastResult::default()) };
                let asked = last.asked.as_ref();
                JobFound::UpdateLast(UpdateLastResult {
                    result: last.result.map_or("", Outcome::name),
                    to: last.name.as_str(),
                    from: asked.map_or("", |asked| asked.from.as_str()),
                    date: asked.map_or("", |asked| asked.date.as_str()),
                    by_program: asked.is_some_and(|asked| asked.by_program),
                    problem: last.problem.map(|problem| for_program(&problem, self.said.as_str())),
                    in_trash: last.thrown,
                })
            }
            (Some(Operation::SettingsSave), Some(End::Saved { bytes })) => {
                JobFound::SettingsSave(SettingsSaveResult { path: self.said.as_str(), bytes: *bytes })
            }
            (Some(Operation::SettingsRestore), Some(End::Restored(Restored { files, .. }))) => {
                JobFound::SettingsRestore(SettingsRestoreResult { files: *files, saved: self.said.as_str() })
            }
            (Some(Operation::DeviceRecovery), _) => JobFound::DeviceRecovery,
            _ => JobFound::Unknown,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::scenes(give);
    }
}
