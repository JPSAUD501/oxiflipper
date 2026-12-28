// SPDX-License-Identifier: GPL-3.0-only

//! What each screen looks like.

use oxiflipper_design::{
    Action, Bytes, Commands, Content, Detail, Details, Fact, Hold, Icon, Keyboard, Line, List, Message, Name, Page,
    Picture, Reading, Row, Scroll, View, within,
};
use oxiflipper_ibutton::{Dallas, Key, Protocol};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Choice as _, Shown, Sight, Target, words::common};

use crate::{
    Began, Does, Ibutton, Keep, Kind, NAMES, Options, Screen, Seen, Subject, Typed, WINDOW, Why,
    subject::{bytes_of, rom_of},
    words as w,
};

impl Does {
    /// With a memory there are two things to copy, and each says which. Of several keys on the pins there is a next one.
    const fn words(self, has_memory: bool, is_one_of_several: bool) -> Both {
        match self {
            Self::Copy if has_memory => w::COPY_NUMBER,
            Self::Copy => w::COPY,
            Self::CopyMemory => w::COPY_MEMORY,
            Self::Number => w::CHANGE_NUMBER,
            Self::Memory => w::SEE_MEMORY,
            Self::Details => common::DETAILS,
            Self::Again if is_one_of_several => w::NEXT_KEY,
            Self::Again => w::AGAIN,
            Self::Rename => w::RENAME,
            Self::Favorite => w::FAVORITE,
            Self::MoveTo => w::MOVE_TO,
            Self::Delete => w::DELETE,
        }
    }
}

/// What goes with the names that are proposed.
const PLACES: [Icon; NAMES] = [Icon::Gate, Icon::House, Icon::Badge, Icon::Door, Icon::Contact];

pub(crate) const fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture, heading, body, progress: None }
}

pub(crate) const fn warning<'a>(heading: &'a str, body: &'a str) -> Message<'a> {
    message(Picture::Icon(Icon::Warning), heading, body)
}

pub(crate) const fn check<'a>(heading: &'a str, body: &'a str) -> Message<'a> {
    message(Picture::Icon(Icon::Check), heading, body)
}

/// Whether the name is why it was not saved. Then the same one again would only fail again.
pub(crate) const fn needs_another(code: ProblemCode) -> bool {
    matches!(code, ProblemCode::Exists | ProblemCode::TooLong)
}

/// Why something was not saved.
const fn why_not_saved(code: ProblemCode) -> Both {
    match code {
        ProblemCode::TooLong => w::LONG_NAME,
        ProblemCode::NotFound | ProblemCode::Changed | ProblemCode::Exists | ProblemCode::TooManyOpen => why(code),
        // Another screen came over it, and the card has nothing to do with that.
        ProblemCode::Stopped => w::NOTHING,
        _ => w::NOT_TAKEN,
    }
}

/// Why something did not open, or was changed by somebody else.
const fn why(code: ProblemCode) -> Both {
    match code {
        ProblemCode::NotFound => w::GONE,
        ProblemCode::Changed => w::CHANGED,
        ProblemCode::Exists => w::IN_USE,
        ProblemCode::Unsupported => w::UNKNOWN_TYPE,
        ProblemCode::TooManyOpen => common::TOO_MANY,
        _ => w::NOTHING,
    }
}

impl Ibutton {
    #[allow(clippy::too_many_lines, reason = "it is one screen after the other")]
    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let title = self.subject.as_ref().map(Subject::title).unwrap_or_default();
        let title = Name(title.as_str());
        let stop = Some(sight.say(common::STOP));
        match &self.screen {
            Screen::Read { seen, .. } => {
                let (heading, body) = match seen {
                    Seen::Nothing if self.is_unfed => (w::HOLD_TO_PINS, w::UNFED),
                    Seen::Nothing => (w::HOLD_TO_PINS, w::ON_THE_BACK),
                    Seen::Reading => (w::HOLD_STILL, w::READING),
                    Seen::Something if self.is_unfed => (w::SOMETHING, w::UNFED),
                    Seen::Something => (w::SOMETHING, w::TURN_IT),
                };
                let message = message(Picture::Holding(Hold::Key), sight.say(heading), sight.say(body));
                let view = View::new(sight.say(w::READ_A_KEY), Content::Message(message));
                to.view("read", &View { back: stop, more: Some(sight.say(w::READ_AS)), ..view });
            }
            Screen::Kinds { selected } => {
                let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
                    let (name, detail) = match at {
                        0 => (w::CONTACT_KEY, Detail::Chosen(true)),
                        _ => (w::SEVERAL, Detail::More),
                    };
                    let action = Action::press(sight.say(if at == 0 { w::CHOOSE } else { common::OPEN }));
                    give(Row::new(sight.say(name), action).detail(detail));
                };
                let list = List { count: 2, selected: *selected, row: &row, empty: None };
                to.view("read.kind", &View::new(sight.say(w::READ_AS), Content::Menu(list)));
            }
            Screen::Unsure => {
                let content = Content::Message(warning(sight.say(w::MAY_BE_WRONG), sight.say(w::READ_AGAIN)));
                let action = Some(Action::press(sight.say(w::AGAIN)));
                let more = Some(sight.say(w::KEEP_IT));
                to.view("unsure", &View { action, more, ..View::new(title, content) });
            }
            Screen::Search { selected, going } => self.show_search(to, sight, *selected, going.is_some()),
            Screen::Types { selected, .. } => {
                let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
                    let Some(kind) = Kind::ALL.get(at).copied() else { return };
                    give(Row::new(sight.say(kind.words()), Action::press(sight.say(w::CHOOSE))));
                };
                let list = List { count: Kind::ALL.len(), selected: *selected, row: &row, empty: None };
                to.view("add", &View::new(sight.say(w::NEW_KEY), Content::List(list)));
            }
            Screen::Found { selected } => {
                let name = self.key().map(|key| w::whole(&key)).unwrap_or_default();
                let actions = [
                    Action::press(sight.say(w::SAVE)),
                    Action::press(sight.say(common::USE)).sends(),
                    Action::press(sight.say(w::MORE)),
                ];
                let key_of;
                let title = match self.place {
                    (at, of) if of > 1 => {
                        key_of = w::key_of(at, of, language);
                        key_of.as_str()
                    }
                    _ if self.began == Began::Add => sight.say(w::NEW_KEY),
                    _ => sight.say(w::KEY_READ),
                };
                let found = oxiflipper_design::Found {
                    icon: Icon::Contact,
                    thing: Name(name.as_str()),
                    actions: &actions,
                    selected: *selected,
                };
                to.view("found", &View::new(title, Content::Found(found)));
            }
            Screen::Menu { selected } => {
                let path = self.path().cloned();
                let is_favorite = || {
                    let target = path.clone().map(Target::Thing);
                    target.is_some_and(|target| sight.favorites.row(&target).is_some())
                };
                let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
                    let Some(does) = self.menu().nth(at) else { return };
                    let words = if does == Does::Favorite { common::CHANGE } else { common::OPEN };
                    let own = does.words(self.memory() > 0, self.place.1 > 1);
                    let row = Row::new(sight.say(own), Action::press(sight.say(words)));
                    give(if does == Does::Favorite { row.detail(Detail::Switch(is_favorite())) } else { row });
                };
                let count = self.menu().count();
                let list = List { count, selected: within(*selected, count), row: &row, empty: None };
                let name = if path.is_some() { "edit" } else { "more" };
                to.view(name, &View::new(title, Content::Menu(list)));
            }
            Screen::Names { selected, numbers, .. } => {
                let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
                    let number = numbers.and_then(|numbers| numbers.get(at).copied());
                    let (Some(number), Some(key), Some(icon)) = (number, self.key(), PLACES.get(at)) else {
                        return give(Row::of(Action::press(sight.say(w::TYPE_IT))).icon(Icon::Pencil));
                    };
                    let name = w::proposed(at, key.protocol(), number, language);
                    give(Row::new(name.as_str(), Action::press(sight.say(w::SAVE)).commits()).icon(*icon));
                };
                let list = List { count: NAMES + 1, selected: *selected, row: &row, empty: None };
                let content = match numbers {
                    Some(_) => Content::List(list),
                    None => Content::Loading(sight.say(common::OPENING)),
                };
                to.view("name", &View::new(sight.say(w::SAVE_AS), content));
            }
            Screen::Naming { keyboard } => {
                let words = commands(sight, w::SAVE);
                let content = Content::Keyboard { keyboard, words };
                to.view("name.type", &View::new(sight.say(w::NAME), content));
            }
            Screen::Keeping { .. } => {
                to.view("saving", &View::new(title, Content::Loading(sight.say(w::SAVING))));
            }
            Screen::Saved { is_new } => {
                let body = if *is_new { sight.say(w::IN_CARDS) } else { "" };
                to.view("saved", &View::new(title, Content::Message(check(sight.say(w::SAVED), body))));
            }
            Screen::NotSaved { why: code, keep } => {
                let content = Content::Message(warning(sight.say(w::NOT_SAVED), sight.say(why_not_saved(*code))));
                let again = match needs_another(*code) {
                    true => Action::press(sight.say(w::ANOTHER_NAME)),
                    false => Action::press(sight.say(common::TRY_AGAIN)),
                };
                // To write again to what somebody else changed would only fail again.
                let is_hopeless = matches!((code, keep), (ProblemCode::Changed, Some(Keep::Edit { .. })));
                let action = (!is_hopeless).then_some(if keep.is_some() && !needs_another(*code) {
                    again.commits()
                } else {
                    again
                });
                to.view("not-saved", &View { action, ..View::new(title, content) });
            }
            Screen::Opening { .. } => {
                to.view("opening", &View::new(title, Content::Loading(sight.say(common::OPENING))));
            }
            Screen::Linked => {
                let message = message(Picture::Icon(Icon::Contact), sight.say(w::CONNECTED), sight.say(w::WAITING));
                to.view("linked", &View { back: stop, ..View::new(sight.say(w::KEYS), Content::Message(message)) });
            }
            Screen::Ready => {
                let picture = Picture::Hold(Hold::KeyReader);
                let content = Content::Invite(message(picture, sight.say(w::PRESS_OK), sight.say(w::THEN_HOLD)));
                let action = Some(Action::press(sight.say(common::USE)).sends());
                let more = Some(sight.say(common::DETAILS));
                to.view("ready", &View { action, more, ..View::new(title, content) });
            }
            Screen::Using { .. } => {
                let (picture, heading, body) = match self.served {
                    _ if self.is_crowded => (Picture::Emitting(Icon::Contact), w::CROWDED, w::ONE_AT_A_TIME),
                    0 => (Picture::Holding(Hold::KeyReader), w::ON, w::HOLD_TO_READER),
                    // Nobody but the person knows whether it opened.
                    _ => (Picture::Emitting(Icon::Check), w::READER_READ, w::TAKE_IT_OFF),
                };
                let message = message(picture, sight.say(heading), sight.say(body));
                to.view("use", &View { back: stop, ..View::new(title, Content::Message(message)) });
            }
            Screen::CutOff { .. } => {
                let content = Content::Message(warning(sight.say(w::CUT_OFF), sight.say(w::NOT_WHOLE)));
                let action = Some(Action::press(sight.say(common::TRY_AGAIN)).sends());
                to.view("use.cut-off", &View { action, ..View::new(title, content) });
            }
            Screen::Details { scroll, .. } => self.show_details(to, sight, scroll),
            Screen::Data { line, window, .. } => {
                let Some(window) = window else {
                    return to.view("data", &View::new(title, Content::Loading(sight.say(common::OPENING))));
                };
                let count = self.memory();
                let place = w::place_of(*line, count, language);
                let byte = |at: usize| {
                    let byte = window.bytes.get(at.checked_sub(window.from)?)?;
                    (at < count).then_some(*byte)
                };
                // The line that OK changes stays in the middle, with what is before it over it.
                let scroll = Scroll::at(line.saturating_sub(2 * crate::LINE));
                let reading = Reading::Bytes(Bytes { count, byte: &byte, name: None });
                let page = Page { mark: Some(*line), state: place.as_str(), ..Page::of(reading, &scroll) };
                let action = Some(Action::press(sight.say(w::EDIT)));
                to.view("data", &View { action, ..View::new(title, Content::Page(page)) });
            }
            Screen::Bytes { keyboard, of, is_meant } => self.show_bytes(to, sight, keyboard, *of, *is_meant),
            Screen::Broken { why: reason, .. } => {
                let words = match reason {
                    Why::File(error) => w::why_broken(error),
                    Why::Code(ProblemCode::Damaged) => w::DAMAGED,
                    Why::Code(code) => why(*code),
                };
                let content = Content::Message(warning(sight.say(w::DOES_NOT_OPEN), sight.say(words)));
                let action = matches!(reason, Why::File(_)).then(|| Action::press(sight.say(common::DETAILS)));
                to.view("broken", &View { action, ..View::new(title, content) });
            }
            Screen::Fault { error, scroll } => {
                let text = w::fault(error, language);
                to.view("fault", &View::new(title, Content::Page(Page::new(text.as_str(), scroll))));
            }
            // These are in the other part.
            Screen::CopyReady { .. }
            | Screen::Copying
            | Screen::Filling { .. }
            | Screen::Stopped { .. }
            | Screen::Ended { .. } => {}
        }
    }

    /// All that are on the pins at once.
    fn show_search(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>, selected: usize, is_going: bool) {
        let row = |at: usize, give: &mut dyn FnMut(Row<'_>)| {
            let Some((rom, is_here)) = self.devices.get(at) else {
                return give(Row::of(Action::press(sight.say(w::FIND))).icon(Icon::Read));
            };
            // The family is the same on most of them, and upright only the ends of the row are left.
            let number = w::hex(rom.0.get(1..).unwrap_or_default());
            let icon = if rom.is_right() { Icon::Contact } else { Icon::Warning };
            let row = Row::new(Name(number.as_str()), Action::press(sight.say(common::OPEN))).icon(icon);
            give(row.detail(Detail::Chosen(is_here)));
        };
        let count = self.rows();
        let hint = if self.is_unfed { w::UNFED } else { w::HOLD_ONE };
        let picture = if is_going { Picture::Holding(Hold::Key) } else { Picture::Hold(Hold::Key) };
        let empty = Some(message(picture, sight.say(w::NONE_YET), sight.say(hint)));
        let list = List { count, selected: within(selected, count), row: &row, empty };
        let view = View {
            back: is_going.then(|| sight.say(common::STOP)),
            action: (!is_going && count == 0).then(|| Action::press(sight.say(w::FIND))),
            ..View::new(sight.say(w::SEVERAL_KEYS), Content::List(list))
        };
        to.view("pins", &view);
    }

    fn show_details(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>, scroll: &Scroll) {
        let (Some(subject), Some(key)) = (&self.subject, self.key()) else { return };
        let title = subject.title();
        let (language, kind) = (sight.language(), key.protocol());
        let number = w::hex(key.bytes());
        let (family, wrong) = match key {
            Key::Dallas(key) => (Some(w::hex(&key.rom.0[..1])), w::check_is(key.rom, language)),
            Key::Cyfral(_) | Key::Metakom(_) => (None, Line::of(sight.say(w::WRONG_PARITY))),
        };
        let memory = self.memory();
        let (size, bytes) = (w::size(memory), Line::from_format(format_args!("{memory}")));
        let folder = subject.path().and_then(|path| path.as_str().rsplit_once('/')).map(|(folder, _)| folder);
        let folder = folder.map(|folder| folder.strip_prefix("/ext/").unwrap_or(folder));

        let mut facts = [Fact::new("", ""); 8];
        let mut count = 0;
        let mut add = |words: Both, value| {
            if let Some(fact) = facts.get_mut(count) {
                *fact = Fact::new(sight.say(words), value);
                count += 1;
            }
        };
        // Whoever looks here wants to know first why it does not work.
        if !key.is_right() {
            add(w::LOOKS_WRONG, wrong.as_str());
        }
        add(w::NUMBER, number.as_str());
        add(w::TYPE, w::kind_name(kind));
        add(w::MAKER, kind.manufacturer());
        if let Some(family) = &family {
            add(w::FAMILY, family.as_str());
        }
        if memory > 0 {
            add(w::MEMORY, size.as_str());
        }
        // The same again would say nothing.
        if memory >= 1024 {
            add(w::BYTES, bytes.as_str());
        }
        if let Some(folder) = folder {
            add(w::FOLDER, folder);
        }
        let content = Content::Details(Details { facts: facts.get(..count).unwrap_or_default(), scroll });
        let action = Some(Action::press(sight.say(if subject.path().is_some() { w::MORE } else { w::SAVE })));
        to.view("details", &View { action, ..View::new(Name(title.as_str()), content) });
    }

    /// The keyboard for bytes. What it says over them is what a person finds out too late anywhere else.
    fn show_bytes(
        &self,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
        keyboard: &Keyboard,
        of: Typed,
        is_meant: bool,
    ) {
        let language = sight.language();
        let bytes = bytes_of(keyboard.text());
        let bytes = bytes.as_ref().map_or(&[][..], |bytes| bytes.bytes());
        let kind = match of {
            Typed::New(kind) => Some(kind.protocol()),
            Typed::Number => self.key().map(|key| key.protocol()),
            Typed::Line(_) => None,
        };
        let say = |words| Line::of(sight.say(words));
        let digits = keyboard.text().len();
        let title = match (of, kind) {
            (Typed::Line(line), _) => w::line_at(line, language),
            // It is said beside the number by then.
            _ if is_meant => say(w::NUMBER),
            (_, Some(Protocol::Dallas(_))) if digits == 14 || digits == 16 => match rom_of(bytes) {
                Some(rom) if rom.is_right() => w::check(Dallas::of(rom).rom.check(), language),
                _ => say(w::WRONG_CHECK),
            },
            (_, Some(kind @ (Protocol::Cyfral | Protocol::Metakom))) if digits == 2 * kind.size() => {
                match crate::subject::make(kind, bytes, true) {
                    Some(key) if key.is_right() => say(w::NUMBER),
                    _ => say(w::WRONG_PARITY),
                }
            }
            _ => say(w::NUMBER),
        };
        let is_metakom = kind == Some(Protocol::Metakom);
        let words = Commands {
            taken: sight.say(if is_metakom { w::LOOKS_WRONG } else { w::WRONG_CHECK }),
            ..commands(sight, if matches!(of, Typed::New(_)) { w::NEXT } else { w::SAVE })
        };
        to.view("bytes", &View::new(title.as_str(), Content::Keyboard { keyboard, words }));
    }
}

fn commands<'a>(sight: &Sight<'a, Options>, save: Both) -> Commands<'a> {
    Commands {
        save: sight.say(save),
        space: sight.say(w::SPACE),
        erase: sight.say(w::DELETE),
        all: sight.say(w::ALL),
        taken: sight.say(w::IN_USE),
    }
}

pub(crate) fn percent(done: u32, total: u32) -> u8 {
    (done.min(total) * 100 / total.max(1)) as u8
}

const _: () = assert!(WINDOW >= 128, "a page more has to be at hand on each side of the line");
