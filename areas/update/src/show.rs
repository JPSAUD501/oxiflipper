// SPDX-License-Identifier: GPL-3.0-only

//! What each screen looks like.

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Details, Fact, Icon, Ink, Journey, Line, List, Message, Name, Page, Picture,
    Progress, Question, Row, Text, View,
};
use oxiflipper_packages::{Last, Outcome, Package, RadioStack, version};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Both, Language, NoOptions, Shown, Sight,
    words::{card, common},
};
use oxiflipper_update::{Problem, Reason, Step};

use crate::{
    Before, BeforeNews, COPIED, COPY, Group, Item, Names, Recovery, Screen, Trouble, Update,
    words::{self, *},
};

/// The hardware that this firmware is for, and nothing else.
const TARGET: u32 = 7;

fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Content<'a> {
    Content::Message(Message { picture, heading, body, progress: None })
}

impl Update {
    pub(crate) fn draw(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match self.group() {
            Group::Look => self.draw_look(to, sight),
            Group::Install => self.draw_install(to, sight),
            Group::Restore => self.draw_restore(to, sight),
            Group::Repair => self.draw_repair(to, sight),
        }
    }

    /// The screens of [`Group::Look`].
    pub fn draw_look(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words: Both| sight.say(words), sight.language());
        let title = say(UPDATE);
        let stop = Some(say(common::STOP));
        let more = self.is_home().then(|| say(MORE));
        let name = self.chosen.as_ref().map_or("", |package| package.name.as_str());
        let view = |icon, heading: Both, body: &'static str| View::new(title, message(icon, say(heading), body));
        let close = Some(Action::press(say(CLOSE)));
        let trash = self.trash_key(sight.has(crate::TRASH), sight.card());
        match &self.screen {
            Screen::Look { for_versions } => {
                to.view(
                    if *for_versions { "versions" } else { "look" },
                    &View { back: stop, ..View::new(title, Content::Loading(say(LOOKING))) },
                );
            }
            Screen::Describe => {
                to.view("ready", &View { back: stop, ..View::new(title, Content::Loading(say(common::OPENING))) });
            }
            Screen::Ready => {
                let more = more.or_else(|| self.with_news(BeforeNews::Package).map(|_| say(words::NEWS)));
                let content = message(Picture::Icon(Icon::Update), name, say(self.about_it()));
                let action = Some(Action::press(say(INSTALL)));
                to.view("ready", &View { action, more, ..View::new(title, content) });
            }
            Screen::Nothing => {
                let is_newest = self.newest.is_some() && self.newest <= version(self.here);
                let (icon, heading, body) = if is_newest {
                    (Icon::Check, UP_TO_DATE, words::is_newest(self.here, language))
                } else {
                    (Icon::Update, NOTHING_NEW, words::you_have(self.here, language))
                };
                let content = message(Picture::Icon(icon), say(heading), body.as_str());
                to.view("none", &View { more, ..View::new(title, content) });
            }
            Screen::NoCard { is_there } => {
                let (heading, body) =
                    if *is_there { (card::NOT_READ, card::TRY_ANOTHER) } else { (card::MISSING, COME_ON_IT) };
                to.view("none", &View { more, ..view(Picture::Icon(Icon::SdCard), heading, say(body)) });
            }
            Screen::Ending { is_new } => {
                to.view(
                    if *is_new { "done" } else { "last" },
                    &View { back: stop, ..View::new(title, Content::Loading(say(common::OPENING))) },
                );
            }
            Screen::Done => {
                let last = self.last.as_ref();
                let (thrown, is_without) = (last.map_or(0, |last| last.thrown), self.is_without_files());
                let in_trash = words::in_trash(thrown, language);
                let body = match thrown {
                    _ if is_without => say(NO_FILES),
                    _ if matches!(last, Some(Last { problem: Some(Problem { step: Step::Restore, .. }), .. })) => {
                        say(SETTINGS_LOST)
                    }
                    0 => say(AS_BEFORE),
                    _ => in_trash.as_str(),
                };
                let more = self.below(language).map(|below| match below {
                    Screen::News { .. } => say(words::NEWS),
                    _ => say(common::DETAILS),
                });
                let more = trash.map(|_| say(WHICH_ONES)).or(more);
                let action = if is_without { Some(Action::press(say(REPAIR)).commits()) } else { close };
                to.view(
                    "done",
                    &View { action, more, ..View::new(title, message(Picture::Dolphin, say(UPDATED), body)) },
                );
            }
            Screen::Pictures(slide) => {
                let Some(picture) = slide.picture() else {
                    to.view("pictures", &View::new("", Content::Loading(say(common::OPENING))));
                    return;
                };
                // It has the shape of the display as that is built, and stays so when the device is held upright.
                let draw = |canvas: &mut Canvas<'_>| {
                    let (long, short) = (canvas.width().max(canvas.height()), canvas.width().min(canvas.height()));
                    let (left, top) = ((long - picture.width()) / 2, (short - picture.height()) / 2);
                    for (x, y) in picture.dots() {
                        let (x, y) = (left + x, top + y);
                        let (x, y) = if canvas.is_portrait() { (short - 1 - y, x) } else { (x, y) };
                        canvas.dot(x, y, Ink::Dark);
                    }
                };
                to.view("pictures", &View::new("", Content::Drawing(&draw)));
            }
            Screen::Last { scroll } => match &self.last {
                Some(last) => show_last(to, last, scroll, trash.is_some(), language),
                None => to.view("last", &View::new(say(LAST), message(Picture::Icon(Icon::Clock), say(NO_UPDATE), ""))),
            },
            Screen::News { is_there: false, .. } => {
                let content = Content::Loading(say(common::OPENING));
                to.view("news", &View { back: stop, ..View::new(say(words::NEWS), content) });
            }
            Screen::News { text, scroll, .. } => {
                to.view("news", &View::new(say(words::NEWS), Content::Page(Page::new(text.as_str(), scroll))));
            }
            Screen::More { selected } => {
                let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
                    let Some(item) = self.items().nth(at) else { return };
                    let open = Action::press(say(common::OPEN));
                    give(match item {
                        Item::News => Row::new(say(words::NEWS), open).icon(Icon::Star),
                        Item::Versions => Row::new(say(VERSIONS), open).icon(Icon::Update).detail(Detail::More),
                        Item::Backup => Row::new(say(BACKUP), open).icon(Icon::Disk).detail(Detail::More),
                        Item::Repair => Row::of(Action::press(say(REPAIR_FILES)).commits()).icon(Icon::Tools),
                        Item::Last => Row::new(say(LAST), open).icon(Icon::Clock),
                        Item::Help => Row::new(say(HELP), open).icon(Icon::Info),
                    });
                };
                let list = List { count: self.rows(), selected: *selected, row: &row, empty: None };
                to.view("more", &View::new(title, Content::List(list)));
            }
            Screen::Versions { selected } => {
                let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
                    let Some(package) = self.packages.get(at) else { return give(Row::fact(say(common::NOT_ALL), "")) };
                    let is_here = package.version().is_some() && package.version() == version(self.here);
                    let icon = match package.wrong {
                        Some(_) => Icon::Warning,
                        None if is_here => Icon::Check,
                        None => Icon::Update,
                    };
                    let row = Row::new(Name(package.name.as_str()), Action::press(say(common::OPEN))).icon(icon);
                    // Two can have the same name, and then only the folder tells them apart.
                    let folder = Detail::Text(Name(package.folder()).into());
                    give(if at == *selected && !package.folder().is_empty() { row.detail(folder) } else { row });
                };
                let picture = Picture::Icon(Icon::Folder);
                let empty = Message { picture, heading: say(NONE_YET), body: say(COPY_ONE), progress: None };
                let list = List { count: self.rows(), selected: *selected, row: &row, empty: Some(empty) };
                to.view("versions", &View::new(say(VERSIONS), Content::List(list)));
            }
            Screen::Backups { is_there: false, .. } => {
                let content = Content::Loading(say(common::OPENING));
                to.view("backup", &View { back: stop, ..View::new(say(BACKUP), content) });
            }
            Screen::Backups { backups, selected, .. } => {
                let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
                    let Some(at) = at.checked_sub(1) else {
                        return give(Row::of(Action::press(say(SAVE_NOW)).commits()));
                    };
                    let Some(name) = backups.get(at) else { return give(Row::fact(say(common::NOT_ALL), "")) };
                    give(Row::new(Name(copy(name, language).as_str()), Action::press(say(RESTORE))));
                };
                let list = List { count: self.rows(), selected: *selected, row: &row, empty: None };
                to.view("backup", &View::new(say(BACKUP), Content::List(list)));
            }
            Screen::Save { .. } => {
                to.view("backup.saving", &View { back: stop, ..View::new(say(BACKUP), Content::Loading(say(SAVING))) });
            }
            Screen::Saved => {
                let content = message(Picture::Icon(Icon::Check), say(SAVED), say(IN_BACKUP));
                to.view("backup.saved", &View { action: close, ..View::new(say(BACKUP), content) });
            }
            Screen::Unsaved => {
                let content = message(Picture::Icon(Icon::Warning), say(NOT_SAVED), say(CHECK_CARD));
                to.view("backup.not-saved", &View { action: close, ..View::new(say(BACKUP), content) });
            }
            Screen::AskRestore { name, selected } => {
                let answers = [Action::press(say(common::KEEP)), Action::press(say(RESTORE)).commits()];
                let copy = copy(name.as_str(), language);
                let question = Question {
                    icon: Icon::Settings,
                    thing: Name(copy.as_str()),
                    words: say(SAVED_FIRST),
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                to.view("backup.restore", &View::new(say(CHANGE_ALL), Content::Question(question)));
            }
            Screen::Help { scroll } => {
                to.view("help", &View::new(say(HELP), Content::Page(Page::new(say(HELP_TEXT), scroll))));
            }
            _ => {}
        }
    }

    /// The screens of [`Group::Install`].
    pub fn draw_install(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words: Both| sight.say(words), sight.language());
        let title = say(UPDATE);
        let stop = Some(say(common::STOP));
        let package = self.chosen.as_ref();
        let name = package.map_or("", |package| package.name.as_str());
        let view = |icon, heading: Both, body: &'static str| View::new(title, message(icon, say(heading), body));
        let close = Some(Action::press(say(CLOSE)));
        let trash = self.trash_key(sight.has(crate::TRASH), sight.card());
        match &self.screen {
            Screen::Unknown { selected } => {
                let answers = [Action::press(say(common::NO)), Action::press(say(INSTALL)).commits()];
                let unsigned = words::unsigned(package.map_or("", Package::folder), language);
                let question = Question {
                    icon: Icon::Shield,
                    thing: Name(name),
                    words: unsigned.as_str(),
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                to.view("unknown", &View::new(say(TRUST), Content::Question(question)));
            }
            Screen::Battery => {
                let action = Some(Action::press(say(common::TRY_AGAIN)).commits());
                to.view("battery", &View { action, ..view(Picture::Icon(Icon::Power), BATTERY, say(PLUG_IT)) });
            }
            Screen::Bluetooth => {
                let action = Some(Action::press(say(INSTALL)).commits());
                let is_known = matches!(
                    package,
                    Some(Package { radio: RadioStack::Stays { there: Some(_), .. }, .. })
                );
                let body = say(if is_known { OTHER_BLUETOOTH } else { UNKNOWN_BLUETOOTH });
                let view = view(Picture::Icon(Icon::Bluetooth), BLUETOOTH, body);
                to.view("bluetooth", &View { action, ..view });
            }
            Screen::Options => {
                let action = Some(Action::press(say(INSTALL)).commits());
                to.view(
                    "options",
                    &View { action, ..view(Picture::Icon(Icon::Settings), CHIP_STAYS, say(OTHER_OPTIONS)) },
                );
            }
            Screen::Refused(trouble) => {
                let missing;
                let (heading, body) = match trouble.problem.reason {
                    Reason::NotWhole => (NOT_WHOLE, say(COPY_ALL)),
                    Reason::OtherModel(_) => (OTHER_FLIPPER, say(OTHER_MODEL)),
                    Reason::TooOld(_) => (TOO_OLD, say(GET_NEWER)),
                    Reason::NoRoom(kilobytes) => {
                        missing = words::missing(kilobytes, language);
                        (card::FULL, missing.as_str())
                    }
                    Reason::CardRead | Reason::CardWrite => (card::NOT_READ, say(card::TRY_ANOTHER)),
                    _ => (DAMAGED, say(COPY_AGAIN)),
                };
                let body = words::and_battery(body, self.is_battery_low(), language);
                let content = message(Picture::Icon(Icon::Warning), say(heading), body.as_str());
                let action = trash.map(|_| Action::press(say(TRASH)));
                to.view("refused", &View { action, more: Some(say(common::DETAILS)), ..View::new(title, content) });
            }
            Screen::NoUpdater => {
                let body = words::and_battery(say(PUT_OURS_BESIDE), self.is_battery_low(), language);
                let content = message(Picture::Icon(Icon::Warning), say(NO_UPDATER), body.as_str());
                to.view("no-updater", &View::new(title, content));
            }
            Screen::Check { percent } | Screen::Copy { percent, .. } => {
                let (name, heading) =
                    if matches!(self.screen, Screen::Check { .. }) { ("check", CHECKING) } else { ("copy", COPYING) };
                let journey = Journey { heading: say(heading), body: say(CAN_STOP), percent: *percent };
                to.view(name, &View { back: stop, ..View::new(title, Content::Journey(journey)) });
            }
            Screen::Stopped(trouble) => {
                let (icon, heading, body, label) = match trouble {
                    None => (Icon::Stop, COPY_STOPPED, NOTHING_CHANGED, INSTALL),
                    Some(_) => (Icon::Warning, COPY_FAILED, SEE_CARD, common::TRY_AGAIN),
                };
                let (action, more) =
                    (Some(Action::press(say(label)).commits()), trouble.as_ref().map(|_| say(common::DETAILS)));
                to.view("stopped", &View { action, more, ..view(Picture::Icon(icon), heading, say(body)) });
            }
            Screen::Install { .. } => {
                let journey = Journey { heading: say(INSTALLING), body: say(NOT_OFF), percent: COPIED };
                to.view("install", &View::new(title, Content::Journey(journey)));
            }
            Screen::Failed(_) => {
                let (action, more) = (Some(Action::press(say(common::KEEP))), Some(say(common::DETAILS)));
                let view = view(Picture::Icon(Icon::Warning), NOT_INSTALLED, say(STILL_HERE));
                to.view("failed", &View { action, more, ..view });
            }
            Screen::Problem { trouble, scroll, before } => {
                self.show_problem(to, trouble, scroll, *before, language);
            }
            Screen::Recovery(Recovery::Chip) => {
                let content = message(Picture::Icon(Icon::Usb), say(CONNECT), say(TO_LEAVE));
                to.view("computer", &View::new(say(FROM_COMPUTER), content));
            }
            Screen::Recovery(Recovery::Ours) => {
                let content = message(Picture::Icon(Icon::Tools), say(BLUE_LIGHT), say(RECOVERY_KEYS));
                to.view("recovery", &View::new(say(RECOVERY), content));
            }
            Screen::NotRestarted(which) => {
                let (name, title) = match which {
                    Recovery::Chip => ("computer.failed", FROM_COMPUTER),
                    Recovery::Ours => ("recovery.failed", RECOVERY),
                };
                let content = message(Picture::Icon(Icon::Warning), say(DID_NOT_START), say(NOTHING_CHANGED));
                to.view(name, &View { action: close, ..View::new(say(title), content) });
            }
            _ => {}
        }
    }

    /// The screens of [`Group::Restore`].
    pub fn draw_restore(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let say = |words: Both| sight.say(words);
        let close = Some(Action::press(say(CLOSE)));
        match &self.screen {
            Screen::Restore { .. } => {
                let progress = Some(Progress::Unknown);
                let (picture, heading) = (Picture::Icon(Icon::Settings), say(RESTORING));
                let content = Content::Message(Message { picture, heading, body: say(NOT_OFF), progress });
                to.view("backup.restoring", &View::new(say(BACKUP), content));
            }
            Screen::Restored => {
                let content = message(Picture::Icon(Icon::Check), say(RESTORED), say(AS_BEFORE));
                to.view("backup.restored", &View { action: close, ..View::new(say(BACKUP), content) });
            }
            Screen::NotRestored(code) => {
                let (heading, body) = match code {
                    ProblemCode::Invalid | ProblemCode::NotFound => (NOT_RESTORED, COPY_DAMAGED),
                    _ => (NOT_RESTORED, CHECK_CARD),
                };
                let content = message(Picture::Icon(Icon::Warning), say(heading), say(body));
                to.view("backup.not-restored", &View { action: close, ..View::new(say(BACKUP), content) });
            }
            _ => {}
        }
    }

    /// The screens of [`Group::Repair`].
    pub fn draw_repair(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words: Both| sight.say(words), sight.language());
        let stop = Some(say(common::STOP));
        let close = Some(Action::press(say(CLOSE)));
        match &self.screen {
            Screen::Repair => {
                let action = Some(Action::press(say(REPAIR)).commits());
                let content = message(Picture::Icon(Icon::Tools), say(READY), say(PUTS_BACK));
                to.view("repair", &View { action, ..View::new(say(REPAIR_FILES), content) });
            }
            Screen::Repairing { replaces, percent, .. } => {
                let content = Content::Message(Message {
                    picture: Picture::Icon(Icon::Tools),
                    heading: say(PUTTING_BACK),
                    body: say(if *replaces { YOURS_TO_TRASH } else { YOURS_STAY }),
                    progress: Some(percent.map_or(Progress::Unknown, Progress::Known)),
                });
                to.view("repair.going", &View { back: stop, ..View::new(say(REPAIR_FILES), content) });
            }
            Screen::AskChanged { done, selected, .. } => {
                let answers = [common::KEEP, SEE_WHICH, PUT_BACK].map(|words| Action::press(say(words)));
                let count = words::changed_files(done.changed, language);
                let question = Question {
                    icon: Icon::File,
                    thing: Name(count.as_str()),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                to.view("repair.changed", &View::new(say(PUT_OURS), Content::Question(question)));
            }
            Screen::Changed { names, selected, .. } => {
                show_changed(to, names, self.rows(), *selected, sight.has("files"), language);
            }
            Screen::PartsMissing => {
                let content = message(Picture::Icon(Icon::Warning), say(PARTS_MISSING), say(OTHER_BUILD));
                to.view("repair.parts", &View { action: close, ..View::new(say(REPAIR_FILES), content) });
            }
            Screen::Repaired { done, left } => {
                let body = words::put_back(done.back, done.parts, *left, language);
                let content = message(Picture::Icon(Icon::Check), say(ALL_THERE), body.as_str());
                to.view("repair.done", &View { action: close, ..View::new(say(REPAIR_FILES), content) });
            }
            Screen::RepairStopped => {
                let content = message(Picture::Icon(Icon::Stop), say(STOPPED), say(BACK_STAYS));
                to.view("repair.stopped", &View { action: close, ..View::new(say(REPAIR_FILES), content) });
            }
            Screen::NotRepaired(code) => {
                let no_package = words::no_package(self.here, language);
                let (heading, body) = match code {
                    ProblemCode::NotFound => (no_package.as_str(), say(COPY_IT)),
                    ProblemCode::Invalid => (say(DAMAGED), say(COPY_AGAIN)),
                    _ => (say(NOT_REPAIRED), say(CHECK_CARD)),
                };
                let content = message(Picture::Icon(Icon::Warning), heading, body);
                to.view("repair.failed", &View { action: close, ..View::new(say(REPAIR_FILES), content) });
            }
            _ => {}
        }
    }

    /// What there is to know about the package before it is installed.
    fn about_it(&self) -> Both {
        let here = version(self.here);
        match self.chosen.as_ref().and_then(Package::version) {
            None => OTHER,
            package if package == here => SAME,
            package if package < here => OLDER,
            _ => A_MINUTE,
        }
    }

    fn show_problem(
        &self,
        to: &mut Shown<'_>,
        trouble: &Trouble,
        scroll: &oxiflipper_design::Scroll,
        before: Before,
        language: Language,
    ) {
        // After an update there is only what it left about itself.
        let last = self.last.as_ref().filter(|_| before == Before::Done || self.chosen.is_none());
        let (name, folder) = match (&self.chosen, last) {
            (_, Some(last)) => (last.name.as_str(), last.folder.as_str()),
            (Some(package), None) => (package.name.as_str(), package.folder()),
            (None, None) => ("", ""),
        };
        let reason = words::reason(&trouble.problem, TARGET, language);
        let radios = match self.chosen.as_ref().map(|package| package.radio) {
            Some(RadioStack::Stays { there, brings }) => words::radios(there, brings, language),
            Some(RadioStack::AsItIs) | None => Line::default(),
        };
        let battery = self.against.and_then(|against| against.battery);
        let battery = battery.map_or_else(Line::default, |percent| words::too_low(percent, language));
        let has_other_options = self.chosen.as_ref().is_some_and(|package| package.has_other_options);
        let mut facts = Facts::new(language);
        facts.add(STEP, words::step(trouble.problem.step).of(language));
        facts.add(REASON, reason.as_str());
        facts.add(CODE, trouble.code.as_str());
        facts.add(FOLDER, folder);
        facts.add(MADE_BY, UNKNOWN.of(language));
        facts.add(BLUETOOTH_PART, radios.as_str());
        facts.add(CHIP_OPTIONS, if has_other_options { SETTINGS_STAY.of(language) } else { "" });
        facts.add(BATTERY_PART, battery.as_str());
        let content = Content::Details(Details { facts: facts.all(), scroll });
        if name.is_empty() {
            to.view("problem", &View::new(common::DETAILS.of(language), content));
        } else {
            to.view("problem", &View::new(Name(name), content));
        }
    }
}

/// The files did not open over what the person sees.
pub fn not_opened(to: &mut Shown<'_>, code: ProblemCode, language: Language) {
    let body = if code == ProblemCode::TooManyOpen { common::TOO_MANY } else { NOT_THERE };
    let content = message(Picture::Icon(Icon::Warning), NOT_OPENED.of(language), body.of(language));
    let action = Some(Action::press(common::CLOSE.of(language)));
    to.view("not-opened", &View { action, ..View::new(UPDATE.of(language), content) });
}

/// Only those that are known.
struct Facts<'a> {
    each: [Fact<'a>; 10],
    count: usize,
    language: Language,
}

impl<'a> Facts<'a> {
    const fn new(language: Language) -> Self {
        Self { each: [Fact::new("", ""); 10], count: 0, language }
    }

    fn add(&mut self, name: Both, value: &'a str) {
        if let Some(place) = self.each.get_mut(self.count).filter(|_| !value.is_empty()) {
            *place = Fact::new(name.of(self.language), value);
            self.count += 1;
        }
    }

    fn all(&self) -> &[Fact<'a>] {
        &self.each[..self.count]
    }
}

fn show_last(to: &mut Shown<'_>, last: &Last, scroll: &oxiflipper_design::Scroll, has_trash: bool, language: Language) {
    let result = match last.result {
        Some(Outcome::Done) => UPDATED,
        Some(Outcome::WithoutFiles) => NO_FILES,
        Some(Outcome::AnotherFirmware) => LEFT,
        Some(Outcome::Failed) => NOT_INSTALLED,
        None => UNKNOWN,
    };
    let asked = last.asked.as_ref();
    let when = asked.map_or_else(Text::default, |asked| words::date(asked.date.as_str(), language));
    let thrown = words::changed_files(last.thrown, language);
    let trouble = last.problem.map(Trouble::from);
    let reason = last.problem.map_or_else(Line::default, |problem| words::reason(&problem, TARGET, language));
    let mut facts = Facts::new(language);
    facts.add(WHEN, when.as_str());
    facts.add(FROM, asked.map_or("", |asked| asked.from.as_str()));
    facts.add(TO, last.name.as_str());
    facts.add(ASKED_BY, asked.map_or("", |asked| if asked.by_program { A_PROGRAM } else { YOU }.of(language)));
    facts.add(RESULT, result.of(language));
    facts.add(IN_TRASH, if last.thrown > 0 { thrown.as_str() } else { "" });
    facts.add(STEP, last.problem.map_or("", |problem| words::step(problem.step).of(language)));
    facts.add(REASON, reason.as_str());
    facts.add(CODE, trouble.as_ref().map_or("", |trouble| trouble.code.as_str()));
    facts.add(FOLDER, last.folder.as_str());
    let details = Content::Details(Details { facts: facts.all(), scroll });
    let action = has_trash.then(|| Action::press(TRASH.of(language)));
    to.view("last", &View { action, ..View::new(LAST.of(language), details) });
}

fn show_changed(to: &mut Shown<'_>, names: &Names, count: usize, selected: usize, has_files: bool, language: Language) {
    let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
        give(match names.get(at).and_then(Option::as_ref) {
            Some(name) if has_files => {
                Row::new(Name(name.as_str()), Action::press(common::OPEN.of(language))).icon(Icon::File)
            }
            Some(name) => Row::fact(Name(name.as_str()), "").icon(Icon::File),
            None => Row::fact(common::NOT_ALL.of(language), ""),
        });
    };
    let list = List { count, selected, row: &row, empty: None };
    to.view("repair.list", &View::new(CHANGED.of(language), Content::List(list)));
}

/// What the person calls a copy of the settings: its date, or the name that somebody gave it.
fn copy(name: &str, language: Language) -> Text<40> {
    name.strip_prefix(COPY).map_or_else(|| Text::of(name), |date| words::date(date, language))
}
