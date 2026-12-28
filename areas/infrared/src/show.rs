// SPDX-License-Identifier: GPL-3.0-only

//! What more than one part shows, and the pieces that all screens are made of.

use oxiflipper_design::{
    Action, Commands, Content, Detail, Found as Card, Icon, Keyboard, Line, List, Message, Name, Page, Picture, Row,
    View,
};
use oxiflipper_ui::{Both, Choice, Language, Shown, Sight, Target, words::common};

use crate::{
    Infrared, Options, Reason, Trouble,
    act::Offer,
    button::{Kind, Reader},
    keys::{Keys, Purpose, Slot},
    screen::{Again, Asked, Goal, Heading, Naming, Screen, Source, Write},
    words,
};

pub(crate) type See<'a> = Sight<'a, Options>;
pub(crate) type Give<'g> = &'g mut dyn FnMut(Row<'_>);

pub(crate) const fn reader(sight: &See<'_>) -> Reader {
    Reader { language: sight.language(), units: sight.settings.advanced.units }
}

pub(crate) const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Content<'a> {
    Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
}

pub(crate) fn list<'a>(count: usize, selected: usize, row: &'a dyn Fn(usize, Give<'_>)) -> List<'a> {
    List { count, selected, row, empty: None }
}

impl Infrared {
    /// The screens that every part has, so that none is loaded only to say how something went.
    pub fn see_any(&self, to: &mut Shown<'_>, sight: &See<'_>) {
        match &self.screen {
            Screen::Writing(write, _) => {
                let title = if let Write::Delete { .. } = write { words::DELETE } else { words::SAVE };
                to.view("saving", &View::new(sight.say(title), Content::Loading(sight.say(words::SAVING))));
            }
            Screen::Done { heading, body, then } => {
                let title = match then {
                    Goal::Options(_) => Line::of(sight.say(words::REMOTES)),
                    _ => self.title(sight.language()),
                };
                let content = message(Icon::Check, heading.of(sight.language()), body.of(sight.language()));
                to.view("done", &View::new(Name(title.as_str()), content));
            }
            Screen::Opening { .. } => {
                let title = self.title(sight.language());
                let content = Content::Loading(sight.say(common::OPENING));
                // What waits to be saved is known by the screen that it opens.
                let name = if let Keys::Learned(_) = self.keys { "learned" } else { "opening" };
                to.view(name, &View::new(Name(title.as_str()), content));
            }
            Screen::Asked(asked) => {
                let title = self.title(sight.language());
                let (name, words) = match asked {
                    Asked::List { .. } | Asked::Libraries { .. } => ("reading", words::READING),
                    Asked::Edit(_) => ("saving", words::SAVING),
                };
                to.view(name, &View::new(Name(title.as_str()), Content::Loading(sight.say(words))));
            }
            Screen::Problem { heading, trouble, again, .. } => {
                self.see_problem(heading, *trouble, again.as_ref(), to, sight);
            }
            Screen::Why { trouble, scroll, .. } => {
                let title = self.title(sight.language());
                let why = sight.say(trouble.reason.words());
                let text = match trouble.line {
                    Some(line) => Line::from_format(format_args!("{} {line}\n{why}", sight.say(words::LINE))),
                    None => Line::of(why),
                };
                let page = Page::new(text.as_str(), scroll);
                to.view("problem.details", &View::new(Name(title.as_str()), Content::Page(page)));
            }
            // It is of the part that says so.
            _ => {}
        }
    }

    /// The name of the remote or of the library, or what we call a remote that has none yet.
    pub fn title(&self, language: Language) -> Line {
        match self.library() {
            Some(library) => Line::of(library.words.of(language)),
            None if self.path.as_str().is_empty() => Line::of(words::REMOTE.of(language)),
            None => Line::of(self.stem()),
        }
    }

    pub fn favorite<'a>(&self, sight: &See<'a>) -> Row<'a> {
        let is_favorite = sight.favorites.row(&Target::Thing(self.path.clone())).is_some();
        Row::new(sight.say(words::FAVORITE), Action::press(sight.say(common::CHANGE)))
            .detail(Detail::Switch(is_favorite))
    }

    pub fn see_naming(&self, what: Naming, selected: usize, to: &mut Shown<'_>, sight: &See<'_>) {
        // The name of a button in a file is given with this.
        let is_saved = matches!(what, Naming::Key(_));
        let save = Action::press(sight.say(words::SAVE));
        let save = if is_saved { save.commits() } else { save };
        let row = |at: usize, show: Give<'_>| {
            let name = match (self.offer(what, at), what, &self.keys) {
                (Some(Offer::Own), Naming::New(own), Keys::Learned(learned)) => {
                    learned.say(Slot::More(own), reader(sight))
                }
                (Some(Offer::Button(button)), ..) => button.say(reader(sight)),
                (Some(Offer::Climate(climate)), ..) => climate.say(reader(sight)),
                (Some(Offer::NoName), ..) => return show(Row::new(sight.say(words::NO_NAME), save)),
                _ => {
                    let open = Action::press(sight.say(common::OPEN));
                    return show(Row::new(sight.say(words::TYPE_IT), open).icon(Icon::Keyboard));
                }
            };
            show(Row::new(Name(name.as_str()), save));
        };
        let title = if is_saved { words::RENAME } else { words::WHICH_BUTTON };
        let list = list(self.offer_count(what), selected, &row);
        to.view("key.name", &View::new(sight.say(title), Content::List(list)));
    }

    pub fn see_learned(&self, selected: usize, to: &mut Shown<'_>, sight: &See<'_>) {
        let Keys::Learned(learned) = &self.keys else { return };
        let count = self.keys.count();
        let (title, thing) = match learned.purpose() {
            Purpose::New => {
                let buttons = if count == 1 { Both("button", "botão") } else { Both("buttons", "botões") };
                let kind = if learned.kind() == Kind::Any { words::REMOTE } else { learned.kind().words() };
                let thing = format_args!("{}, {count} {}", sight.say(kind), sight.say(buttons));
                (words::LEARNED, Line::from_format(thing))
            }
            Purpose::Add => {
                let new = if count == 1 { Both("new", "novo") } else { Both("new", "novos") };
                (words::BUTTONS_ADDED, Line::from_format(format_args!("{}, {count} {}", self.stem(), sight.say(new))))
            }
            Purpose::Replace(_) => (words::NEW_SIGNAL, self.keys.say(0, reader(sight))),
        };
        let save = Action::press(sight.say(words::SAVE));
        // A new remote gets its name first.
        let save = if learned.purpose() == Purpose::New { save } else { save.commits() };
        let actions = [save, Action::press(sight.say(words::TEST)), Action::press(sight.say(words::GO_ON))];
        let found = Card { icon: learned.kind().icon(), thing: Name(thing.as_str()), actions: &actions, selected };
        to.view("learned", &View::new(sight.say(title), Content::Found(found)));
    }

    pub fn see_names(
        &self,
        source: Source,
        selected: usize,
        taken: u8,
        is_ready: bool,
        to: &mut Shown<'_>,
        sight: &See<'_>,
    ) {
        let offers = self.offers(source, sight.language());
        let row = |at: usize, show: Give<'_>| {
            show(match Self::free_offer(taken, at).and_then(|at| offers.get(at)) {
                Some(name) => Row::new(Name(name.as_str()), Action::press(sight.say(words::SAVE)).commits()),
                None => {
                    Row::new(sight.say(words::TYPE_IT), Action::press(sight.say(common::OPEN))).icon(Icon::Keyboard)
                }
            });
        };
        let free = offers.len() - taken.count_ones() as usize;
        let content = match is_ready {
            true => Content::List(list(free + 1, selected, &row)),
            false => Content::Loading(sight.say(common::OPENING)),
        };
        to.view("name", &View::new(sight.say(words::SAVE_AS), content));
    }

    fn see_problem(
        &self,
        heading: &Heading,
        trouble: Trouble,
        again: Option<&Again>,
        to: &mut Shown<'_>,
        sight: &See<'_>,
    ) {
        let is_missing = self.is_library_missing();
        let is_damaged = matches!(heading, Heading::Damaged(_));
        let (title, heading) = match heading {
            Heading::Words(words) => (self.title(sight.language()), Line::of(words.of(sight.language()))),
            Heading::Damaged(at) => {
                let at = *at;
                let number = at + 1;
                let heading = match sight.language() {
                    Language::English => Line::from_format(format_args!("Button {number} is damaged")),
                    Language::Portuguese => Line::from_format(format_args!("Botão {number} com defeito")),
                };
                (self.keys.say(at, reader(sight)), heading)
            }
        };
        let body = match (trouble.reason, again) {
            _ if is_missing => words::UPDATE_BRINGS_IT,
            _ if is_damaged => words::LEARN_AGAIN,
            (_, Some(Again::Save(Write::New(_) | Write::Learned, _))) => words::STILL_HERE,
            (_, Some(Again::Name(..))) => words::CHOOSE_ANOTHER,
            // The heading says it, or OK does.
            (Reason::Damaged, _) | (_, Some(Again::Send { .. })) => words::NOTHING,
            (reason, _) => reason.words(),
        };
        let action = match again {
            Some(Again::Save(..)) => Some(Action::press(sight.say(common::TRY_AGAIN)).commits()),
            Some(Again::Send { .. }) => Some(Action::press(sight.say(common::TRY_AGAIN)).sends()),
            Some(Again::Name(..)) => Some(Action::press(sight.say(words::TYPE_IT))),
            None if is_damaged => Some(Action::press(sight.say(words::LEARN))),
            None if is_missing => Some(Action::press(sight.say(common::CLOSE))),
            None if trouble.reason == Reason::PinInUse => Some(Action::press(sight.say(words::USE_HERE))),
            None if trouble.line.is_some() => Some(Action::press(sight.say(common::DETAILS))),
            None => None,
        };
        let more = is_damaged.then(|| sight.say(common::DETAILS));
        let holder = self.held_by.as_str();
        let body = match trouble.reason {
            Reason::PinInUse if !holder.is_empty() => Line::from_format(format_args!("{}: {holder}", sight.say(body))),
            _ => Line::of(sight.say(body)),
        };
        let content = message(Icon::Warning, heading.as_str(), body.as_str());
        to.view("problem", &View { action, more, ..View::new(Name(title.as_str()), content) });
    }
}

pub(crate) fn see_typing(what: Naming, keyboard: &Keyboard, to: &mut Shown<'_>, sight: &See<'_>) {
    let commands = Commands {
        save: sight.say(words::SAVE),
        space: sight.say(words::SPACE),
        erase: sight.say(words::DELETE),
        all: sight.say(words::ALL_OF_IT),
        taken: sight.say(words::IN_USE),
    };
    let (name, title) = match what {
        Naming::New(_) => ("key.name.typing", words::WHICH_BUTTON),
        Naming::Key(_) => ("key.name.typing", words::RENAME),
        Naming::Remote(_) => ("name.typing", words::SAVE_AS),
    };
    to.view(name, &View::new(sight.say(title), Content::Keyboard { keyboard, words: commands }));
}

pub(crate) fn choice<'a, C: Choice>(words: Both, now: C, sight: &See<'a>) -> Row<'a> {
    let change = Action::press(sight.say(common::CHANGE));
    Row::new(sight.say(words), change).detail(Detail::Choice(sight.say(now.words()).into()))
}

/// "38 kHz", or "38.5 kHz".
pub(crate) fn kilohertz(frequency: u32) -> Line {
    match (frequency / 1000, frequency % 1000 / 100) {
        (whole, 0) => Line::from_format(format_args!("{whole} kHz")),
        (whole, tenths) => Line::from_format(format_args!("{whole}.{tenths} kHz")),
    }
}
