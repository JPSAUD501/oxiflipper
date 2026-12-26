// SPDX-License-Identifier: GPL-3.0-only

//! The part with the signals of many devices: a library, what goes out of it until something answers, and the remote that
//! is made of what did.

use oxiflipper_design::{
    Action, Axis, Content, Detail, Icon, Key, Line, Message, Name, Pad, Picture, Progress, Row, Side, Text,
    Touch, View, Weight, leap, step,
};
use oxiflipper_protocol::oxi::{ProblemCode, Request};
use oxiflipper_ui::{Around, At, Both, Change, Language, Shown, Step, words::common};

use crate::{
    ASSETS, Found, Infrared, Options,
    ask::{Result, name},
    button::Kind,
    keys::{Keys, Learned, Mark, Names},
    part::Scenes,
    screen::{Asked, Goal, LIBRARIES, Naming, Screen, Source, Write},
    show::{Give, See, list, message, reader, see_typing},
    words,
    work::{How, What, Work},
};

pub(crate) struct Universal;

impl Scenes for Universal {
    const PART: u8 = 2;

    fn open(at: At<'_>, options: &Options) -> Option<Infrared> {
        let At { entry: "universal", row, .. } = at else { return None };
        Some(Infrared::empty(Screen::Universal { selected: row.unwrap_or(0).min(LIBRARIES.len()) }, options))
    }

    fn ask(request: &Request<'_>, options: &Options) -> Result<Infrared> {
        match request {
            Request::InfraredLibraries(asked) => {
                let screen = Screen::Asked(Asked::Libraries { from: asked.from.max(1) });
                Ok(Infrared { screen, ..Infrared::at("", options)? })
            }
            Request::InfraredTry(asked) => {
                let mut names = Names::default();
                // Nobody counted them.
                names.push(name(asked.button)?, Mark::Group(0));
                let from = asked.from.max(1);
                let to = Some(asked.to).filter(|to| *to > 0);
                if to.is_some_and(|to| to < from) {
                    return Err(ProblemCode::Invalid);
                }
                let screen = Screen::Trying { at: 0, from, sent: from - 1, to, model: Line::default() };
                Ok(Infrared { screen, keys: Keys::Library(names), ..Infrared::at(asked.path, options)? })
            }
            _ => Err(ProblemCode::Unsupported),
        }
    }

    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &See<'_>) {
        match &area.screen {
            Screen::Typing { what, keyboard } => see_typing(*what, keyboard, to, sight),
            Screen::Names { source, selected, taken, is_ready } => {
                area.see_names(*source, *selected, *taken, *is_ready, to, sight);
            }
            Screen::Universal { selected } => {
                let row = |at: usize, show: Give<'_>| {
                    let open = Action::press(sight.say(common::OPEN));
                    show(match LIBRARIES.get(at) {
                        Some(library) => Row::new(sight.say(library.words), open).icon(library.icon),
                        None => Row::new(sight.say(words::OTHER_FILE), open).icon(Icon::Folder),
                    });
                };
                let list = list(LIBRARIES.len() + 1, *selected, &row);
                to.view("universal", &View::new(sight.say(words::UNIVERSAL), Content::List(list)));
            }
            Screen::Library { selected } => {
                let row = |at: usize, show: Give<'_>| {
                    if at == area.keys.count() {
                        return show(area.favorite(sight));
                    }
                    let name = area.keys.say(at, reader(sight));
                    let count = Text::<12>::from_format(format_args!("{}", area.signals(at)));
                    let test = Action::press(sight.say(words::TEST)).sends();
                    show(Row::new(Name(name.as_str()), test).detail(Detail::Text(count.as_str().into())));
                };
                let title = area.title(sight.language());
                let list = list(area.keys.count() + 1, *selected, &row);
                to.view("universal.keys", &View::new(Name(title.as_str()), Content::Menu(list)));
            }
            Screen::Trying { at, sent, model, .. } => {
                let (total, sent) = (area.signals(*at), *sent);
                let heading = area.keys.say(*at, reader(sight));
                let of = sight.say(Both("of", "de"));
                let (body, progress) = match total {
                    0 => (Line::from_format(format_args!("{sent}")), Progress::Unknown),
                    _ => {
                        let done = (sent.min(total) * 100 / total) as u8;
                        (Line::from_format(format_args!("{sent} {of} {total}")), Progress::Known(done))
                    }
                };
                let body = match model.as_str() {
                    "" => body,
                    model => Line::from_format(format_args!("{}\n{}", body.as_str(), brief(model).as_str())),
                };
                let message = Message {
                    picture: Picture::Emitting(area.library().map_or(Icon::Remote, |library| library.icon)),
                    heading: heading.as_str(),
                    body: body.as_str(),
                    progress: Some(progress),
                };
                let title = area.title(sight.language());
                let action = Some(Action::press(sight.say(words::WORKED)));
                let back = Some(sight.say(common::STOP));
                let view = View { action, back, ..View::new(Name(title.as_str()), Content::Message(message)) };
                to.view("trying", &view);
            }
            Screen::NoneWorked { .. } => {
                let title = area.title(sight.language());
                let content = message(Icon::Remote, sight.say(words::NONE_WORKED), sight.say(words::LEARN_INSTEAD));
                let action = Some(Action::press(sight.say(words::LEARN)));
                to.view("trying.none", &View { action, ..View::new(Name(title.as_str()), content) });
            }
            Screen::Tried { at, number, is_sending } => {
                let (title, name) = (area.title(sight.language()), area.keys.say(*at, reader(sight)));
                let title = Line::from_format(format_args!("{} {} {number}", title.as_str(), name.as_str()));
                let shows = |words| Some(Side::shows(sight.say(words)));
                let pad = Pad {
                    vertical: Axis::Pair(shows(words::NEW_REMOTE), Some(Side::once(sight.say(words::GO_ON)))),
                    horizontal: Axis::Pair(shows(words::PREVIOUS), shows(words::NEXT)),
                    center: Action::at_once(sight.say(common::SEND)).sends(),
                    pressed: is_sending.then_some(Key::Ok),
                };
                to.view("tried", &View::new(Name(title.as_str()), Content::Pad(pad)));
            }
            _ => area.see_any(to, sight),
        }
    }

    fn arrow(area: &mut Infrared, touch: Touch, _: &mut Around<'_, '_, Options>) -> Step {
        let count = area.keys.count();
        match &mut area.screen {
            Screen::Names { selected, taken, .. } => *selected = step(*selected, Infrared::name_rows(*taken), touch),
            Screen::Universal { selected } => *selected = leap(*selected, LIBRARIES.len() + 1, touch),
            Screen::Library { selected } => *selected = leap(*selected, count + 1, touch),
            Screen::Tried { at, number, .. } => {
                let (at, number) = (*at, *number);
                return area.touch_tried(at, number, touch);
            }
            _ => return area.arrow_any(touch),
        }
        Change::Moved.into()
    }

    fn ok(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut area.screen {
            Screen::Names { .. } => area.takes_name(around.settings().language),
            Screen::Universal { selected } => match LIBRARIES.get(*selected) {
                Some(library) => {
                    area.from = Goal::Universal(*selected);
                    area.path = Line::from_format(format_args!("{ASSETS}{}", library.file));
                    area.reopen(Goal::Library(0))
                }
                None => {
                    let last = Some(&area.path).filter(|path| !path.as_str().is_empty() && area.library().is_none());
                    Infrared::pick(words::OTHER_FILE, last)
                }
            },
            Screen::Library { selected } if *selected < area.keys.count() => {
                let at = *selected;
                area.opened(Screen::Trying { at, from: 1, sent: 0, to: None, model: Line::default() })
            }
            Screen::Library { .. } => area.turn_favorite(around),
            Screen::Trying { at, from, sent, .. } => {
                // It takes a person a moment to press the key, and one more went out by then.
                let (at, number) = (*at, sent.saturating_sub(1).max(*from));
                area.opened(Screen::Tried { at, number, is_sending: false })
            }
            Screen::NoneWorked { .. } => {
                let kind = area.library().map_or(Kind::Any, |library| library.kind);
                area.learn(Learned::new(kind));
                area.opened(if kind == Kind::Air { Screen::SetIt } else { Infrared::listen(0) })
            }
            Screen::Tried { is_sending, .. } => {
                *is_sending = true;
                Change::Moved.into()
            }
            _ => area.ok_any(),
        }
    }

    fn types(area: &mut Infrared, touch: Touch, is_ok: bool, around: &Around<'_, '_, Options>) -> Option<Step> {
        area.type_in(touch, is_ok, around, |area, what, name| match what {
            Naming::Remote(source) => area.named(source, name),
            Naming::New(_) | Naming::Key(_) => Change::Stay.into(),
        })
    }

    fn wants(area: &Infrared) -> Option<Work> {
        let path = || area.path.clone();
        match &area.screen {
            Screen::Opening { .. } => Some(Work::Library { path: path() }),
            Screen::Names { is_ready: false, .. } => Some(Work::Remotes),
            Screen::Trying { at, from: number, to, .. } => Some(Work::Try {
                path: path(),
                name: area.keys.name(*at),
                number: *number,
                to: *to,
                from: area.through,
            }),
            Screen::Tried { at, number, is_sending: true } => {
                let what = What::Numbered { path: path(), name: area.keys.name(*at), number: *number };
                Some(area.sends(what, How::Held))
            }
            Screen::Writing(Write::New(Source::Library { at, number }), name) => {
                let to = Infrared::new_path(name);
                Some(Work::Collect { path: path(), name: area.keys.name(*at), number: *number, to })
            }
            Screen::Asked(Asked::Libraries { from }) => Some(Work::Libraries { from: *from }),
            _ => None,
        }
    }

    fn finds(area: &mut Infrared, found: Found, language: Language) -> Step {
        match (found, &mut area.screen, &mut area.keys) {
            (Found::Group { name, count }, Screen::Opening { .. }, keys) => {
                if let Keys::Saved(_) = keys {
                    *keys = Keys::Library(Names::default());
                }
                if let Keys::Library(names) = keys {
                    names.push(name.as_str(), Mark::Group(count));
                }
            }
            (Found::Model(name), Screen::Trying { model, .. }, _) => {
                *model = name;
                return Change::Progress.into();
            }
            (Found::Remote(name), ..) => area.is_taken(&name, language),
            (Found::Free(name), ..) => return area.is_free(&name),
            (found, ..) => return area.finds_any(found),
        }
        Change::Stay.into()
    }
}

impl Infrared {
    fn touch_tried(&mut self, at: usize, number: u32, touch: Touch) -> Step {
        let (Touch::Press(key) | Touch::Repeat(key @ (Key::Left | Key::Right))) = touch else {
            return Change::Stay.into();
        };
        let most = match self.signals(at) {
            0 => u32::MAX,
            count => count,
        };
        match key {
            Key::Left | Key::Right => {
                let step = if key == Key::Left { number.saturating_sub(1) } else { number + 1 };
                let number = step.clamp(1, most);
                self.screen = Screen::Tried { at, number, is_sending: false };
                Change::Moved.into()
            }
            Key::Up => self.opened(Self::names(Source::Library { at, number })),
            Key::Down if number < most => {
                self.opened(Screen::Trying { at, from: number + 1, sent: number, to: None, model: Line::default() })
            }
            Key::Down => self.opened(Screen::NoneWorked { at }),
            Key::Ok | Key::Back => Change::Stay.into(),
        }
    }
}

/// As much of a model as one line beside a picture takes. What tells most is who made it, and that comes first.
fn brief(model: &str) -> Line {
    const ROOM: i32 = 80;
    let model = Line::of(model);
    if Weight::Regular.width(model.as_str()) <= ROOM {
        return model;
    }
    let cut = |(end, _)| Line::from_format(format_args!("{}…", model.as_str()[..end].trim_end()));
    let fits = |line: &Line| Weight::Regular.width(line.as_str()) <= ROOM;
    model.as_str().char_indices().rev().map(cut).find(fits).unwrap_or_default()
}
