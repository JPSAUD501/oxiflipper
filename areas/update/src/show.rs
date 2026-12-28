// SPDX-License-Identifier: GPL-3.0-only

//! What each screen looks like.

use core::cmp::Ordering;

use oxiflipper_design::{
    Act, Action, Canvas, Content, Detail, Details, Fact, Icon, Journey, Line, List, Message, Name, Page, Picture,
    Progress, Question, Row, Scroll, Text, View,
};
use oxiflipper_packages::{Last, Outcome, Package, RadioStack};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Both, Language, NoOptions, Shown, Sight,
    words::{card, common},
};
use oxiflipper_update::{Reason, Step};
use oxiflipper_updating::{CHECKING, INSTALLING, SAFE_TO_STOP, draw_on, draw_scene, time_left, time_needed};

use crate::{
    Before, BeforePages, COPY, Group, Item, Names, Recovery, Screen, Slide, Trouble, Update, draw, packages,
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
        let right = self.has_more().then(|| Action::press(say(MORE)));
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
                to.view("ready", &View { back: stop, ..View::new("", Content::Loading(say(common::OPENING))) });
            }
            Screen::Ready { text, scroll, .. } => {
                let Some(package) = &self.chosen else { return };
                let notes = self.said_of(package, language);
                let page = Page { notes: notes.as_str(), ..Page::new(text.as_str(), scroll) };
                let draw = |canvas: &mut Canvas<'_>| draw::offer(canvas, self.here(), package.name.as_str(), page);
                // For another firmware there is a question first, and that one decides.
                let action = Action::press(say(INSTALL));
                let action = Some(if package.version().is_some() { action.commits() } else { action });
                // Whoever reads it and sees no picture gets the names of both versions in words.
                let versions = Text::<384>::from_format(format_args!(
                    "{} → {}\n{notes}",
                    self.here(),
                    package.name.as_str(),
                    notes = notes.as_str()
                ));
                let content = Content::Page(Page { notes: versions.as_str(), ..page });
                to.view("ready", &View { action, right, drawn: Some(&draw), ..View::new("", content) });
            }
            Screen::Nothing => {
                let is_newest = self.newest.is_some() && self.newest <= packages::version(self.here());
                let (icon, heading, body) = if is_newest {
                    (Icon::Check, UP_TO_DATE, words::is_newest(self.here(), language))
                } else {
                    (Icon::Update, NOTHING_NEW, words::you_have(self.here(), language))
                };
                let content = message(Picture::Icon(icon), say(heading), body.as_str());
                to.view("none", &View { right, ..View::new(title, content) });
            }
            Screen::NoCard { is_there } => {
                let (heading, body) =
                    if *is_there { (card::NOT_READ, card::TRY_ANOTHER) } else { (card::MISSING, COME_ON_IT) };
                to.view("none", &View { right, ..view(Picture::Icon(Icon::SdCard), heading, say(body)) });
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
                    _ if last.and_then(|last| last.problem).is_some_and(|problem| problem.step == Step::Restore) => {
                        say(SETTINGS_LOST)
                    }
                    0 => say(AS_BEFORE),
                    _ => in_trash.as_str(),
                };
                let more = trash.map(|_| say(WHICH_ONES)).or(self.below().map(|_| say(common::DETAILS)));
                let action = if is_without {
                    Some(Action::press(say(REPAIR)).commits())
                } else if self.story(BeforePages::Done).is_some() {
                    Some(Action::press(say(words::NEWS)))
                } else {
                    close
                };
                let name = last.map_or("", |last| last.name.as_str());
                let draw = |canvas: &mut Canvas<'_>| draw::feast(canvas, name, body);
                let content = message(Picture::Act(Act::Cheers), say(UPDATED), body);
                to.view("done", &View { action, more, drawn: Some(&draw), ..View::new("", content) });
            }
            Screen::Pages(slide) => show_page(to, slide, language),
            Screen::Last { scroll } => match &self.last {
                Some(last) => show_last(to, last, scroll, trash.is_some(), language),
                None => to.view("last", &View::new(say(LAST), message(Picture::Icon(Icon::Clock), say(NO_UPDATE), ""))),
            },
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
                    let is_here = package.version().is_some() && package.version() == packages::version(self.here());
                    let icon = match package.wrong {
                        Some(_) => Icon::Warning,
                        None if is_here => Icon::Check,
                        None => Icon::Update,
                    };
                    let name = self.packages.apart(package);
                    let name = name.as_ref().map_or(package.short(), Text::as_str);
                    give(Row::new(Name(name), Action::press(say(common::OPEN))).icon(icon));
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
                    let (name, number) = (copy(name, language), number_of(name));
                    let name = name.as_str().strip_suffix(number).map_or(name.as_str(), str::trim_end);
                    let row = Row::new(Name(name), Action::press(say(RESTORE)));
                    // What tells two copies of one day apart is never what a narrow display leaves out.
                    let digits = number.trim_matches(['(', ')']);
                    give(if number.is_empty() { row } else { row.detail(Detail::Text(Name(digits).into())) });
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
        let package = self.chosen.as_ref();
        let name = package.map_or("", |package| package.name.as_str());
        // Without a title there is room for all that a person wants to know when something went wrong.
        let view = |icon, heading: Both, body: &'static str| View::new("", message(icon, say(heading), body));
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
                let body = self.still_here(body, language);
                let content = message(Picture::Icon(Icon::Warning), say(heading), body.as_str());
                let action = Some(match trash {
                    Some(_) => Action::press(say(TRASH)),
                    None if trouble.is_final() => Action::press(say(CLOSE)),
                    None => Action::press(say(common::TRY_AGAIN)),
                });
                to.view("refused", &View { action, more: Some(say(common::DETAILS)), ..View::new("", content) });
            }
            Screen::NoUpdater => {
                let body = self.still_here(say(PUT_OURS_BESIDE), language);
                let content = message(Picture::Icon(Icon::Warning), say(NO_UPDATER), body.as_str());
                let action = Some(Action::press(say(common::TRY_AGAIN)));
                to.view("no-updater", &View { action, ..View::new("", content) });
            }
            Screen::Check { percent } => {
                let (heading, left) = (say(CHECKING), say(CHANGES_NOTHING));
                let draw = |canvas: &mut Canvas<'_>| draw_scene(canvas, heading, left, *percent);
                let content = Content::Journey(Journey { heading, body: left, percent: *percent });
                to.view("check", &View { back: Some(say(SAFE_TO_STOP)), drawn: Some(&draw), ..View::new("", content) });
            }
            Screen::Going { rest, .. } => {
                let (heading, left) = (say(CHECKING), time_left(*rest, language));
                let draw = |canvas: &mut Canvas<'_>| draw_scene(canvas, heading, left.as_str(), rest.bar);
                let content = Content::Journey(Journey { heading, body: left.as_str(), percent: rest.bar });
                to.view("going", &View { back: Some(say(SAFE_TO_STOP)), drawn: Some(&draw), ..View::new("", content) });
            }
            Screen::Stopped(trouble) => {
                let (icon, heading, body, label) = match trouble {
                    None => (Icon::Stop, YOU_STOPPED, "", INSTALL),
                    Some(_) => (Icon::Warning, card::NOT_READ, say(card::TRY_ANOTHER), common::TRY_AGAIN),
                };
                let body = words::still_here(self.here(), body, language);
                let content = message(Picture::Icon(icon), say(heading), body.as_str());
                let (action, more) =
                    (Some(Action::press(say(label)).commits()), trouble.as_ref().map(|_| say(common::DETAILS)));
                to.view("stopped", &View { action, more, ..View::new("", content) });
            }
            Screen::Install { rest, .. } => {
                let (heading, left) = (say(INSTALLING), time_left(*rest, language));
                let draw = |canvas: &mut Canvas<'_>| draw_on(canvas, heading, left.as_str(), rest.bar, language);
                let content = Content::Journey(Journey { heading, body: left.as_str(), percent: rest.bar });
                to.view("install", &View { drawn: Some(&draw), ..View::new("", content) });
            }
            Screen::Failed(_) => {
                let (action, more) = (Some(Action::press(say(common::TRY_AGAIN))), Some(say(common::DETAILS)));
                let body = words::still_here(self.here(), say(AS_IT_WAS), language);
                let content = message(Picture::Icon(Icon::Warning), say(NOT_INSTALLED), body.as_str());
                to.view("failed", &View { action, more, ..View::new("", content) });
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
            Screen::Restored { has_own } => {
                let body = if *has_own { AS_IN_COPY } else { ONLY_MOMENTUM };
                let content = message(Picture::Icon(Icon::Check), say(RESTORED), say(body));
                to.view("backup.restored", &View { action: close, ..View::new(say(BACKUP), content) });
            }
            Screen::NotRestored(code) => {
                let (heading, body) = match code {
                    ProblemCode::Invalid | ProblemCode::NotFound => (NOT_RESTORED, COPY_DAMAGED),
                    ProblemCode::Unsupported => (NOT_RESTORED, COPY_NEWER),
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
                let no_package = words::no_package(self.here(), language);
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

    /// What the person has to know about a package before they say yes. Each is a line of its own, and what is only so for
    /// some packages comes last.
    fn said_of(&self, package: &Package, language: Language) -> Text<320> {
        let time = time_needed(package.load.seconds(self.speed), language);
        let time = if package.load.all() > 0 { time.as_str() } else { "" };
        let lines = match draw::against(self.here(), package.version()) {
            None => [OTHER.of(language), time],
            Some(Ordering::Equal) => [SAME.of(language), time],
            Some(Ordering::Less) => [OLDER.of(language), time],
            Some(Ordering::Greater) => [NOTHING_LOST.of(language), time],
        };
        let radio = if self.keeps_radio() { BLUETOOTH.of(language) } else { "" };
        let chip = if package.has_other_options { CHIP_STAYS.of(language) } else { "" };
        let mut text = Text::default();
        for line in lines.into_iter().chain([radio, chip]).filter(|line| !line.is_empty()) {
            let between = if text.as_str().is_empty() { "" } else { "\n" };
            let _ = between.chars().chain(line.chars()).all(|letter| text.push(letter));
        }
        text
    }

    /// What to do now, after what a person wants to know first: that nothing is lost, or that the battery stops it too.
    fn still_here(&self, then: &str, language: Language) -> Line {
        if self.is_battery_low() {
            words::and_battery(then, language)
        } else {
            words::still_here(self.here(), then, language)
        }
    }

    fn show_problem(&self, to: &mut Shown<'_>, trouble: &Trouble, scroll: &Scroll, before: Before, language: Language) {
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

fn show_page(to: &mut Shown<'_>, slide: &Slide, language: Language) {
    let (picture, words) = (slide.picture(), slide.text.as_str());
    if slide.is_there && words.is_empty() {
        let picture = |canvas: &mut Canvas<'_>| picture.iter().for_each(|picture| draw::whole(canvas, picture));
        return to.view("news", &View::new("", Content::Drawing(&picture)));
    }
    let is_last = slide.at + 1 >= slide.count;
    let label = if is_last { CLOSE } else { NEXT };
    let action = slide.is_there.then(|| Action::press(label.of(language)));
    let place = (slide.at, slide.count);
    let content = if slide.is_there {
        message(Picture::Icon(Icon::Star), words, "")
    } else {
        Content::Loading(common::OPENING.of(language))
    };
    let draw = |canvas: &mut Canvas<'_>| draw::page(canvas, picture.as_ref(), words, place);
    let drawn: Option<&dyn Fn(&mut Canvas<'_>)> = if slide.is_there { Some(&draw) } else { None };
    to.view("news", &View { action, drawn, ..View::new("", content) });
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

fn show_last(to: &mut Shown<'_>, last: &Last, scroll: &Scroll, has_trash: bool, language: Language) {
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
    facts.add(TO, packages::short(last.name.as_str()));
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

/// "(2)", at the end of the name of one more copy of the same day.
fn number_of(name: &str) -> &str {
    let is_number = |number: &&str| {
        name.starts_with(COPY)
            && number.strip_suffix(')').is_some_and(|number| number.bytes().all(|digit| digit.is_ascii_digit()))
    };
    let at = name.rfind('(').unwrap_or(name.len());
    name.get(at + 1..).filter(is_number).map_or("", |_| &name[at..])
}
