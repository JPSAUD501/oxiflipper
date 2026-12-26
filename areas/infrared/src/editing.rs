// SPDX-License-Identifier: GPL-3.0-only

//! The part that changes a remote that is saved, for a person and for a program. All else in its file stays as it is.

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, Line, List, Message, Name, Picture, Question, Row, Scroll, Text,
    Touch, View, free_name, is_same_name, leap, step, within,
};
use oxiflipper_infrared::Message as Code;
use oxiflipper_protocol::oxi::{InfraredEdit, InfraredEditChange, InfraredSave, ProblemCode, Request};
use oxiflipper_ui::{Around, At, Both, Change, Errand, Language, Route, Shown, Step, words::common};

use crate::{
    Found, Held, Infrared, Looks, Options, REMOTE, Reason, Trouble,
    act::Offer,
    ask::{POSSIBLE, Result, Said, name, whole},
    keys::{Keys, Learned, Mark, State},
    part::Scenes,
    screen::{ANSWERS, Asked, CARRIERS, EditRow, Goal, KeyRow, Naming, Screen, Write},
    show::{Give, See, kilohertz, list, message, reader, see_typing},
    words,
    work::{Edit, How, Which, Work},
};

pub(crate) struct Editing;

impl Scenes for Editing {
    const PART: u8 = 3;

    fn open(_: At<'_>, _: &Options) -> Option<Infrared> {
        // Whoever edits a remote comes from it.
        None
    }

    fn ask(request: &Request<'_>, options: &Options) -> Result<Infrared> {
        let (path, asked, edit) = match request {
            Request::InfraredFacts(asked) => {
                let name = whole(asked.button, ProblemCode::NotFound)?;
                (asked.path, Asked::List { name, from: asked.from }, None)
            }
            Request::InfraredSave(asked) if !asked.path.ends_with(REMOTE) => return Err(ProblemCode::Invalid),
            Request::InfraredSave(asked) => (asked.path, Asked::Edit(0), Some(insert(asked)?)),
            Request::InfraredEdit(asked) => (asked.path, Asked::Edit(asked.revision), Some(edit(asked)?)),
            _ => return Err(ProblemCode::Unsupported),
        };
        let area = Infrared::at(path, options)?;
        let keys = edit.map_or(area.keys, Keys::Asked);
        Ok(Infrared { screen: Screen::Asked(asked), keys, ..area })
    }

    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &See<'_>) {
        match &area.screen {
            Screen::Naming { what, selected, .. } => area.see_naming(*what, *selected, to, sight),
            Screen::Typing { what, keyboard } => see_typing(*what, keyboard, to, sight),
            Screen::TooLong { at } => {
                let name = area.keys.name(*at);
                let content =
                    message(Icon::Pencil, sight.say(words::NAME_TOO_LONG), sight.say(words::ONLY_TYPED_AGAIN));
                let action = Some(Action::press(sight.say(words::NEW_NAME)));
                to.view("key.name.long", &View { action, ..View::new(Name(name.as_str()), content) });
            }
            Screen::Details { scroll } => {
                let names = area.keys.names();
                let count = |state| names.map_or(0, |names| names.count_of(state));
                let number = |count: usize| Text::<12>::from_format(format_args!("{count}"));
                let all = [area.keys.count(), count(State::Raw), count(State::Broken)].map(number);
                let folder = area.path.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
                let folder = folder.strip_prefix("/ext/").unwrap_or(folder);
                let facts = [
                    Fact::new(sight.say(words::BUTTONS), all[0].as_str()),
                    Fact::new(sight.say(words::FOLDER), folder),
                    Fact::new(sight.say(words::NO_PROTOCOL), all[1].as_str()),
                    Fact::new(sight.say(words::DAMAGED), all[2].as_str()),
                ];
                // The last two are only there when they say something.
                let mut shown = facts;
                let mut length = 2;
                for (fact, state) in facts.iter().skip(2).zip([State::Raw, State::Broken]) {
                    if count(state) > 0 {
                        shown[length] = *fact;
                        length += 1;
                    }
                }
                let title = area.title(sight.language());
                let action = Some(Action::press(sight.say(words::EDIT)));
                let content = Content::Details(Details { facts: &shown[..length], scroll });
                to.view("details", &View { action, ..View::new(Name(title.as_str()), content) });
            }
            Screen::Edit { selected } => area.see_edit(*selected, to, sight),
            Screen::EditKeys { selected } => {
                let row = |at: usize, show: Give<'_>| {
                    let name = area.keys.say(at, reader(sight));
                    let row = Row::new(Name(name.as_str()), Action::press(sight.say(common::OPEN)));
                    let is_broken = area.keys.names().and_then(|names| names.state(at)) == Some(State::Broken);
                    show(if is_broken { row.icon(Icon::Warning) } else { row });
                };
                let empty = Message {
                    picture: Picture::Icon(Icon::Remote),
                    heading: sight.say(words::NONE_YET),
                    body: "",
                    progress: None,
                };
                let list = List { empty: Some(empty), ..list(area.keys.count(), *selected, &row) };
                to.view("edit.keys", &View::new(sight.say(words::EDIT_BUTTON), Content::List(list)));
            }
            Screen::Order { selected, carried } => {
                let row = |at: usize, show: Give<'_>| {
                    let name = area.keys.say(Infrared::carried_row(at, *selected, *carried), reader(sight));
                    show(match carried {
                        None => Row::new(Name(name.as_str()), Action::press(sight.say(words::MOVE))),
                        Some(_) if at == *selected => {
                            let drop = Action::press(sight.say(words::DROP)).commits();
                            Row::new(Name(name.as_str()), drop).detail(Detail::Carried)
                        }
                        Some(_) => Row::fact(Name(name.as_str()), ""),
                    });
                };
                let list = list(area.keys.count(), *selected, &row);
                to.view("edit.order", &View::new(sight.say(words::ORDER), Content::List(list)));
            }
            Screen::Key { at, selected, looks, .. } => area.see_key(*at, *selected, *looks, to, sight),
            Screen::Carrier { selected, now, .. } => {
                let row = |at: usize, show: Give<'_>| {
                    let carrier = CARRIERS.get(at).copied().unwrap_or_default();
                    let words = kilohertz(carrier);
                    let row = Row::new(words.as_str(), Action::press(sight.say(words::SAVE)).commits());
                    show(row.detail(Detail::Chosen(carrier == *now)));
                };
                let list = list(CARRIERS.len(), *selected, &row);
                to.view("key.carrier", &View::new(sight.say(words::CARRIER), Content::List(list)));
            }
            Screen::KeyDetails { at, looks, scroll } => {
                let title = area.keys.say(*at, reader(sight));
                let texts = looks.map(|looks| Facts::new(looks, sight));
                let facts = texts.as_ref().map(|texts| texts.all(sight));
                let content = match &facts {
                    Some((facts, count)) => Content::Details(Details { facts: &facts[..*count], scroll }),
                    None => Content::Loading(sight.say(common::OPENING)),
                };
                to.view("key.details", &View::new(Name(title.as_str()), content));
            }
            Screen::DeleteKey { at, looks, selected } => {
                let name = area.keys.say(*at, reader(sight));
                let code = match looks {
                    Some(Looks::Known(code)) => Line::from_format(format_args!(", {}", short(*code).as_str())),
                    Some(Looks::Raw { lengths, .. }) => {
                        Line::from_format(format_args!(", {lengths} {}", sight.say(words::SOME_TIMINGS)))
                    }
                    Some(Looks::Broken(_)) | None => Line::default(),
                };
                let thing = Line::from_format(format_args!("{}{}", name.as_str(), code.as_str()));
                let answers = [common::KEEP, words::DELETE].map(|words| Action::press(sight.say(words)));
                let question = Question {
                    icon: Icon::Trash,
                    thing: Name(thing.as_str()),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                to.view("delete", &View::new(sight.say(words::FOR_GOOD), Content::Question(question)));
            }
            _ => area.see_any(to, sight),
        }
    }

    fn arrow(area: &mut Infrared, touch: Touch, _: &mut Around<'_, '_, Options>) -> Step {
        let count = area.keys.count();
        let rows = match &area.screen {
            Screen::Naming { what, .. } => area.offer_count(*what),
            Screen::Key { at, .. } => area.key_rows(*at),
            _ => 0,
        };
        match &mut area.screen {
            Screen::Naming { selected, .. } => *selected = leap(*selected, rows, touch),
            Screen::Details { scroll } | Screen::KeyDetails { scroll, .. } => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            Screen::Edit { selected } => *selected = step(*selected, EditRow::ALL.len(), touch),
            Screen::EditKeys { selected } | Screen::Order { selected, .. } => *selected = leap(*selected, count, touch),
            Screen::Key { selected, .. } => *selected = step(*selected, rows, touch),
            Screen::Carrier { selected, .. } => *selected = step(*selected, CARRIERS.len(), touch),
            Screen::DeleteKey { selected, .. } => *selected = step(*selected, ANSWERS, touch),
            _ => return area.arrow_any(touch),
        }
        Change::Moved.into()
    }

    fn ok(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut area.screen {
            Screen::Naming { what: Naming::Key(at), selected, .. } => {
                let (at, selected) = (*at, *selected);
                area.rename(at, selected)
            }
            Screen::Details { .. } => area.opened(Screen::Edit { selected: 0 }),
            Screen::Edit { selected } => {
                let row = EditRow::ALL[within(*selected, EditRow::ALL.len())];
                area.edit(row, around)
            }
            Screen::EditKeys { selected } => {
                let at = *selected;
                area.go(Goal::Key(at));
                Change::Opened.into()
            }
            Screen::Order { selected, carried } => match *carried {
                None => {
                    *carried = Some(*selected);
                    Change::Moved.into()
                }
                Some(from) if from == *selected => {
                    *carried = None;
                    Change::Moved.into()
                }
                Some(from) => {
                    let to = *selected;
                    area.opened(Screen::Writing(Write::Move { from, to }, Line::default()))
                }
            },
            Screen::Key { at, selected, looks, .. } => {
                let (at, selected, looks) = (*at, *selected, *looks);
                area.key(at, selected, looks)
            }
            Screen::Carrier { at, selected, .. } => {
                let write = Write::Carrier { at: *at, frequency: CARRIERS[within(*selected, CARRIERS.len())] };
                area.opened(Screen::Writing(write, Line::default()))
            }
            Screen::DeleteKey { at, selected, .. } => match (*selected, *at) {
                (0, _) => area.back(),
                (_, at) => area.opened(Screen::Writing(Write::Delete { at }, Line::default())),
            },
            Screen::TooLong { at } => {
                let what = Naming::Key(*at);
                area.opened(Screen::Typing { what, keyboard: Infrared::no_name() })
            }
            _ => area.ok_any(),
        }
    }

    fn types(area: &mut Infrared, touch: Touch, is_ok: bool, around: &Around<'_, '_, Options>) -> Option<Step> {
        area.type_in(touch, is_ok, around, |area, what, name| match what {
            Naming::Key(at) => area.renamed(at, name),
            Naming::New(_) | Naming::Remote(_) => Change::Stay.into(),
        })
    }

    fn wants(area: &Infrared) -> Option<Work> {
        let path = || area.path.clone();
        let place = |at| match area.keys.names()?.mark(at)? {
            Mark::Signal { place, .. } => Some(place),
            Mark::Group(_) => None,
        };
        match &area.screen {
            Screen::Opening { .. } => Some(Work::Open { path: path() }),
            Screen::Key { at, is_sending: true, .. } => {
                Some(area.sends(area.keys.what(*at, &area.path)?, How::Held))
            }
            Screen::Key { at, looks: None, .. }
            | Screen::KeyDetails { at, looks: None, .. }
            | Screen::DeleteKey { at, looks: None, .. } => Some(Work::Look { path: path(), place: place(*at)? }),
            Screen::Writing(write, name) => Some(area.saves(match *write {
                Write::Rename { at } => Edit::Rename { which: Which::At(at), name: name.clone() },
                Write::Delete { at } => Edit::Delete { which: Which::At(at) },
                Write::Move { from, to } => Edit::Move { which: Which::At(from), to },
                Write::Carrier { at, frequency } => Edit::Carrier { which: Which::At(at), frequency },
                Write::New(_) | Write::Learned => return None,
            })),
            Screen::Asked(Asked::List { name, from }) => {
                Some(Work::List { path: path(), name: name.clone(), from: *from })
            }
            Screen::Asked(Asked::Edit(revision)) => {
                let Keys::Asked(edit) = &area.keys else { return None };
                Some(Work::Edit { path: path(), edit: edit.clone(), revision: Some(*revision) })
            }
            _ => None,
        }
    }

    fn finds(area: &mut Infrared, found: Found, _: Language) -> Step {
        match (found, &mut area.screen) {
            (
                Found::Looks(new),
                Screen::Key { looks, .. } | Screen::KeyDetails { looks, .. } | Screen::DeleteKey { looks, .. },
            ) => {
                *looks = Some(new);
                Change::Moved.into()
            }
            (found, _) => area.finds_any(found),
        }
    }
}

fn edit(asked: &InfraredEdit<'_>) -> Result<Edit> {
    let InfraredEdit { new_protocol: protocol, new_address: address, new_command: command, .. } = *asked;
    let InfraredEdit { new_timings: timings, carrier, duty, .. } = *asked;
    if asked.button.is_empty() && asked.change != InfraredEditChange::Recognize {
        return Err(ProblemCode::Invalid);
    }
    let which = Which::Named(whole(asked.button, ProblemCode::NotFound)?);
    Ok(match asked.change {
        InfraredEditChange::Nothing => return Err(ProblemCode::Invalid),
        InfraredEditChange::Rename => Edit::Rename { which, name: Line::of(name(asked.name)?) },
        InfraredEditChange::Move => {
            Edit::Move { which, to: asked.position.checked_sub(1).ok_or(ProblemCode::Invalid)? as usize }
        }
        InfraredEditChange::Delete => Edit::Delete { which },
        InfraredEditChange::Carrier if POSSIBLE.contains(&carrier) => Edit::Carrier { which, frequency: carrier },
        InfraredEditChange::Carrier => return Err(ProblemCode::Invalid),
        InfraredEditChange::Replace => {
            Edit::Replace { which, signal: Said { protocol, address, command, timings, carrier, duty }.signal()? }
        }
        InfraredEditChange::Recognize => Edit::Recognize { which: (!asked.button.is_empty()).then_some(which) },
    })
}

fn insert(asked: &InfraredSave<'_>) -> Result<Edit> {
    let InfraredSave { protocol, address, command, timings, carrier, duty, is_numbered, .. } = *asked;
    Ok(Edit::Insert {
        name: Line::of(name(asked.button)?),
        is_numbered,
        signal: Said { protocol, address, command, timings, carrier, duty }.signal()?,
        at: asked.position.checked_sub(1).map_or(usize::MAX, |at| at as usize),
    })
}

impl Infrared {
    /// A row of the menu of a remote.
    fn edit(&mut self, row: EditRow, around: &mut Around<'_, '_, Options>) -> Step {
        match row {
            EditRow::Add => self.teach(Learned::more_for),
            EditRow::Button => self.opened(Screen::EditKeys { selected: 0 }),
            EditRow::Order => self.opened(Screen::Order { selected: 0, carried: None }),
            EditRow::Rename => Step::Go(Route::Errand(Errand::Name(self.thing()))),
            EditRow::Favorite => self.turn_favorite(around),
            EditRow::Place => Step::Go(Route::Errand(Errand::Place(self.thing()))),
            EditRow::Delete => Step::Go(Route::Errand(Errand::Delete(self.thing()))),
        }
    }

    /// A row of the menu of a button.
    fn key(&mut self, at: usize, selected: usize, looks: Option<Looks>) -> Step {
        let Some(row) = self.key_row(at, selected) else { return Change::Stay.into() };
        let screen = match row {
            KeyRow::Send => {
                self.screen = Screen::Key { at, selected, looks, is_sending: true };
                return Change::Moved.into();
            }
            KeyRow::Learn => return self.teach(|names| Learned::again(names, at)),
            KeyRow::Carrier => match looks {
                Some(Looks::Raw { frequency, .. }) => {
                    let selected = CARRIERS.iter().position(|carrier| *carrier == frequency).unwrap_or(3);
                    Screen::Carrier { at, selected, now: frequency }
                }
                // It is known in a moment.
                _ => return Change::Stay.into(),
            },
            KeyRow::Rename => self.naming(Naming::Key(at)),
            KeyRow::Details => Screen::KeyDetails { at, looks, scroll: Scroll::default() },
            KeyRow::Delete => Screen::DeleteKey { at, looks, selected: 0 },
        };
        self.opened(screen)
    }

    /// The person chose a name for a button of a file.
    fn rename(&mut self, at: usize, row: usize) -> Step {
        let what = Naming::Key(at);
        let name = match self.offer(what, row) {
            Some(Offer::Button(button)) => Line::of(button.name()),
            Some(Offer::Climate(climate)) => climate.name(),
            // With the name that it has now, to be changed.
            Some(Offer::Type) => {
                let screen = match Self::keyboard_for(&self.keys.name(at)) {
                    Some(keyboard) => Screen::Typing { what, keyboard },
                    None => Screen::TooLong { at },
                };
                return self.opened(screen);
            }
            Some(Offer::Own) | None => return Change::Stay.into(),
        };
        self.opened(Screen::Writing(Write::Rename { at }, name))
    }

    fn renamed(&mut self, at: usize, name: &Line) -> Step {
        let Keys::Saved(names) = &self.keys else { return Change::Stay.into() };
        let is_taken = |name: &str| names.has(name) && !is_same_name(names.name(at), name);
        let free = free_name(name.as_str(), is_taken);
        if self.corrects(name, free.as_ref()) {
            return Change::Corrected.into();
        }
        self.opened(Screen::Writing(Write::Rename { at }, name.clone()))
    }

    fn see_edit(&self, selected: usize, to: &mut Shown<'_>, sight: &See<'_>) {
        let row = |at: usize, show: Give<'_>| {
            let open = Action::press(sight.say(common::OPEN));
            show(match EditRow::ALL.get(at) {
                Some(EditRow::Add) => Row::new(sight.say(words::ADD_BUTTONS), open),
                Some(EditRow::Button) => Row::new(sight.say(words::EDIT_BUTTON), open),
                Some(EditRow::Order) => Row::new(sight.say(words::ORDER), open),
                Some(EditRow::Rename) => Row::new(sight.say(words::RENAME), open),
                Some(EditRow::Favorite) => self.favorite(sight),
                Some(EditRow::Place) => Row::new(sight.say(words::MOVE_TO), open),
                Some(EditRow::Delete) | None => Row::new(sight.say(words::DELETE), open),
            });
        };
        let title = self.title(sight.language());
        let content = Content::Menu(list(EditRow::ALL.len(), selected, &row));
        to.view("edit", &View::new(Name(title.as_str()), content));
    }

    fn see_key(&self, at: usize, selected: usize, looks: Option<Looks>, to: &mut Shown<'_>, sight: &See<'_>) {
        let carrier = match looks {
            Some(Looks::Raw { frequency, .. }) => kilohertz(frequency),
            _ => Line::default(),
        };
        let row = |row: usize, show: Give<'_>| {
            let open = Action::press(sight.say(common::OPEN));
            show(match self.key_row(at, row) {
                Some(KeyRow::Send) => Row::of(Action::at_once(sight.say(common::SEND)).sends()),
                Some(KeyRow::Learn) => Row::new(sight.say(words::LEARN), open),
                Some(KeyRow::Carrier) => {
                    Row::new(sight.say(words::CARRIER), open).detail(Detail::Text(carrier.as_str().into()))
                }
                Some(KeyRow::Rename) => Row::new(sight.say(words::RENAME), open),
                Some(KeyRow::Details) => Row::new(sight.say(common::DETAILS), open),
                Some(KeyRow::Delete) | None => Row::new(sight.say(words::DELETE), open),
            });
        };
        let title = self.keys.say(at, reader(sight));
        let content = Content::Menu(list(self.key_rows(at), selected, &row));
        to.view("key", &View::new(Name(title.as_str()), content));
    }
}

/// Of a recording. The receiver hides the carrier, so what this device and Momentum write for it is a guess, and a file
/// cannot say whether somebody chose it.
fn carrier_of(frequency: u32) -> Line {
    let words = kilohertz(frequency);
    if frequency == Held::CARRIER.frequency { Line::from_format(format_args!("{}?", words.as_str())) } else { words }
}

/// Two digits for each byte.
fn hex(number: u32, bits: u32) -> Text<8> {
    let width = 2 * bits.div_ceil(8) as usize;
    Text::from_format(format_args!("{number:0width$X}"))
}

/// "NEC 04 08".
fn short(code: Code) -> Line {
    let protocol = code.protocol();
    let (address, command) =
        (hex(code.address(), protocol.address_bits()), hex(code.command(), protocol.command_bits()));
    Line::from_format(format_args!("{} {} {}", protocol.name(), address.as_str(), command.as_str()))
}

/// The texts of what is known of a signal.
struct Facts {
    all: [(Both, Line); 3],
}

impl Facts {
    fn new(looks: Looks, sight: &See<'_>) -> Self {
        let all = match looks {
            Looks::Known(code) => {
                let protocol = code.protocol();
                [
                    (words::PROTOCOL, Line::of(protocol.name())),
                    (words::ADDRESS, Line::of(hex(code.address(), protocol.address_bits()).as_str())),
                    (words::COMMAND, Line::of(hex(code.command(), protocol.command_bits()).as_str())),
                ]
            }
            Looks::Raw { frequency, lengths } => [
                (words::PROTOCOL, Line::of(sight.say(words::UNKNOWN))),
                (words::TIMINGS, Line::from_format(format_args!("{lengths}"))),
                (words::CARRIER, carrier_of(frequency)),
            ],
            Looks::Broken(Trouble { reason, line }) => {
                let reason =
                    if reason == Reason::Damaged { Line::default() } else { Line::of(sight.say(reason.words())) };
                let line = Line::from_format(format_args!("{}", line.unwrap_or_default()));
                [(words::DAMAGED, reason), (words::LINE, line), (words::LINE, Line::default())]
            }
        };
        Self { all }
    }

    /// Those that say something.
    fn all<'a>(&'a self, sight: &See<'a>) -> ([Fact<'a>; 3], usize) {
        let facts = self.all.each_ref().map(|(name, value)| Fact::new(sight.say(*name), value.as_str()));
        // Only what is wrong with a signal has fewer.
        let count = if facts[2].value.is_empty() { 2 } else { 3 };
        (facts, count)
    }
}
