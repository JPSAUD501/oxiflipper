// SPDX-License-Identifier: GPL-3.0-only

//! What is read of the card without running anything: the scripts of a folder, the text of one, and what it can do. The
//! engine is not there meanwhile, so what these have to know of it is in its [`Standing`].

use core::cell::Cell;
use core::ops::{ControlFlow, Range};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text, free_name};
use oxiflipper_ports::{Files, Missed, PlainFiles, Stand};
use oxiflipper_storage::{Error, File, Place};
use oxiflipper_ui::Ending;

use crate::engine::{BACK, Halt, Long, Says, Standing, on_card, part, tell_part};
use crate::names::{uses, uses_of};
use crate::work::{Checked, Found, Listed, ROOM, Run, Short, Sort, Uses, Way, Work};
use crate::{Of, PROGRAMS, TYPES, is};

/// What these works ask of the device.
pub struct Ports<'p> {
    pub files: Files<'p>,
    /// Where the work stands, and what tells it to stop.
    pub here: Stand<'p>,
    pub standing: &'p mut Standing,
}

/// Does a work that [looks](Work::looks).
pub fn look(work: &Work, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Ending {
    let Ports { mut files, here, standing } = ports;
    let (files, says) = (files.at(here), Says { tell, here });
    does(work, files, standing, says).map_or_else(Ending::from, |()| Ending::Done)
}

fn does(work: &Work, files: PlainFiles<'_>, standing: &mut Standing, says: Says<'_>) -> Result<(), Halt> {
    match work {
        Work::List { folder, last } => {
            let mut first = None;
            if let Some(paused) = standing.paused.as_ref().filter(|_| folder.as_str().is_empty()) {
                first = Some((paused.path.clone(), true));
            } else if !last.as_str().is_empty() {
                first = files.find(on_card(last.as_str())?)?.map(|_| (Line::of(last.as_str()), false));
            }
            if let Some((path, is_paused)) = &first {
                says.fact(Found::First { path: path.clone(), is_paused: *is_paused })?;
            }
            list(files, folder, first.as_ref().map_or("", |first| first.0.as_str()), says)
        }
        Work::Read { path, from } => {
            if let Some(paused) = standing.paused.clone() {
                return Ok(says.is_paused(paused)?);
            }
            let mut file = files.open(on_card(path.as_str())?)?;
            if *from == 0 {
                says.fact(Found::Script(uses(files, &mut file)?.and(standing.learned_of(path))))?;
            }
            read(files, &mut file, *from, says)
        }
        Work::Find { path, line } => {
            let mut file = files.open(on_card(path.as_str())?)?;
            let at = line_at(files, &mut file, *line)?;
            says.fact(Found::LineAt(at))?;
            read(files, &mut file, at.saturating_sub(ROOM as u32 / 2), says)
        }
        Work::Copy { path } => Ok(says.fact(Found::Copied(copy(files, path.as_str())?))?),
        Work::Paths { folder, from } => {
            let mut listed = paths(files, folder.as_str(), *from)?;
            let paused = standing.paused.as_ref().and_then(|paused| Text::whole(paused.path.as_str()));
            listed.paused = paused.unwrap_or_default();
            Ok(says.fact(Found::Listed(listed))?)
        }
        Work::Check { path } => {
            let uses = uses(files, &mut files.open(on_card(path.as_str())?)?)?;
            let Some(paused) = &standing.paused else {
                standing.checks = Some(uses);
                return Ok(());
            };
            let is_paused = paused.path == *path;
            let checked = Checked { uses, is_paused, is_read: false, line: 0, about: Short::default() };
            Ok(says.fact(Found::Checked(checked))?)
        }
        Work::Run(Run { path, .. }) => {
            if standing.paused.is_none() {
                // The engine says what is wrong with a file that cannot be read.
                let uses =
                    on_card(path.as_str()).map_err(Halt::from).and_then(|path| uses(files, &mut files.open(path)?));
                standing.has(uses.unwrap_or_default().and(standing.learned_of(path)));
            }
            Ok(())
        }
        Work::Try { line, .. } => {
            if standing.paused.is_none() {
                // Nobody knows what the next lines do.
                standing.uses = uses_of(line.as_str(), Uses::MOST);
            }
            Ok(())
        }
        // Only the engine does these.
        Work::Printed { .. } | Work::End => Ok(()),
    }
}

/// The scripts of a folder, inside of the two that have scripts, but for the one that is over the others.
fn list(files: PlainFiles<'_>, folder: &Way, first: &str, says: Says<'_>) -> Result<(), Halt> {
    for (kind, sort) in [(TYPES, Sort::Types), (PROGRAMS, Sort::Program)] {
        let root = kind.0;
        let path = match folder.as_str() {
            "" => Line::of(root),
            folder => Line::from_format(format_args!("{root}/{folder}")),
        };
        let mut from = Some(Place::default());
        while let Some(place) = from {
            // The card is free again before anything is told.
            let mut one = None;
            let list = files.list(on_card(path.as_str())?, place, &mut |listed| {
                if one.is_some() {
                    return ControlFlow::Break(());
                }
                if is_shown(&listed, kind) {
                    one = Some((Line::of(listed.name), if listed.info.is_folder { Sort::Folder } else { sort }));
                }
                ControlFlow::Continue(())
            });
            from = match list {
                Ok(next) => next,
                Err(Missed::Card(Error::NotFound)) => None,
                Err(missed) => return Err(missed.into()),
            };
            let Some((name, sort)) = one else { continue };
            let is_first = first.strip_prefix(path.as_str()).and_then(|rest| rest.strip_prefix('/'));
            if is_first != Some(name.as_str()) {
                says.fact(Found::Entry { name, sort })?;
            }
        }
    }
    Ok(())
}

/// A part of a file, with the places that its bytes have there.
struct Piece {
    bytes: [u8; ROOM + BACK],
    count: usize,
    from: usize,
}

impl Long for Piece {
    fn range(&self) -> Range<usize> {
        self.from..self.from + self.count
    }

    fn byte(&self, at: usize) -> u8 {
        self.bytes[at - self.from]
    }
}

/// The text of a file around this place.
fn read(files: PlainFiles<'_>, file: &mut File, look: u32, says: Says<'_>) -> Result<(), Halt> {
    let whole = file.size() as usize;
    let look = (look as usize).min(whole.saturating_sub(ROOM / 2));
    let mut piece = Piece { bytes: [0; _], count: 0, from: look.saturating_sub(BACK) };
    piece.count = files.read(file, piece.from as u64, &mut piece.bytes)?;
    let mut range = part(&piece, look as u32);
    // The first line at hand began before that.
    if piece.from > 0 && range.start == piece.from {
        let end = look.clamp(range.start, range.end);
        let letter = || (range.start..end).find(|at| piece.is_between(*at)).unwrap_or(range.start);
        range.start = piece.line(range.start..end).unwrap_or_else(letter);
    }
    Ok(tell_part(says, &piece, range, whole)?)
}

/// Where a line begins. The first one is number 1.
fn line_at(files: PlainFiles<'_>, file: &mut File, line: u32) -> Result<u32, Halt> {
    let (mut at, mut left) = (0, line.saturating_sub(1));
    let mut bytes = [0; 256];
    while left > 0 {
        let count = files.read(file, at, &mut bytes)?;
        if count == 0 {
            break;
        }
        for byte in &bytes[..count] {
            at += 1;
            left -= u32::from(*byte == b'\n');
            if left == 0 {
                break;
            }
        }
    }
    Ok(at as u32)
}

/// Makes another file beside a script, with the same in it and the next name that is free.
fn copy(files: PlainFiles<'_>, path: &str) -> Result<Line, Halt> {
    let (folder, name) = path.rsplit_once('/').ok_or(Error::BadName)?;
    for number in 1_u32..1000 {
        let left = Cell::new(number);
        // The ones that were looked at are there.
        let to = free_name(name, |_| left.replace(left.get().saturating_sub(1)) > 0).ok_or(Error::BadName)?;
        let to = Line::from_format(format_args!("{folder}/{}", to.as_str()));
        if files.find(on_card(to.as_str())?)?.is_some() {
            continue;
        }
        let mut file = files.open(on_card(path)?)?;
        let size = file.size();
        files.save(on_card(to.as_str())?, &mut |saving| saving.copy(&mut file, 0..size))?;
        return Ok(to);
    }
    Err(Error::Exists.into())
}

/// The scripts of a folder as a program gets them: their paths, one to a line, as many as there is room for. The folders
/// that are in it end with a slash. `from` is how many it had before.
fn paths(files: PlainFiles<'_>, folder: &str, from: u32) -> Result<Listed, Halt> {
    let mut listed = Listed::default();
    let mut seen = 0;
    for (kind, _) in [(TYPES, Sort::Types), (PROGRAMS, Sort::Program)] {
        let path = match folder {
            "" => Line::of(kind.0),
            folder => Line::from_format(format_args!("{}/{folder}", kind.0)),
        };
        let mut place = Some(Place::default());
        while let Some(from_here) = place {
            let list = files.list(on_card(path.as_str())?, from_here, &mut |one| {
                if listed.next > 0 {
                    return ControlFlow::Break(());
                }
                if is_shown(&one, kind) {
                    seen += 1;
                    if seen > from && !listed.push(path.as_str(), one.name, one.info.is_folder) {
                        listed.next = seen - 1;
                        return ControlFlow::Break(());
                    }
                }
                ControlFlow::Continue(())
            });
            place = match list {
                Ok(next) if listed.next == 0 => next,
                Ok(_) | Err(Missed::Card(Error::NotFound)) => None,
                Err(missed) => return Err(missed.into()),
            };
        }
    }
    Ok(listed)
}

/// Whether something in a folder is a script, or a folder that can have some.
fn is_shown(one: &oxiflipper_ports::Listed<'_>, kind: Of) -> bool {
    let is_ours = if one.info.is_folder { one.name != "assets" } else { is(one.name, kind) };
    is_ours && !one.info.is_hidden && !one.is_cut && !one.name.starts_with('.')
}
