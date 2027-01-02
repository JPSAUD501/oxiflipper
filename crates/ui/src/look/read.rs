// SPDX-License-Identifier: GPL-3.0-only

//! A written screen as values again, with what has the value of an empty field left as it is. Nothing of it is in the
//! firmware, which only writes screens.

use oxiflipper_protocol::{
    Broken, Value, fields,
    oxi::{Screen, ScreenAction, ScreenContent, ScreenKind, ScreenLines, ScreenRow, ScreenRows, ScreenSays, Text},
};

use super::{LINES, ROWS, SHORT, TEXT};

pub(super) fn screen<R>(bytes: &[u8], with: impl FnOnce(&Screen<'_>) -> R) -> Result<R, Broken> {
    let (mut rows, mut lines) = ([ScreenRow::default(); ROWS], [Text::default(); LINES]);
    let mut screen = Screen::default();
    // Both borrow the places that are made here, so they are put in last.
    let mut content = None;
    for field in fields(bytes) {
        match field? {
            (Screen::REVISION, value) => screen.revision = value.uint32()?,
            (Screen::NAME, value) => screen.name = value.text(SHORT)?,
            (Screen::KIND, value) => screen.kind = one_of(&KINDS, value)?,
            (Screen::SAYS, value) => screen.says = one_of(&SAYS, value)?,
            (Screen::IS_LOCKED, value) => screen.is_locked = flag(value)?,
            (Screen::TITLE, value) => screen.title = Some(text(value)?),
            (number @ (Screen::ROWS | Screen::LINES), value) => content = Some((number, value.bytes(usize::MAX)?)),
            (Screen::OK, value) => screen.ok = Some(action(value)?),
            (Screen::BACK, value) => screen.back = value.text(SHORT)?,
            (Screen::HELD, value) => screen.held = Some(action(value)?),
            _ => return Err(Broken::Value),
        }
    }
    screen.content = match content {
        Some((Screen::ROWS, bytes)) => ScreenContent::Rows(read_rows(bytes, &mut rows)?),
        Some((_, bytes)) => ScreenContent::Lines(read_lines(bytes, &mut lines)?),
        None => ScreenContent::Unknown,
    };
    Ok(with(&screen))
}

const KINDS: [ScreenKind; 11] = [
    ScreenKind::Drawing,
    ScreenKind::List,
    ScreenKind::Menu,
    ScreenKind::Message,
    ScreenKind::Question,
    ScreenKind::Pad,
    ScreenKind::Value,
    ScreenKind::Details,
    ScreenKind::Page,
    ScreenKind::Graph,
    ScreenKind::Keyboard,
];

const SAYS: [ScreenSays; 6] = [
    ScreenSays::Nothing,
    ScreenSays::Working,
    ScreenSays::Listening,
    ScreenSays::Sending,
    ScreenSays::Critical,
    ScreenSays::Asking,
];

/// These are in the order of their numbers.
fn one_of<T: Copy>(all: &[T], value: Value<'_>) -> Result<T, Broken> {
    all.get(value.uint32()? as usize).copied().ok_or(Broken::Value)
}

fn flag(value: Value<'_>) -> Result<bool, Broken> {
    Ok(value.uint32()? != 0)
}

fn read_rows<'r>(bytes: &'r [u8], room: &'r mut [ScreenRow<'r>]) -> Result<ScreenRows<'r>, Broken> {
    let (mut rows, mut filled) = (ScreenRows::default(), 0);
    for field in fields(bytes) {
        match field? {
            (ScreenRows::COUNT, value) => rows.count = value.uint32()?,
            (ScreenRows::FIRST, value) => rows.first = value.uint32()?,
            (ScreenRows::ROWS, value) => {
                *room.get_mut(filled).ok_or(Broken::Value)? = row(value)?;
                filled += 1;
            }
            _ => return Err(Broken::Value),
        }
    }
    Ok(ScreenRows { rows: &room[..filled], ..rows })
}

fn read_lines<'r>(bytes: &'r [u8], room: &'r mut [Text<'r>]) -> Result<ScreenLines<'r>, Broken> {
    let (mut lines, mut filled) = (ScreenLines::default(), 0);
    for field in fields(bytes) {
        match field? {
            (ScreenLines::LINES, value) => {
                *room.get_mut(filled).ok_or(Broken::Value)? = text(value)?;
                filled += 1;
            }
            (ScreenLines::COUNT, value) => lines.count = value.uint32()?,
            (ScreenLines::FIRST, value) => lines.first = value.uint32()?,
            (ScreenLines::BYTES_BEFORE, value) => lines.bytes_before = value.uint32()?,
            (ScreenLines::BYTES_AFTER, value) => lines.bytes_after = value.uint32()?,
            _ => return Err(Broken::Value),
        }
    }
    Ok(ScreenLines { lines: &room[..filled], ..lines })
}

fn row(value: Value<'_>) -> Result<ScreenRow<'_>, Broken> {
    let mut row = ScreenRow::default();
    for field in fields(value.bytes(usize::MAX)?) {
        match field? {
            (ScreenRow::NODE, value) => row.node = value.uint32()?,
            (ScreenRow::TEXT, value) => row.text = Some(text(value)?),
            (ScreenRow::VALUE, value) => row.value = value.text(SHORT)?,
            (ScreenRow::IS_SELECTED, value) => row.is_selected = flag(value)?,
            (ScreenRow::OK, value) => row.ok = Some(action(value)?),
            (ScreenRow::IS_COMING, value) => row.is_coming = flag(value)?,
            _ => return Err(Broken::Value),
        }
    }
    Ok(row)
}

fn text(value: Value<'_>) -> Result<Text<'_>, Broken> {
    let mut text = Text::default();
    for field in fields(value.bytes(usize::MAX)?) {
        match field? {
            (Text::TEXT, value) => text.text = value.text(TEXT)?,
            (Text::IS_FROM_OUTSIDE, value) => text.is_from_outside = flag(value)?,
            _ => return Err(Broken::Value),
        }
    }
    Ok(text)
}

fn action(value: Value<'_>) -> Result<ScreenAction<'_>, Broken> {
    let mut action = ScreenAction::default();
    for field in fields(value.bytes(usize::MAX)?) {
        match field? {
            (ScreenAction::LABEL, value) => action.label = value.text(SHORT)?,
            (ScreenAction::IS_HELD, value) => action.is_held = flag(value)?,
            (ScreenAction::SENDS, value) => action.sends = flag(value)?,
            _ => return Err(Broken::Value),
        }
    }
    Ok(action)
}
