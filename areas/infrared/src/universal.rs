// SPDX-License-Identifier: GPL-3.0-only

//! The part with the signals of many devices: a library, and what goes out of it until something answers.

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, Message, Name, Picture, Progress, Row, Touch, View, Weight, leap, step,
};
use oxiflipper_protocol::oxi::{ProblemCode, Request};
use oxiflipper_ui::{Around, At, Both, Change, Language, Shown, Step, Wrong, words::common};

use crate::{
    ASSETS, Found, Infrared, Options,
    ask::{Result, name},
    button::Kind,
    keys::{Keys, Learned, Mark, Names},
    part::Scenes,
    screen::{Asked, Goal, LIBRARIES, Models, Screen, Source, TriedRow},
    show::{Give, See, list, message, reader},
    words,
    work::{How, What, Work},
};

pub(crate) struct Universal;

impl Scenes for Universal {
    const PART: u8 = 2;

    fn open(area: &mut Infrared, at: At<'_>, _: &Options) -> Option<()> {
        let At { entry: "universal", row, .. } = at else { return None };
        area.screen = Screen::Universal { selected: row.unwrap_or(0).min(LIBRARIES.len()) };
        Some(())
    }

    fn ask(area: &mut Infrared, request: &Request<'_>) -> Result<()> {
        match request {
            Request::InfraredLibraries(asked) => {
                area.is_asked("", Screen::Asked(Asked::Libraries { from: asked.from.max(1) }))
            }
            Request::InfraredTry(asked) => {
                let mut names = Names::default();
                // Nobody counted them.
                names.push(name(asked.button, "button")?, Mark::Group(0));
                let from = asked.from.max(1);
                let to = Some(asked.to).filter(|to| *to > 0);
                if to.is_some_and(|to| to < from) {
                    return Err(Wrong::value("to"));
                }
                area.keys = Keys::Library(names);
                let models = Models::default();
                area.is_asked(asked.path, Screen::Trying { at: 0, from, sent: from - 1, to, models })
            }
            _ => Err(ProblemCode::Unsupported.into()),
        }
    }

    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &See<'_>) {
        match &area.screen {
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
                    show(Row::new(Name(name.as_str()), Action::press(sight.say(words::TEST)).sends()));
                };
                let title = area.title(sight.language());
                let list = list(area.keys.count() + 1, *selected, &row);
                to.view("universal.keys", &View::new(Name(title.as_str()), Content::Menu(list)));
            }
            Screen::Trying { at, sent, models, .. } => {
                let (total, sent) = (area.signals(*at), *sent);
                let progress = match total {
                    0 => Progress::Unknown,
                    _ => Progress::Known((sent.min(total) * 100 / total) as u8),
                };
                // The person has the Flipper in the hand, and looks at the device.
                let is_tv = area.library().is_some_and(|library| library.kind == Kind::Tv);
                let heading = if is_tv { words::POINT_AT_TV } else { words::POINT_AT_IT };
                let name = area.keys.say(*at, reader(sight));
                let body =
                    Line::from_format(format_args!("{}, {}", name.as_str(), of_all(sent, total, sight).as_str()));
                let body = match models.now() {
                    "" => body,
                    model => Line::from_format(format_args!("{}\n{}", body.as_str(), brief(model).as_str())),
                };
                let message = Message {
                    picture: Picture::Emitting(area.library().map_or(Icon::Remote, |library| library.icon)),
                    heading: sight.say(heading),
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
            Screen::Tried { at, number, selected, models, .. } => {
                let of_all = of_all(*number, area.signals(*at), sight);
                let model = models.of(*number);
                let row = |at: usize, show: Give<'_>| {
                    show(match TriedRow::ALL.get(at) {
                        Some(TriedRow::Test) => Row::of(Action::at_once(sight.say(words::TEST)).sends()),
                        Some(TriedRow::Save) => Row::of(Action::press(sight.say(words::SAVE))),
                        Some(TriedRow::GoOn) => Row::of(Action::press(sight.say(words::NO_GO_ON)).sends()),
                        Some(TriedRow::Signal) => {
                            Row::new(sight.say(words::SIGNAL), Action::press(sight.say(common::CHANGE)))
                                .detail(Detail::Choice(of_all.as_str().into()))
                        }
                        None => Row::fact(Name(model), ""),
                    });
                };
                // What is sent from here is this one, and the key that went down for it sends no other.
                let title = words::with(words::WAS_IT, number, sight.language());
                let list = list(area.tried_rows(), *selected, &row);
                to.view("tried", &View::new(Name(title.as_str()), Content::Menu(list)));
            }
            _ => area.see_any(to, sight),
        }
    }

    fn arrow(area: &mut Infrared, touch: Touch, _: &mut Around<'_, '_, Options>) -> Step {
        let (count, tried) = (area.keys.count(), area.tried_rows());
        match &mut area.screen {
            Screen::Universal { selected } => *selected = leap(*selected, LIBRARIES.len() + 1, touch),
            Screen::Library { selected } => *selected = leap(*selected, count + 1, touch),
            Screen::Tried { selected, is_sending, .. } => match (TriedRow::ALL.get(*selected), touch) {
                (
                    Some(TriedRow::Signal),
                    Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right)),
                ) => {
                    area.take_beside(key);
                }
                _ => (*selected, *is_sending) = (step(*selected, tried, touch), false),
            },
            _ => return area.arrow_any(touch),
        }
        Change::Moved.into()
    }

    fn ok(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut area.screen {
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
                area.opened(Screen::Trying { at, from: 1, sent: 0, to: None, models: Models::default() })
            }
            Screen::Library { .. } => area.turn_favorite(around),
            Screen::Trying { at, from, sent, models, .. } => {
                // It takes a person a moment to press the key, and one more went out by then.
                let tried = Infrared::tried(*at, sent.saturating_sub(1).max(*from), models.until(*sent));
                area.opened(tried)
            }
            Screen::NoneWorked { .. } => {
                let kind = area.library().map_or(Kind::Any, |library| library.kind);
                area.learn(Learned::new(kind));
                area.opened(if kind == Kind::Air { Screen::SetIt } else { Infrared::listen(0) })
            }
            Screen::Tried { at, number, selected, is_sending, .. } => {
                let (at, number) = (*at, *number);
                match TriedRow::ALL.get(*selected) {
                    Some(TriedRow::Test) => *is_sending = true,
                    Some(TriedRow::Save) => return area.opened(Infrared::names(Source::Library { at, number })),
                    Some(TriedRow::GoOn) if number < area.most_signals(at) => {
                        let models = Models::default();
                        return area.opened(Screen::Trying { at, from: number + 1, sent: number, to: None, models });
                    }
                    Some(TriedRow::GoOn) => return area.opened(Screen::NoneWorked { at }),
                    Some(TriedRow::Signal) => area.take_beside(Key::Right),
                    None => return Change::Stay.into(),
                }
                Change::Moved.into()
            }
            _ => area.ok_any(),
        }
    }

    fn wants(area: &Infrared) -> Option<Work> {
        let path = || area.path.clone();
        match &area.screen {
            Screen::Opening { .. } => Some(Work::Library { path: path() }),
            Screen::Trying { at, from: number, to, .. } => Some(Work::Try {
                path: path(),
                name: area.keys.name(*at),
                number: *number,
                to: *to,
                from: area.through,
            }),
            Screen::Tried { at, number, is_sending: true, .. } => {
                let what = What::Numbered { path: path(), name: area.keys.name(*at), number: *number };
                Some(area.sends(what, How::Held))
            }
            Screen::Asked(Asked::Libraries { from }) => Some(Work::Libraries { from: *from }),
            _ => None,
        }
    }

    fn finds(area: &mut Infrared, found: Found, _: Language) -> Step {
        match (found, &mut area.screen, &mut area.keys) {
            (Found::Group { name, count }, Screen::Opening { .. }, keys) => {
                if let Keys::Saved(_) = keys {
                    *keys = Keys::Library(Names::default());
                }
                if let Keys::Library(names) = keys {
                    names.push(name.as_str(), Mark::Group(count));
                }
            }
            (Found::Model(name), Screen::Trying { sent, models, .. }, _) => {
                models.change(name, *sent + 1);
                return Change::Progress.into();
            }
            (found, ..) => return area.finds_any(found),
        }
        Change::Stay.into()
    }
}

impl Infrared {
    /// Nobody counted them for a program.
    fn most_signals(&self, at: usize) -> u32 {
        match self.signals(at) {
            0 => u32::MAX,
            count => count,
        }
    }

    /// The signal before the one that may have worked, or the one after it.
    fn take_beside(&mut self, key: Key) {
        let Screen::Tried { at, number, .. } = self.screen else { return };
        let beside = if key == Key::Left { number - 1 } else { number + 1 };
        let beside = beside.clamp(1, self.most_signals(at));
        if let Screen::Tried { number, .. } = &mut self.screen {
            *number = beside;
        }
    }

    /// Of what the device is has a row of its own, when that is known.
    fn tried_rows(&self) -> usize {
        match &self.screen {
            Screen::Tried { number, models, .. } => TriedRow::ALL.len() + usize::from(!models.of(*number).is_empty()),
            _ => 0,
        }
    }
}

/// "86 of 324", or only the number when nobody counted them.
fn of_all(number: u32, total: u32, sight: &See<'_>) -> Line {
    match total {
        0 => Line::from_format(format_args!("{number}")),
        _ => Line::from_format(format_args!("{number} {} {total}", sight.say(Both("of", "de")))),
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
