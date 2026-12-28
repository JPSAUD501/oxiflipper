// SPDX-License-Identifier: GPL-3.0-only

//! The part that only a program opens: what is in a file, a new button in it, and a change of one. A person does the same
//! on other screens, so nobody goes from here to another part.

use oxiflipper_design::{Line, Touch};
use oxiflipper_protocol::oxi::{InfraredEdit, InfraredEditChange, InfraredSave, ProblemCode, Request};
use oxiflipper_ui::{Around, At, Language, Shown, Step, Wrong};

use crate::{
    Found, Infrared, Options, REMOTE,
    ask::{FIELDS, NEW_FIELDS, POSSIBLE, Result, Said, button, name},
    keys::Keys,
    part::Scenes,
    screen::{Asked, Screen},
    show::See,
    work::{Edit, Which, Work},
};

pub(crate) struct Agent;

impl Scenes for Agent {
    const PART: u8 = 5;

    fn open(_: &mut Infrared, _: At<'_>, _: &Options) -> Option<()> {
        None
    }

    fn ask(area: &mut Infrared, request: &Request<'_>) -> Result<()> {
        let (path, asked, edit) = match request {
            Request::InfraredFacts(asked) => {
                let name = button(asked.button)?;
                (asked.path, Asked::List { name, from: asked.from }, None)
            }
            Request::InfraredSave(asked) if !asked.path.ends_with(REMOTE) => return Err(Wrong::value("path")),
            Request::InfraredSave(asked) => (asked.path, Asked::Edit(0), Some(insert(asked)?)),
            Request::InfraredEdit(asked) => (asked.path, Asked::Edit(asked.revision), Some(edit(asked)?)),
            _ => return Err(ProblemCode::Unsupported.into()),
        };
        if let Some(edit) = edit {
            area.keys = Keys::Asked(edit);
        }
        area.is_asked(path, Screen::Asked(asked))
    }

    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &See<'_>) {
        area.see_any(to, sight);
    }

    fn arrow(area: &mut Infrared, touch: Touch, _: &mut Around<'_, '_, Options>) -> Step {
        area.arrow_any(touch)
    }

    fn ok(area: &mut Infrared, _: &mut Around<'_, '_, Options>) -> Step {
        area.ok_any()
    }

    fn wants(area: &Infrared) -> Option<Work> {
        let path = || area.path.clone();
        match &area.screen {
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
        area.finds_any(found)
    }
}

fn edit(asked: &InfraredEdit<'_>) -> Result<Edit> {
    let InfraredEdit { new_protocol: protocol, new_address: address, new_command: command, .. } = *asked;
    let InfraredEdit { new_timings: timings, new_timings_file: file, carrier, duty, .. } = *asked;
    if asked.button.is_empty() && asked.change != InfraredEditChange::Recognize {
        return Err(Wrong::value("button"));
    }
    let which = Which::Named(button(asked.button)?);
    Ok(match asked.change {
        InfraredEditChange::Nothing => return Err(Wrong::value("change")),
        InfraredEditChange::Rename => Edit::Rename { which, name: Line::of(name(asked.name, "name")?) },
        InfraredEditChange::Move => {
            Edit::Move { which, to: asked.position.checked_sub(1).ok_or(Wrong::value("position"))? as usize }
        }
        InfraredEditChange::Delete => Edit::Delete { which },
        InfraredEditChange::Carrier if POSSIBLE.contains(&carrier) => Edit::Carrier { which, frequency: carrier },
        InfraredEditChange::Carrier => return Err(Wrong::value("carrier")),
        InfraredEditChange::Replace => Edit::Replace {
            which,
            signal: Said { protocol, address, command, timings, file, carrier, duty, fields: NEW_FIELDS }.signal()?,
        },
        InfraredEditChange::Recognize => Edit::Recognize { which: (!asked.button.is_empty()).then_some(which) },
    })
}

fn insert(asked: &InfraredSave<'_>) -> Result<Edit> {
    let InfraredSave { protocol, address, command, timings, timings_file: file, .. } = *asked;
    let InfraredSave { carrier, duty, is_numbered, .. } = *asked;
    Ok(Edit::Insert {
        name: Line::of(name(asked.button, "button")?),
        is_numbered,
        signal: Said { protocol, address, command, timings, file, carrier, duty, fields: FIELDS }.signal()?,
        at: asked.position.checked_sub(1).map_or(usize::MAX, |at| at as usize),
    })
}
