// SPDX-License-Identifier: GPL-3.0-only

//! The parts that save: what was learned, also some time ago, or what worked of a library, gets a name and is a remote.

use oxiflipper_design::{Action, Icon, Name, Touch, View, step};
use oxiflipper_protocol::oxi::{ProblemCode, Request};
use oxiflipper_ui::{Around, At, Change, Language, Shown, Step};

use crate::{
    Found, Infrared, Options,
    ask::Result,
    keys::{Keys, Learned},
    part::Scenes,
    screen::{Goal, Naming, Screen, Source, Write},
    show::{See, message, see_typing},
    words,
    work::{To, Work},
};

pub(crate) struct Saving;

impl Scenes for Saving {
    const PART: u8 = 4;

    fn open(area: &mut Infrared, at: At<'_>, _: &Options) -> Option<()> {
        let At { entry: "learned", .. } = at else { return None };
        area.screen = Screen::Opening { then: Goal::Learned };
        Some(())
    }

    fn ask(_: &mut Infrared, _: &Request<'_>) -> Result<()> {
        Err(ProblemCode::Unsupported.into())
    }

    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &See<'_>) {
        match &area.screen {
            Screen::Learned { selected } => area.see_learned(*selected, to, sight),
            Screen::Names { source, selected, made, taken, is_ready } => {
                area.see_names(*source, *selected, is_ready.then_some(made), *taken, to, sight);
            }
            Screen::Typing { what, keyboard } => see_typing(*what, keyboard, to, sight),
            Screen::SavedSome => {
                let title = area.title(sight.language());
                let content = message(Icon::Check, sight.say(words::SAVED), sight.say(words::THE_REST));
                let action = Some(Action::press(sight.say(words::LEARN)));
                to.view("done", &View { action, ..View::new(Name(title.as_str()), content) });
            }
            _ => area.see_any(to, sight),
        }
    }

    fn arrow(area: &mut Infrared, touch: Touch, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut area.screen {
            Screen::Learned { selected } => *selected = step(*selected, 3, touch),
            Screen::Names { selected, made, taken, .. } => {
                *selected = step(*selected, Infrared::name_rows(made, *taken), touch);
            }
            _ => return area.arrow_any(touch),
        }
        Change::Moved.into()
    }

    fn ok(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        match &area.screen {
            Screen::Learned { .. } => area.ok_learned(),
            Screen::Names { .. } => area.takes_name(around.settings().language),
            Screen::SavedSome => area.reopen(Goal::Rest),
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
        let learned = |to| match &area.keys {
            Keys::Learned(learned) => Some(Work::Save { to, learned: learned.clone() }),
            _ => None,
        };
        match &area.screen {
            Screen::Opening { .. } => Some(Work::Draft { session: area.session }),
            Screen::Names { source, is_ready: false, .. } => {
                let [word, ..] = area.offers(*source, area.names.language());
                Some(Work::Names { word, names: area.names })
            }
            Screen::Writing(Write::New(Source::Learned), name) => learned(To::New(Infrared::new_path(name))),
            Screen::Writing(Write::Learned, _) => learned(To::Path(area.path.clone())),
            Screen::Writing(Write::New(Source::Library { at, number }), name) => {
                let to = Infrared::new_path(name);
                Some(Work::Collect { path: area.path.clone(), name: area.keys.name(*at), number: *number, to })
            }
            _ => None,
        }
    }

    fn finds(area: &mut Infrared, found: Found, language: Language) -> Step {
        match (found, &mut area.screen, &mut area.keys) {
            (Found::Kind(kind), Screen::Opening { .. }, Keys::Learned(learned)) => *learned = Learned::new(kind),
            (Found::For(path), Screen::Opening { .. }, Keys::Learned(learned)) => {
                learned.add();
                area.path = path;
            }
            (Found::Has(name), Screen::Opening { .. }, Keys::Learned(learned)) => learned.is_there(name.as_str()),
            (Found::Kept { name, heard }, Screen::Opening { .. }, Keys::Learned(learned)) => {
                learned.take(name.as_str(), heard);
            }
            (Found::Made(name), Screen::Names { made, .. }, _) => *made = name,
            (Found::Remote(name), ..) => area.is_taken(&name, language),
            (Found::Free(name), ..) => return area.is_free(&name),
            (found, ..) => return area.finds_any(found),
        }
        Change::Stay.into()
    }
}

/// Makes a remote of what worked of a library. It has the screens of [`Saving`], and only the work is another.
pub(crate) struct Collecting;

impl Scenes for Collecting {
    const PART: u8 = 6;

    fn open(_: &mut Infrared, _: At<'_>, _: &Options) -> Option<()> {
        None
    }

    fn ask(area: &mut Infrared, request: &Request<'_>) -> Result<()> {
        Saving::ask(area, request)
    }

    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &See<'_>) {
        Saving::see(area, to, sight);
    }

    fn arrow(area: &mut Infrared, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        Saving::arrow(area, touch, around)
    }

    fn ok(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        Saving::ok(area, around)
    }

    fn types(area: &mut Infrared, touch: Touch, is_ok: bool, around: &Around<'_, '_, Options>) -> Option<Step> {
        Saving::types(area, touch, is_ok, around)
    }

    fn wants(area: &Infrared) -> Option<Work> {
        Saving::wants(area)
    }

    fn finds(area: &mut Infrared, found: Found, language: Language) -> Step {
        Saving::finds(area, found, language)
    }
}
