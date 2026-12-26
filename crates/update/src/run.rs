// SPDX-License-Identifier: GPL-3.0-only

use core::{ops::ControlFlow, pin::pin, str};

use oxiflipper_rescue::{
    DESCRIPTION, Digits, Flash, Journal, PACKAGES, POINTER, Page, Path, Program, SPARE, State, Text, finish, on_card,
};
use oxiflipper_storage::{Blocks, Error, Place, Storage};

use crate::{
    BACKUP, Checked, Device, Install, Part, Problem, Reason, Step, Way, Workspace, check, check_files, put_files,
    save_settings,
    settings::{append, remove},
    write,
};

/// How an update ended, for a device that starts again now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// Our firmware is there, and is on trial until it says that it works. When its files could not be put in, it is
    /// there all the same.
    Ours(Option<Problem>),
    /// Another firmware is there. It brings back the settings and puts in its files by itself, when it is told that it
    /// comes after an update.
    Other,
}

/// Where the end of the last update is, for the firmware to tell it.
pub const LAST: &str = "update/.last";

/// Installs the package that waits, or goes on with the one that was cut.
///
/// `myself` is this program as it was loaded. A copy of it stays on the card, because the package of another firmware
/// has none, and only this one knows how to go on.
///
/// When this gives a problem, [`State::Writing`] in the journal says whether the firmware of before is gone.
#[inline(never)]
pub fn run<B: Blocks, F: Flash>(
    files: &mut Storage<B>,
    flash: &mut F,
    device: &Device,
    myself: &[u8],
    work: &mut Workspace,
    tell: &mut dyn FnMut(Step, u8),
) -> Result<End, Problem> {
    let mut journal = Journal::read(flash);
    let (mut package, mut thrown) = (None, 0);
    let mut end = finish(files.mount())
        .map_err(|error| Step::Package.problem(Reason::reading(error)))
        .and_then(|_| install(files, flash, &mut journal, device, myself, work, &mut package, &mut thrown, tell));
    let mut without_files = None;
    if let (Err(problem), State::Files(path)) = (end, *journal.state()) {
        // Only the files are missing. A card that is gone can come back, and then this goes on. One that is there would
        // fail at every start.
        without_files = finish(files.mount()).is_ok().then_some(path);
        end = Ok(End::Ours(Some(problem)));
    }
    // The update does not fail because nobody can be told how it went.
    // One that cannot be read has no name, and is still the one that was asked for.
    let asked = if package.is_none() { pointer(files) } else { None };
    let asked = asked.as_ref().and_then(|path| path.rfind('/').map(|end| &path[..=end])).unwrap_or_default();
    let (name, folder) =
        package.as_ref().map_or(("", asked), |checked: &Checked| (&*checked.package.info, &*checked.folder));
    if end != Ok(End::Ours(None)) {
        _ = remember(files, name, folder, &end, thrown);
    }
    if let Some(path) = without_files {
        _ = finish(remove(files, POINTER));
        _ = journal.note(flash, State::Trying(path));
    }
    _ = finish(files.unmount());
    end
}

#[allow(clippy::too_many_arguments, reason = "it is one function of `run`, apart so that every way out is remembered")]
fn install<B: Blocks, F: Flash>(
    files: &mut Storage<B>,
    flash: &mut F,
    journal: &mut Journal,
    device: &Device,
    myself: &[u8],
    work: &mut Workspace,
    package: &mut Option<Checked>,
    thrown: &mut u32,
    tell: &mut dyn FnMut(Step, u8),
) -> Result<End, Problem> {
    tell(Step::Package, 0);
    let path = choose(files, journal.state(), device, work, package)?;
    let Some(checked) = &*package else { return Err(Step::Package.problem(Reason::NotWhole)) };
    let is_resident_there = Program::is_resident_there(flash);
    let way = match (checked.image, checked.is_ours, is_resident_there) {
        (None, _, true) | (Some(_), true, true) => Way::Stay,
        (Some(_), true, false) => Way::Arrive,
        (Some(_), false, true) => Way::Leave,
        (Some(_), false, false) if is_start_gone(flash) => Way::Finish,
        // Only another firmware could have started this, for a package that has nothing of ours.
        (None, _, false) | (Some(_), false, false) => return Err(Step::Package.problem(Reason::NotWhole)),
    };

    // Until the first note in the journal, all of this is only on the card.
    let is_whole = !matches!(journal.state(), State::Files(there) if *there == path);
    if is_whole {
        tell(Step::Save, 0);
        let saving = |reason| Step::Save.problem(reason).with(Part::Backup);
        if checked.is_ours && !matches!(journal.state(), State::Writing(_)) {
            let free = finish(files.space()).map_err(|error| saving(Reason::reading(error)))?.free;
            if let Some(missing) = checked.room.checked_sub(free).filter(|missing| *missing > 0) {
                return Err(saving(Reason::NoRoom(missing.div_ceil(1024) as u32)));
            }
        }
        leave_a_copy(files, myself, work.desk().input).map_err(saving)?;
        save(files, &checked.path(BACKUP).map_err(saving)?, work.desk().input).map_err(saving)?;
        if !checked.is_ours {
            let pointer = Path::of(&["/ext/", &path]).ok_or(saving(Reason::CardWrite))?;
            store(files, POINTER, pointer.as_bytes()).map_err(saving)?;
        }
        if let Some(image) = &checked.image {
            let order = Install::new(way, path, image.end());
            write(files, checked, flash, journal, order, work.desk().page, tell)?;
        }
    }
    if !checked.is_ours {
        return Ok(End::Other);
    }

    if !checked.package.resources.is_empty() {
        if checked.image.is_none() && is_whole {
            note(journal, flash, State::Files(path))?;
        }
        let archive = checked.path(&checked.package.resources).map_err(|reason| Step::Files.problem(reason))?;
        *thrown = put(files, &archive, work, tell)?;
    }
    // All that is written on the card comes before the last note. After that the new firmware starts, also when the power
    // goes now, and it has to find how it came.
    _ = remember(files, &checked.package.info, &checked.folder, &Ok(End::Ours(None)), *thrown);
    _ = finish(remove(files, POINTER));
    // A package with files alone leaves the firmware as it was, which said long ago that it works.
    note(journal, flash, if checked.image.is_some() { State::Trying(path) } else { State::Settled })?;
    Ok(End::Ours(None))
}

fn note(journal: &mut Journal, flash: &mut impl Flash, state: State) -> Result<(), Problem> {
    journal.note(flash, state).map_err(|_| Step::Write.problem(Reason::NotWritten).at(100))
}

fn is_start_gone(flash: &mut impl Flash) -> bool {
    let mut first = [0; 4];
    flash.read(Page::FIRST, 0, &mut first).is_err() || first == [0xff; 4]
}

/// Which package this is about, after all of it was read.
fn choose<B: Blocks>(
    files: &mut Storage<B>,
    state: &State,
    device: &Device,
    work: &mut Workspace,
    package: &mut Option<Checked>,
) -> Result<Path, Problem> {
    let mut look = |files: &mut Storage<B>, path: &str| look(files, path, device, work, package);
    let nothing = Step::Package.problem(Reason::NotWhole).with(Part::Description);
    let is_gone = matches!(state, State::Writing(_));
    let mut problem = None;
    if let State::Writing(path) | State::Files(path) = state {
        match look(files, path) {
            Ok(_) => return Ok(*path),
            // Only the files are missing, and nobody asked for those of another package.
            Err(problem) if !is_gone => return Err(problem),
            Err(other) => problem = Some(other),
        }
    }
    if let Some(path) = pointer(files) {
        match look(files, &path) {
            Ok(_) => return Ok(path),
            // The person asked for this one, and gets to know what is wrong with it. Any other is only for a device
            // that has nothing to start.
            Err(problem) if !is_gone => return Err(problem),
            Err(other) => problem = problem.or(Some(other)),
        }
    }
    // What was tried and did not work comes last.
    let tried = if let State::Trying(path) = state { Some(path) } else { None };
    let mut next = Some(Place::START);
    while let Some(place) = next {
        let mut entry = None;
        let mut each = |found: oxiflipper_storage::Entry<'_>| {
            if entry.is_some() {
                return ControlFlow::Break(());
            }
            let mut text = [0; 255];
            let name = found.name.text(&mut text).filter(|_| found.info.is_folder);
            entry = Some(name.and_then(|name| Path::of(&[PACKAGES, "/", name, "/", DESCRIPTION])));
            ControlFlow::Continue(())
        };
        next = match finish(files.list(PACKAGES, place, &mut each)) {
            Ok(next) => next,
            Err(Error::NotFound | Error::NotAFolder) => None,
            Err(error) => return Err(Step::Package.problem(Reason::reading(error))),
        };
        if let Some(path) = entry.flatten()
            && tried != Some(&path)
            && look(files, &path) == Ok(true)
        {
            return Ok(path);
        }
    }
    match tried {
        Some(path) => look(files, path).map(|_| *path),
        None => Err(problem.unwrap_or(nothing)),
    }
}

// These three are apart so that what each needs is only on the stack while it runs, and once: `finish` would move it.

#[inline(never)]
fn put<B: Blocks>(
    files: &mut Storage<B>,
    archive: &str,
    work: &mut Workspace,
    tell: &mut dyn FnMut(Step, u8),
) -> Result<u32, Problem> {
    finish(pin!(put_files(files, archive, work, tell)))
}

#[inline(never)]
fn save<B: Blocks>(files: &mut Storage<B>, to: &str, room: &mut [u8]) -> Result<u64, Reason> {
    finish(pin!(save_settings(files, to, |_| false, room)))
}

/// Whether the package has a firmware of ours.
#[inline(never)]
fn look<B: Blocks>(
    files: &mut Storage<B>,
    path: &str,
    device: &Device,
    work: &mut Workspace,
    package: &mut Option<Checked>,
) -> Result<bool, Problem> {
    *package = None;
    let checked = package.insert(finish(pin!(check(files, path, device, &mut work.desk())))?);
    finish(pin!(check_files(files, checked, work)))?;
    Ok(checked.is_ours && checked.image.is_some())
}

/// The package that waits, by the file that every firmware leaves for its updater.
fn pointer<B: Blocks>(files: &mut Storage<B>) -> Option<Path> {
    let mut text = [0; 256];
    let mut file = finish(files.open(POINTER)).ok()?;
    let count = finish(files.read(&mut file, 0, &mut text)).ok()?;
    Path::of(&[on_card(str::from_utf8(&text[..count]).ok()?.trim_end())?])
}

fn leave_a_copy<B: Blocks>(files: &mut Storage<B>, myself: &[u8], room: &mut [u8]) -> Result<(), Reason> {
    if let Ok(mut file) = finish(files.open(SPARE))
        && file.size() == myself.len() as u64
    {
        let mut is_same = true;
        for (at, part) in myself.chunks(room.len()).enumerate() {
            let from = (at * room.len()) as u64;
            let count = finish(files.read(&mut file, from, room)).map_err(Reason::reading)?;
            is_same &= room[..count] == *part;
        }
        if is_same {
            return Ok(());
        }
    }
    match finish(files.make_folder(PACKAGES)) {
        Ok(()) | Err(Error::Exists) => {}
        Err(error) => return Err(Reason::writing(error)),
    }
    store(files, SPARE, myself)
}

/// Writes a file, which is the old one or the new one if this is cut.
fn store<B: Blocks>(files: &mut Storage<B>, path: &str, bytes: &[u8]) -> Result<(), Reason> {
    let new = Path::of(&[path, ".new"]).ok_or(Reason::CardWrite)?;
    finish(remove(files, &new))?;
    let mut file = finish(files.create(&new)).map_err(Reason::writing)?;
    finish(append(files, &mut file, &mut 0, bytes))?;
    finish(files.replace(&new, path)).map_err(Reason::writing)
}

#[inline(never)]
fn remember<B: Blocks>(
    files: &mut Storage<B>,
    name: &str,
    folder: &str,
    end: &Result<End, Problem>,
    thrown: u32,
) -> Result<(), Reason> {
    let (result, problem) = match end {
        Ok(End::Ours(None)) => ("done", None),
        Ok(End::Ours(Some(problem))) => ("without files", Some(problem)),
        Ok(End::Other) => ("another firmware", None),
        Err(problem) => ("failed", Some(problem)),
    };
    let (step, percent) = problem.map_or((0, 0), Problem::code);
    let mut text = Text::<1024>::EMPTY;
    let mut write = || {
        text.field("Filetype", &["Oxiflipper last update"])?;
        text.field("Version", &["1"])?;
        text.field("Package", &[name])?;
        text.field("Folder", &[folder])?;
        text.field("Result", &[result])?;
        text.field("Step", &[problem.map_or("", |problem| problem.step.name())])?;
        text.field("Reason", &[problem.map_or("", |problem| problem.reason.name())])?;
        text.field("File", &[problem.and_then(|problem| problem.part).map_or("", Part::name)])?;
        text.field("Stage", &[&Digits::of(step.into())])?;
        text.field("Percent", &[&Digits::of(percent.into())])?;
        // How many files that the person had changed are in the trash now.
        text.field("In the trash", &[&Digits::of(thrown)])
    };
    write().ok_or(Reason::CardWrite)?;
    store(files, LAST, text.as_bytes())
}
