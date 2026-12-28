// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Commands, Content, Detail, Details, Drawing, Icon, Label, Line, List, Message, Name, Picture, Progress,
    Question, Row, Scroll, Text, Turn, View, within,
};
use oxiflipper_ports::mods::{Key, Listed, Right, picture};
use oxiflipper_ui::{Both, NoOptions, Shown, Sight, words::common};

use crate::{
    Doing, Mods, Screen,
    groups::{Among, Called},
    known::Known,
    words::*,
};

type Seen<'a> = Sight<'a, NoOptions>;

impl Mods {
    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: &Seen<'_>) {
        let name = Name(self.name.as_str());
        match &self.screen {
            Screen::Groups => self.show_groups(to, sight),
            Screen::List | Screen::Manage => self.show_list(to, sight),
            Screen::Find(keyboard) => {
                let words = Commands {
                    save: sight.say(FIND),
                    space: sight.say(SPACE),
                    erase: sight.say(ERASE),
                    all: sight.say(EVERYTHING),
                    taken: "",
                };
                to.view("find", &View::new(sight.say(FIND), Content::Keyboard { keyboard, words }));
            }
            Screen::Opening { .. } | Screen::Leads { .. } | Screen::Led { .. } => {
                self.show_opening("opening", to, sight)
            }
            Screen::Unknown { selected, .. } => {
                let version = self.known.as_ref().map_or("", |known| known.about.version.as_str());
                let thing = Line::from_format(format_args!("{} {version}", self.name.as_str()));
                let answers = &[Action::press(sight.say(NO)), Action::press(sight.say(common::OPEN))];
                let thing = Name(thing.as_str().trim_end());
                // One page says both, and its yes is for both.
                let transmits = self.known.as_ref().is_some_and(|known| known.about.transmits);
                let words = if transmits { sight.say(TRANSMITS) } else { "" };
                let question = Question { icon: Icon::Warning, thing, words, by: "", answers, selected: *selected };
                to.view("unknown", &View::new(sight.say(TRUST), Content::Question(question)));
            }
            Screen::Newer { selected, .. } => {
                let before = self.known.as_ref().and_then(|known| known.about.before.as_ref());
                let thing = Name(before.map(Text::as_str).unwrap_or_default());
                let answers = &[ANOTHER_ONE, NEWER_ONE].map(|words| Action::press(sight.say(words)));
                let words = sight.say(GETS_ITS_FILES);
                let question = Question { icon: Icon::Mod, thing, words, by: "", answers, selected: *selected };
                to.view("newer", &View::new(sight.say(NEWER), Content::Question(question)));
            }
            Screen::Transmits { .. } => {
                let message = message(Icon::Radio, TRANSMITS, ON_A_KEY, sight);
                // OK here is the yes for all that it sends until it closes.
                let action = Some(Action::press(sight.say(common::OPEN)).commits());
                to.view("transmits", &View { action, ..View::new(name, message) });
            }
            Screen::Problem { refusal, .. } => {
                let (heading, body, remedy) = problem(*refusal);
                let label = match remedy {
                    Remedy::Find => Some(FIND),
                    Remedy::Update => Some(UPDATE),
                    Remedy::TryAgain => Some(TRY_AGAIN),
                    Remedy::None => None,
                };
                let action = label.map(|label| Action::press(sight.say(label)));
                let more = Some(sight.say(DETAILS));
                to.view(
                    "problem",
                    &View {
                        action,
                        more,
                        ..View::new(self.title(sight), message(Icon::Warning, heading, body, sight))
                    },
                );
            }
            Screen::Reason { refusal, scroll, .. } => {
                Known::problem(self.known.as_ref(), *refusal, sight.language(), |facts| {
                    let details = Details { facts, scroll };
                    to.view("problem.details", &View::new(self.title(sight), Content::Details(details)));
                });
            }
            Screen::NotDone { heading, why, .. } => {
                let (heading, body) = (heading.of(sight.language()), why.of(sight.language()));
                let content =
                    Content::Message(Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None });
                to.view("not-done", &View::new(self.title(sight), content));
            }
            Screen::Item { selected } => self.show_item(*selected, to, sight),
            Screen::Details { scroll, .. } => self.show_details(scroll, to, sight),
            Screen::Rights { selected, change } => self.show_rights(*selected, *change, to, sight),
            Screen::Delete { selected, fits_trash } => {
                let whole = self.known.as_ref().map(|known| known.whole(sight.language())).unwrap_or_default();
                let [keep, trash, delete] =
                    [common::KEEP, TO_TRASH, DELETE].map(|words| Action::press(sight.say(words)));
                let (three, two) = ([keep, trash, delete], [keep, delete]);
                let (title, answers) = if *fits_trash { (DELETE_IT, &three[..]) } else { (FOR_GOOD, &two[..]) };
                let thing = Name(whole.as_str());
                let question = Question { icon: Icon::Trash, thing, words: "", by: "", answers, selected: *selected };
                to.view("delete", &View::new(sight.say(title), Content::Question(question)));
            }
            Screen::Installing { path, percent, .. } => {
                let file = path.as_str().rsplit('/').next().unwrap_or_default();
                to.view("installing", &working(file, INSTALLING, *percent, sight));
            }
            Screen::Installed(installed) => {
                let content = message(Icon::Check, INSTALLED, Both("", ""), sight);
                to.view("installed", &View::new(Name(installed.id.as_str()), content));
            }
            Screen::Deleting { key, percent, .. } => {
                let id = match key {
                    Key::Mod(id) => id.as_str(),
                    Key::Script(path) => path.as_str(),
                };
                to.view("deleting", &working(id, DELETING, *percent, sight));
            }
            Screen::Deleted { number, .. } => {
                let heading = if number.is_some() { IN_THE_TRASH } else { DELETED };
                let content = message(Icon::Check, heading, Both("", ""), sight);
                to.view("deleted", &View::new(sight.say(MODS), content));
            }
        }
    }

    /// The name of the mod, or ours while nobody knows it.
    fn title<'a>(&'a self, sight: &Seen<'_>) -> Label<'a> {
        match self.name.as_str() {
            "" => sight.say(MODS).into(),
            name => Name(name).into(),
        }
    }

    fn list_title<'a>(&'a self, sight: &Seen<'_>) -> Label<'a> {
        match self.among.called() {
            Called::Ours(words) => sight.say(words).into(),
            Called::Theirs(name) => Name(name).into(),
        }
    }

    fn show_opening(&self, screen: &'static str, to: &mut Shown<'_>, sight: &Seen<'_>) {
        to.view(screen, &View::new(self.title(sight), Content::Loading(sight.say(OPENING))));
    }

    fn show_groups(&self, to: &mut Shown<'_>, sight: &Seen<'_>) {
        let title = sight.say(MODS);
        if self.groups.mods.is_none() {
            return to.view("", &View::new(title, Content::Loading(sight.say(OPENING))));
        }
        let open = Action::press(sight.say(common::OPEN));
        let groups = self.groups.all().count();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let group = at.checked_sub(1).and_then(|at| self.groups.all().nth(at));
            match group {
                _ if at == 0 => show(Row::new(sight.say(ALL), open).detail(Detail::More)),
                Some((among, icon)) => match among.called() {
                    Called::Ours(words) => show(Row::new(sight.say(words), open).icon(icon).detail(Detail::More)),
                    Called::Theirs(name) => show(Row::new(Name(name), open).icon(icon).detail(Detail::More)),
                },
                None if at == groups + 1 && self.groups.is_cut => show(Row::fact(sight.say(common::NOT_ALL), "")),
                None => show(Row::of(Action::press(sight.say(FIND)))),
            }
        };
        let empty = Message {
            picture: Picture::Dolphin,
            heading: sight.say(NONE_YET),
            body: sight.say(COPY_THEM),
            progress: None,
        };
        let count = self.group_rows();
        let action = (count == 0).then(|| Action::press(sight.say(PUT_BACK)));
        let list = List { count, selected: self.group, row: &row, empty: Some(empty) };
        to.view("", &View { action, ..View::new(title, Content::List(list)) });
    }

    fn show_list(&self, to: &mut Shown<'_>, sight: &Seen<'_>) {
        let is_managing = matches!(self.screen, Screen::Manage);
        let screen = match self.file() {
            _ if is_managing => "manage",
            Some(_) if self.window.count().is_none() => return self.show_opening("opening", to, sight),
            Some(_) => "with",
            None => "list",
        };
        let title = if is_managing { sight.say(MANAGE).into() } else { self.list_title(sight) };
        let Some(mods) = self.window.count() else {
            return to.view(screen, &View::new(title, Content::Loading(sight.say(OPENING))));
        };
        let act = Action::press(sight.say(if self.is_picking { common::USE } else { common::OPEN }));
        let count = self.rows();
        let selected = within(self.row, count);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if at >= usize::from(mods) {
                return show(Row::of(Action::press(sight.say(MANAGE))));
            }
            let Some(listed) = self.window.get(at) else { return show(Row::coming()) };
            let size;
            let detail = match listed.refused {
                _ if at != selected => Detail::None,
                _ if is_managing => {
                    size = crate::words::size(listed.bytes, sight.language());
                    Detail::Text(size.as_str().into())
                }
                Some(refusal) => Detail::Text(sight.say(reason(refusal)).into()),
                None => Detail::None,
            };
            with_icon(listed, |icon| {
                let row = Row::new(Name(listed.name.as_str()), act).detail(detail);
                show(match icon {
                    Pictured::Ours(icon) => row.icon(icon),
                    Pictured::Its(drawing) => row.picture(drawing),
                });
            });
        };
        let (heading, body) = (sight.say(NOTHING_FOUND), sight.say(SHORTER));
        let empty = Message { picture: Picture::Icon(Icon::Mod), heading, body, progress: None };
        let is_search = matches!(self.among, Among::With(_));
        let action = (count == 0 && is_search).then(|| Action::press(sight.say(FIND)));
        let list = List { count, selected, row: &row, empty: Some(empty) };
        to.view(screen, &View { action, ..View::new(title, Content::List(list)) });
    }

    fn show_item(&self, selected: usize, to: &mut Shown<'_>, sight: &Seen<'_>) {
        if self.known.is_none() {
            return self.show_opening("item", to, sight);
        }
        let is_favorite = self.is_favorite(sight.favorites);
        let open = Action::press(sight.say(common::OPEN));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(doing) = self.doings(is_favorite).nth(at) else { return };
            show(match doing {
                Doing::Open => Row::of(open),
                Doing::MayDo => Row::new(sight.say(MAY_DO), open).detail(Detail::More),
                Doing::Files => Row::new(sight.say(ITS_FILES), open).detail(Detail::More),
                Doing::Favorite => Row::new(sight.say(FAVORITE), Action::press(sight.say(common::CHANGE)))
                    .detail(Detail::Switch(is_favorite)),
                Doing::Move => Row::of(Action::press(sight.say(MOVE))),
                Doing::Details => Row::new(sight.say(DETAILS), open),
                Doing::Delete => Row::of(Action::press(sight.say(DELETE))).icon(Icon::Trash),
            });
        };
        let list = List { count: self.doings(is_favorite).count(), selected, row: &row, empty: None };
        to.view("item", &View::new(self.title(sight), Content::Menu(list)));
    }

    fn show_details(&self, scroll: &Scroll, to: &mut Shown<'_>, sight: &Seen<'_>) {
        let Some(known) = &self.known else { return self.show_opening("details", to, sight) };
        known.details(sight.language(), |facts| {
            to.view("details", &View::new(self.title(sight), Content::Details(Details { facts, scroll })));
        });
    }

    fn show_rights(&self, selected: usize, change: Option<(Right, bool)>, to: &mut Shown<'_>, sight: &Seen<'_>) {
        let Some(known) = &self.known else { return self.show_opening("rights", to, sight) };
        let act = Action::press(sight.say(common::CHANGE)).commits();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some((right, was)) = known.about.rights.asked().nth(at) else { return };
            let is_allowed = change.filter(|(changed, _)| *changed == right).map_or(was, |(_, is_allowed)| is_allowed);
            let is_short = at != selected && sight.settings.turn == Turn::Portrait;
            let words = if is_short { crate::words::short_right(right) } else { crate::words::right(right) };
            show(Row::new(sight.say(words), act).detail(Detail::Switch(is_allowed)));
        };
        let list = List { count: known.about.rights.asked().count(), selected, row: &row, empty: None };
        to.view("rights", &View::new(sight.say(MAY_DO), Content::List(list)));
    }
}

/// What is in front of the name of a mod.
enum Pictured<'a> {
    Ours(Icon),
    Its(&'a Drawing<'a>),
}

fn with_icon(listed: &Listed, show: impl FnOnce(Pictured<'_>)) {
    let drawing = picture(listed.icon.as_ref());
    match (&listed.key, &drawing) {
        (Key::Script(_), _) => show(Pictured::Ours(Icon::Keyboard)),
        (_, Some(drawing)) => show(Pictured::Its(drawing)),
        (_, None) => show(Pictured::Ours(Icon::App)),
    }
}

fn message<'a>(icon: Icon, heading: Both, body: Both, sight: &Seen<'_>) -> Content<'a> {
    let (heading, body) = (sight.say(heading), sight.say(body));
    Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
}

fn working<'a>(name: &'a str, heading: Both, percent: Option<u8>, sight: &Seen<'_>) -> View<'a> {
    let progress = Some(percent.map_or(Progress::Unknown, Progress::Known));
    let heading = sight.say(heading);
    let message = Message { picture: Picture::Icon(Icon::Mod), heading, body: "", progress };
    View { back: Some(sight.say(common::STOP)), ..View::new(Name(name), Content::Message(message)) }
}
