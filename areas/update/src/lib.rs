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
    Against, Agreed, Last, Outcome, Package, Packages, Place, RadioStack, VERSION, Version, news_in, version,
};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, SettingsRestoreResult, SettingsSaveResult, UpdateCheckResult,
    UpdateInstallResult, UpdateLastResult, UpdateListResult, UpdateProblem, UpdateRepairResult,
};
use oxiflipper_ui::{
    Area, Around, At, Card, CardProblem, CardTrouble, Change, Ending, Entry, Errand, Language, Nature, NoOptions,
    Returned, Route, Says, SdCard, Shown, Sight, Spot, Step, Thing, To, Told,
};
use oxiflipper_update::{Part, Problem, Reason, Repaired, Step as Stage};
use oxiflipper_updating::{COPIED, Reader};

mod doing;
mod scenes;
mod show;
mod words;
mod work;

use doing::MOST_CHANGED;
pub use doing::{Asker, Ports, install, look, recover, repair, restore, work};
pub use work::{Found, Recovery, Work};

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
    /// The version in use.
    here: &'static str,
    /// What a program asked for, for the answer.
    asked: Option<Operation>,
    /// The text of that answer.
    said: Text<480>,
    /// The files did not open over this screen, and the person has to know why nothing happened.
    not_opened: Option<ProblemCode>,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the texts in")]
enum Screen {
    Look {
        for_versions: bool,
    },
    Describe,
    Ready,
    Nothing,
    /// The first screen without a card, or with one that cannot be read. What needs none is under it.
    NoCard {
        is_there: bool,
    },
    Unknown {
        selected: usize,
    },
    Battery,
    /// Before the update: what it brings and this one leaves as it is.
    Bluetooth,
    Options,
    Refused(Trouble),
    /// The package is of another firmware, and none of ours is there that has what installs it.
    NoUpdater,
    Check {
        percent: u8,
    },
    Copy {
        percent: u8,
        agreed: Agreed,
        reader: Reader,
    },
    Stopped(Option<Trouble>),
    Install {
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
    News {
        text: Text<NEWS>,
        is_there: bool,
        scroll: Scroll,
        language: Language,
        before: BeforeNews,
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
    Restored,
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
    /// What a package brings to be seen once, after [`Screen::Done`].
    Pictures(Slide),
}

/// One picture of several.
struct Slide {
    /// Counted from 0.
    at: u8,
    /// How many there are. Nobody knows before the first of them.
    count: u8,
    width: u8,
    height: u8,
    /// So many bytes of `rows` came.
    filled: u16,
    is_there: bool,
    rows: [u8; 1024],
}

impl Slide {
    const fn at(at: u8) -> Self {
        Self { at, count: 0, width: 0, height: 0, filled: 0, is_there: false, rows: [0; 1024] }
    }

    fn picture(&self) -> Option<Drawing<'_>> {
        Drawing::of(self.width.into(), self.height.into(), &self.rows)
    }
}

/// What a work found, as far as nothing else keeps it.
#[derive(Clone, Copy)]
enum End {
    Against(Against),
    NotBegun(Problem),
    Saved { bytes: u32 },
    Restored { files: u32 },
    Repaired(Repaired),
}

/// The screen that a [`Screen::Problem`] says more about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Before {
    Refused,
    Stopped,
    Failed,
    Done,
}

/// The screen that a [`Screen::News`] was opened from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BeforeNews {
    More,
    Package,
    Done,
}

/// What went wrong, with the code that Momentum has for it.
#[derive(Clone, Debug)]
struct Trouble {
    problem: Problem,
    code: Text<8>,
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

/// The longest text of what is new, in bytes.
const NEWS: usize = 1024;

type Names = [Option<Place>; MOST_CHANGED];

/// The newest copies of the settings.
#[derive(Default)]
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

/// Some of the screens, with the works that they start. A device that has no room for the whole area at once takes one of
/// these at a time, and each has a function of its own that draws it and one that does its works.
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

impl Update {
    /// The one that has the screen which is on.
    pub const fn group(&self) -> Group {
        match &self.screen {
            Screen::Look { .. }
            | Screen::Describe
            | Screen::Ready
            | Screen::Nothing
            | Screen::NoCard { .. }
            | Screen::Ending { .. }
            | Screen::Done
            | Screen::Last { .. }
            | Screen::News { .. }
            | Screen::More { .. }
            | Screen::Versions { .. }
            | Screen::Backups { .. }
            | Screen::Save { .. }
            | Screen::Saved
            | Screen::Unsaved
            | Screen::AskRestore { .. }
            | Screen::Pictures(_)
            | Screen::Help { .. } => Group::Look,
            Screen::Unknown { .. }
            | Screen::Battery
            | Screen::Bluetooth
            | Screen::Options
            | Screen::Refused(_)
            | Screen::NoUpdater
            | Screen::Check { .. }
            | Screen::Copy { .. }
            | Screen::Stopped(_)
            | Screen::Install { .. }
            | Screen::Failed(_)
            | Screen::Problem { .. }
            | Screen::Recovery(_)
            | Screen::NotRestarted(_) => Group::Install,
            Screen::Restore { .. } | Screen::Restored | Screen::NotRestored(_) => Group::Restore,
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
            here: VERSION,
            asked: None,
            said: Text::default(),
            not_opened: None,
        }
    }

    /// For a package that is not read yet.
    fn about(place: Place, screen: Screen) -> Self {
        let chosen = Package {
            place,
            name: Text::default(),
            news: None,
            radio: RadioStack::AsItIs,
            has_other_options: false,
            wrong: None,
        };
        Self { chosen: Some(chosen), ..Self::new(screen, false) }
    }

    fn items(&self) -> impl Iterator<Item = Item> {
        let (has_news, has_last) = (self.with_news(BeforeNews::More).is_some(), self.has_last);
        let all = [Item::News, Item::Versions, Item::Backup, Item::Repair, Item::Last, Item::Help];
        all.into_iter().filter(move |item| match item {
            Item::News => has_news,
            Item::Last => has_last,
            _ => true,
        })
    }

    /// The package whose text of what is new there is to read: the one that is offered, or that of the version in use.
    fn with_news(&self, before: BeforeNews) -> Option<&Place> {
        if before == BeforeNews::Done {
            return self.last.as_ref()?.news.as_ref();
        }
        let here = || version(self.here).and_then(|here| self.packages.of(here));
        let package = self.chosen.as_ref().or_else(|| here().filter(|_| before == BeforeNews::More))?;
        package.news.map(|_| &package.place)
    }

    /// Whether this is the first screen, with all the others under it.
    fn is_home(&self) -> bool {
        self.is_whole && !self.is_picked
    }

    /// The first screen, once the device looked.
    fn home(&self) -> Screen {
        match &self.chosen {
            Some(_) => Screen::Ready,
            None if self.has_looked => Screen::Nothing,
            None => Screen::Look { for_versions: false },
        }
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
            Some(Package { wrong: None, name, .. }) if !name.as_str().is_empty() => self.back_to(Screen::Ready),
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
            Screen::Ready => self.back_from_package(),
            Screen::Unknown { .. }
            | Screen::Battery
            | Screen::Bluetooth
            | Screen::Options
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
            Screen::News { before, .. } => match before {
                BeforeNews::More => self.back_to_more(Item::News),
                BeforeNews::Package => self.back_to(Screen::Ready),
                BeforeNews::Done => self.back_to(Screen::Done),
            },
            Screen::More { .. } => {
                let home = self.home();
                self.back_to(home)
            }
            Screen::Versions { .. } => self.back_to_more(Item::Versions),
            Screen::Backups { .. } => self.back_to_more(Item::Backup),
            Screen::Last { .. } => self.back_to_more(Item::Last),
            Screen::Help { .. } => self.back_to_more(Item::Help),
            Screen::Saved | Screen::Unsaved | Screen::AskRestore { .. } | Screen::Restored | Screen::NotRestored(_) => {
                self.back_to(Screen::backups())
            }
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
        let here = version(self.here);
        self.chosen = self.packages.newest().filter(|package| package.version() > here).cloned();
    }

    fn ok(&mut self, reader: Reader) -> Step {
        let language = reader.language;
        let has_other_options = self.chosen.as_ref().is_some_and(|package| package.has_other_options);
        match &self.screen {
            Screen::Ready => self.to(Screen::Unknown { selected: 0 }),
            Screen::Unknown { selected: 0 } | Screen::Failed(_) => self.back_to_package(),
            Screen::Unknown { .. } if self.keeps_radio() => self.to(Screen::Bluetooth),
            Screen::Unknown { .. } | Screen::Bluetooth if has_other_options => self.to(Screen::Options),
            Screen::Unknown { .. } | Screen::Battery | Screen::Bluetooth | Screen::Options | Screen::Stopped(_) => {
                // One that expects other options said so on the way here.
                let agreed = Agreed { unsigned: true, other_options: has_other_options };
                self.to(Screen::Copy { percent: 0, agreed, reader })
            }
            Screen::More { selected } => {
                let Some(item) = self.items().nth(*selected) else { return Change::Stay.into() };
                let screen = match item {
                    Item::News => Screen::news(BeforeNews::More, language),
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
            Screen::Done if self.last.as_ref().is_some_and(|last| last.has_pictures) => {
                self.to(Screen::Pictures(Slide::at(0)))
            }
            Screen::Done
            | Screen::Saved
            | Screen::Unsaved
            | Screen::Restored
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
        Some(Thing { path: Line::from_format(format_args!("/ext/{path}")), name: Line::of(name), parts: &[] })
    }

    /// The firmware of the last update is there, and its files are not.
    fn is_without_files(&self) -> bool {
        self.last.as_ref().is_some_and(|last| last.result == Some(Outcome::WithoutFiles))
    }

    /// The screen that offers a package, or that says what is wrong with it.
    fn open_package(&mut self, package: Package) -> Step {
        let screen = match package.wrong {
            Some(reason) => Screen::Refused(description(reason).into()),
            None => Screen::Ready,
        };
        self.chosen = Some(package);
        self.to(screen)
    }

    /// What Down opens, where the picture says that it does.
    fn below(&self, language: Language) -> Option<Screen> {
        let (trouble, before) = match &self.screen {
            Screen::Ready | Screen::Nothing | Screen::NoCard { .. } if self.is_home() => {
                return Some(Screen::More { selected: 0 });
            }
            Screen::Ready => {
                self.with_news(BeforeNews::Package)?;
                return Some(Screen::news(BeforeNews::Package, language));
            }
            Screen::Done => match self.last.as_ref()? {
                Last { problem: Some(problem), .. } => ((*problem).into(), Before::Done),
                Last { news: Some(_), .. } => return Some(Screen::news(BeforeNews::Done, language)),
                _ => return None,
            },
            Screen::Refused(trouble) => (trouble.clone(), Before::Refused),
            Screen::Stopped(Some(trouble)) => (trouble.clone(), Before::Stopped),
            Screen::Failed(trouble) => (trouble.clone(), Before::Failed),
            _ => return None,
        };
        Some(Screen::Problem { trouble, scroll: Scroll::default(), before })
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
            | Screen::News { scroll, .. }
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
                None => Screen::Ready,
            },
            (Work::Install { .. }, Some(End::NotBegun(problem))) => Screen::Stopped(Some(problem.into())),
            (Work::Check { .. } | Work::Install { .. }, Some(End::Against(against))) => match against {
                Against { problem: Some(problem), .. }
                    if matches!(work, Work::Install { .. })
                        && matches!(problem.reason, Reason::CardRead | Reason::CardWrite) =>
                {
                    Screen::Stopped(Some(problem.into()))
                }
                Against { problem: Some(problem), .. } => Screen::Refused(problem.into()),
                Against { has_no_updater: true, .. } => Screen::NoUpdater,
                Against { battery: Some(_), .. } => Screen::Battery,
                _ => Screen::Options,
            },
            (Work::Check { .. } | Work::WaitForCable, _) => {
                let news = self.chosen.as_ref().and_then(|package| package.news.map(|language| (package, language)));
                self.said = news.map_or_else(Text::default, |(package, language)| {
                    let (folder, name) = (package.folder(), news_in(language));
                    let between = if folder.is_empty() { "" } else { "/" };
                    Text::from_format(format_args!("/ext/{folder}{between}{name}"))
                });
                Screen::Ready
            }
            (Work::News { .. }, _) => {
                if let Screen::News { is_there, .. } = &mut self.screen {
                    *is_there = true;
                }
                return Change::Opened.into();
            }
            (Work::Picture { .. }, _) => {
                if let Screen::Pictures(slide) = &mut self.screen {
                    slide.is_there = true;
                }
                return Change::Stay.into();
            }
            (Work::Backups, _) => {
                if let Screen::Backups { is_there, .. } = &mut self.screen {
                    *is_there = true;
                }
                return Change::Opened.into();
            }
            (Work::Last { .. }, _) => {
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
            (Work::Restore { .. }, Some(End::Restored { .. })) => {
                self.end = end;
                Screen::Restored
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
        // Other things have the memory. Only the person can close them.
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
            (Work::Install { .. }, ProblemCode::Refused) => Screen::Ready,
            (Work::Install { .. }, _) => Screen::Stopped(Some(Stage::Check.problem(Reason::CardRead).into())),
            (Work::Save { .. }, _) => Screen::Unsaved,
            (Work::Restore { .. }, _) => Screen::NotRestored(code),
            (Work::Repair { .. }, _) => Screen::NotRepaired(code),
            (Work::Recovery(which), _) => Screen::NotRestarted(*which),
            (Work::WaitForCable, _) => Screen::Ready,
            (Work::News { .. }, _) => return self.back(),
            // It is only something nice to see.
            (Work::Picture { .. }, _) => return Step::Leave,
            _ => return self.not_read(code),
        };
        self.to(screen)
    }

    fn found_one(&mut self, work: &Work, found: Found) -> Step {
        match (work, found) {
            (Work::Look, Found::Package(package)) => self.packages.push(package),
            (Work::Look, Found::Unnamed) => self.packages.is_cut = true,
            (Work::Look, Found::HasLast) => self.has_last = true,
            (_, Found::Package(package)) => self.chosen = Some(package),
            (_, Found::Fits { kilobytes }) => self.fits = Some(kilobytes),
            // It is the same work, and nothing stops it from here on.
            (Work::Install { agreed, reader, .. }, Found::Installing) => {
                return self.to(Screen::Install { agreed: *agreed, reader: *reader });
            }
            (_, Found::Text(piece)) => {
                if let Screen::News { text, .. } = &mut self.screen {
                    let _ = piece.as_str().chars().all(|letter| text.push(letter));
                }
            }
            (_, Found::Picture { width, height, count }) => {
                if let Screen::Pictures(slide) = &mut self.screen {
                    (slide.width, slide.height, slide.count) = (width, height, count);
                }
            }
            (_, Found::Rows(rows)) => {
                if let Screen::Pictures(slide) = &mut self.screen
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
            (_, Found::Restored { files }) => self.end = Some(End::Restored { files }),
            (_, Found::Repaired(done)) => self.end = Some(End::Repaired(done)),
            (_, Found::Installing | Found::Unnamed | Found::HasLast) => {}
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
    fn news(before: BeforeNews, language: Language) -> Self {
        Self::News { text: Text::default(), is_there: false, scroll: Scroll::default(), language, before }
    }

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

/// How the person reads now. An update that began keeps it, because the updater cannot ask again.
fn reader(around: &Around<'_, '_, NoOptions>) -> Reader {
    let settings = around.settings();
    Reader { language: settings.language, turn: settings.turn }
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
        guests: &[],
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
        let screen = match to {
            To::Screen(At { entry, .. }) => match entry {
                "" => return Some(Self::new(Screen::Look { for_versions: false }, true)),
                "versions" => Screen::Look { for_versions: true },
                "backup" => Screen::backups(),
                "repair" => Screen::Repair,
                "last" => Screen::Ending { is_new: false },
                "done" => Screen::Ending { is_new: true },
                "help" => Screen::Help { scroll: Scroll::default() },
                _ => return None,
            },
            To::File(path) => return Some(Self::about(place(path)?, Screen::Describe)),
            To::Use(_) | To::Errand(_) => return None,
        };
        Some(Self::new(screen, false))
    }

    fn nature(&self) -> Nature {
        if self.not_opened.is_some() {
            return Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL };
        }
        let (says, is_awaited) = match &self.screen {
            Screen::Look { .. }
            | Screen::Describe
            | Screen::Check { .. }
            | Screen::Copy { .. }
            | Screen::Ending { .. }
            | Screen::Save { .. }
            | Screen::Repairing { .. }
            | Screen::News { is_there: false, .. }
            | Screen::Backups { is_there: false, .. } => (Says::Signal(Signal::Working), true),
            // Half of the settings of one time and half of another are no settings.
            Screen::Install { .. } | Screen::Restore { .. } | Screen::Recovery(_) => (Says::Critical, true),
            Screen::Done | Screen::Saved | Screen::Restored | Screen::Repaired { .. } => {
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
        match self.not_opened {
            Some(code) => show::not_opened(to, code, sight.language()),
            None => self.draw(to, sight),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let reader = reader(around);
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
        // No words on a picture say what a key does, so OK comes as any other.
        if let Screen::Pictures(slide) = &mut self.screen {
            slide.at = match touch {
                Touch::Press(Key::Ok | Key::Right) if slide.at + 1 < slide.count => slide.at + 1,
                Touch::Press(Key::Left) if slide.at > 0 => slide.at - 1,
                Touch::Press(Key::Back) => return Step::Leave,
                Touch::Press(Key::Ok | Key::Right) if slide.is_there => return Step::Leave,
                _ => return Change::Stay.into(),
            };
            slide.is_there = false;
            return Change::Moved.into();
        }
        match touch {
            Touch::Press(Key::Back) => self.back(),
            _ if is_ok => self.ok(reader),
            Touch::Press(Key::Down) => match self.below(reader.language) {
                Some(screen) => self.to(screen),
                None => self.move_by(touch),
            },
            _ => self.move_by(touch),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match &self.screen {
            Screen::Copy { .. } => self.to(Screen::Stopped(None)),
            Screen::Check { .. } | Screen::Battery => self.back_to_package(),
            Screen::Look { for_versions: true } => self.back_to_more(Item::Versions),
            Screen::News { .. } | Screen::Backups { .. } => self.back(),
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
            Screen::Copy { agreed, reader, .. } | Screen::Install { agreed, reader } => {
                Work::Install { place: chosen()?, agreed: *agreed, reader: *reader }
            }
            Screen::News { is_there: false, language, before, .. } => {
                Work::News { place: self.with_news(*before)?.clone(), language: *language }
            }
            Screen::Ending { is_new } => Work::Last { is_new: *is_new },
            Screen::Pictures(Slide { is_there: false, at, .. }) => Work::Picture { at: *at },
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
            (Returned::Left, Screen::Refused(_) | Screen::NoUpdater) => return self.back_to_package(),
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
            (_, Screen::News { text, .. }) => *text = Text::default(),
            (_, Screen::Backups { backups, .. }) => *backups = Backups::default(),
            (_, Screen::Pictures(slide)) => slide.filled = 0,
            (_, Screen::Repairing { names, .. }) => *names = Names::default(),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match told {
            Told::Progress { done, total } => {
                let now = percent(done, total);
                match &mut self.screen {
                    Screen::Check { percent } => *percent = now.unwrap_or(0),
                    Screen::Copy { percent, .. } => {
                        *percent = (u16::from(now.unwrap_or(0)) * u16::from(COPIED) / 100) as u8;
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
            Screen::Ready | Screen::Nothing | Screen::More { .. } if self.is_home() => "update",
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

    fn ask(request: &Request<'_>, around: &mut Around<'_, '_, NoOptions>) -> Result<Self, ProblemCode> {
        let place = |path| place(path).ok_or(ProblemCode::Invalid);
        let update = match request {
            Request::UpdateList(asked) => {
                Self { newest: version(asked.newest), ..Self::new(Screen::Look { for_versions: false }, true) }
            }
            Request::UpdateCheck(asked) => Self::about(place(asked.path)?, Screen::Check { percent: 0 }),
            Request::UpdateInstall(asked) => {
                // The answer to the check says which options the package expects.
                let agreed = Agreed { unsigned: asked.may_be_unsigned, other_options: true };
                Self::about(place(asked.path)?, Screen::Copy { percent: 0, agreed, reader: reader(around) })
            }
            Request::UpdateRepair(asked) => Self::new(Screen::repairing(asked.replaces_changed), false),
            Request::UpdateLast => Self::new(Screen::Ending { is_new: false }, false),
            Request::SettingsSave(asked) => {
                let to = if asked.path.is_empty() { None } else { Some(place(asked.path)?) };
                Self::new(Screen::Save { to }, false)
            }
            Request::SettingsRestore(asked) => Self::new(Screen::Restore { from: place(asked.path)? }, false),
            Request::DeviceRecovery(asked) => {
                let which = if asked.ours { Recovery::Ours } else { Recovery::Chip };
                Self::new(Screen::Recovery(which), false)
            }
            _ => return Err(ProblemCode::Unsupported),
        };
        Ok(Self { asked: request.operation(), ..update })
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
                version: self.here,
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
            (Some(Operation::SettingsRestore), Some(End::Restored { files })) => {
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
