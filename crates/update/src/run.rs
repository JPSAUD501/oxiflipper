// SPDX-License-Identifier: GPL-3.0-only

use core::{ops::ControlFlow, pin::pin, str};

use oxiflipper_rescue::{
    DESCRIPTION, Digits, Flash, Journal, PACKAGES, POINTER, Page, Path, Program, SPARE, State, Text, finish, on_card,
};
use oxiflipper_storage::{Blocks, Error, File, Info, Place, Storage, split_path};

use crate::{
    BACKUP, Checked, Device, Files, Install, Part, Problem, Reason, Step, Way, Workspace, check, check_files,
    progress::{Teller, percent},
    put_files, save_settings,
    settings::{SETTINGS, append, remove},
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

/// It is there until the person was told of that end. The firmware takes it away.
pub const UNTOLD: &str = "update/.untold";

/// Pictures to go through at the next start, once. It is where every firmware for the Flipper has them, which calls the
/// folder "/int".
pub const PICTURES: &str = ".int/.slideshow";

/// The pictures for a device that comes from another firmware, when a package has some.
const FIRST_PICTURES: &str = "firstboot.bin";

/// Installs the package that waits, or goes on with the one that was cut.
///
/// `myself` is this program as it was loaded. A copy of it stays on the card, because the package of another firmware
/// has none, and only this one knows how to go on.
///
/// `folder` is for a firmware from before there was a file that names the package: it left the number that the package has
/// among what is in the folder for them.
///
/// `tell` gets the step that begins, and how much of the whole update is done, in percent. It is called between two things
/// that are done, so nothing waits for it but the next one.
///
/// When this gives a problem, [`has_firmware`] says whether there is a firmware to go back to.
#[inline(never)]
pub fn run<B: Blocks, F: Flash>(
    files: &mut Storage<B>,
    flash: &mut F,
    device: &Device,
    folder: Option<u32>,
    myself: &[u8],
    work: &mut Workspace,
    tell: &mut dyn FnMut(Step, u8),
) -> Result<End, Problem> {
    let mut tell = Teller::new(tell);
    let mut journal = Journal::read(flash);
    let (mut package, mut thrown) = (None, 0);
    let mut end = finish(files.mount()).map_err(|error| Step::Package.problem(Reason::reading(error))).and_then(|_| {
        install(files, flash, &mut journal, device, folder, myself, work, &mut package, &mut thrown, &mut tell)
    });
    let mut without_files = None;
    if let (Err(problem), State::Files(path)) = (end, *journal.state()) {
        // Only the files are missing. A card that is gone can come back, and then this goes on. One that is there would
        // fail at every start, also when it is what cannot be read: the resident part, which starts this, is content
        // with less of a card.
        without_files = (!matches!(finish(files.mount()), Err(Error::Gone))).then_some(path);
        end = Ok(End::Ours(Some(problem)));
    }
    // The update does not fail because nobody can be told how it went.
    // One that cannot be read has no name, and is still the one that was asked for.
    let asked = if package.is_none() { named(files, folder).ok().flatten() } else { None };
    let folder_of = |path: &Path| split_path(path).map_or(0, |(folder, _)| folder.len() + 1);
    let asked = asked.as_ref().and_then(|path| path.get(..folder_of(path))).unwrap_or_default();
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

/// Whether there is a firmware that can start, ours or another one.
pub fn has_firmware(flash: &mut impl Flash) -> bool {
    let first = if Program::is_resident_there(flash) { Page::new(Page::FIRMWARE) } else { Some(Page::FIRST) };
    !matches!(Journal::read(flash).state(), State::Writing(_)) && first.is_some_and(|page| page.has_program(flash))
}

#[allow(clippy::too_many_arguments, reason = "it is one function of `run`, apart so that every way out is remembered")]
fn install<B: Blocks, F: Flash>(
    files: &mut Storage<B>,
    flash: &mut F,
    journal: &mut Journal,
    device: &Device,
    folder: Option<u32>,
    myself: &[u8],
    work: &mut Workspace,
    package: &mut Option<Checked>,
    thrown: &mut u32,
    tell: &mut Teller<'_>,
) -> Result<End, Problem> {
    tell.say(Step::Package, 0);
    let is_gone = !has_firmware(flash);
    let path = choose(files, journal.state(), is_gone, device, folder, work, package, tell)?;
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
    tell.weigh(checked, !is_whole);
    if is_whole {
        tell.say(Step::Save, 0);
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
            write(files, checked, flash, journal, order, work.desk().page, &mut |step, percent| {
                tell.say(step, percent)
            })?;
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
        *thrown = put(files, &archive, checked.room, work, &mut |step, percent| tell.say(step, percent))?;
    }
    // Nobody is without the update because it has no pictures to show.
    _ = bring_pictures(files, checked, way, work.desk().input);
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

/// Which package this is about, after all of it was read. When there `is_gone` no firmware is left to go back to.
#[allow(
    clippy::too_many_arguments,
    reason = "it is one function of `install`, apart so that its stack is free after it"
)]
fn choose<B: Blocks>(
    files: &mut Storage<B>,
    state: &State,
    is_gone: bool,
    device: &Device,
    folder: Option<u32>,
    work: &mut Workspace,
    package: &mut Option<Checked>,
    tell: &mut Teller<'_>,
) -> Result<Path, Problem> {
    let nothing = Step::Package.problem(Reason::NotWhole).with(Part::Description);
    let mut look = |files: &mut Storage<B>, path: &str| {
        let is_ours = look(files, path, device, work, package, tell)?;
        // Files alone do not make a firmware whole that was half written.
        if is_gone && package.as_ref().is_some_and(|checked| checked.image.is_none()) {
            return Err(nothing);
        }
        Ok(is_ours)
    };
    let begun = if let State::Writing(path) | State::Files(path) = state { Some(path) } else { None };
    let named = named(files, folder);
    let asked = named.as_ref().ok().and_then(Option::as_ref).filter(|asked| begun != Some(*asked));
    // With a whole firmware, what the person asked for since then goes before the files that it still misses.
    let order = if let State::Files(_) = state { [asked, begun] } else { [begun, asked] };
    let mut problem = None;
    for path in order.into_iter().flatten() {
        match look(files, path) {
            Ok(_) => return Ok(*path),
            Err(other) => problem = problem.or(Some(other)),
        }
    }
    // The person gets to know what is wrong with it, or that nobody can tell which it was. Any other package is only for a
    // device that has nothing to start.
    problem = problem.or(named.as_ref().err().copied());
    if let Some(problem) = problem.filter(|_| !is_gone) {
        return Err(problem);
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
    room: u64,
    work: &mut Workspace,
    tell: &mut dyn FnMut(Step, u8),
) -> Result<u32, Problem> {
    finish(pin!(put_files(files, archive, room, work, tell)))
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
    tell: &mut Teller<'_>,
) -> Result<bool, Problem> {
    *package = None;
    let total = size(files, path);
    let mut files = Counted { files, read: 0, total, tell };
    let checked = package.insert(finish(pin!(check(&mut files, path, device, &mut work.desk())))?);
    finish(pin!(check_files(&mut files, checked, work)))?;
    Ok(checked.is_ours && checked.image.is_some())
}

/// About how much is read to check a package: all that is in its folder, and the largest file once more, because the
/// firmware is read for its sum and then for what each page gets.
#[inline(never)]
fn size<B: Blocks>(files: &mut Storage<B>, path: &str) -> u64 {
    let (folder, _) = split_path(path).unwrap_or_default();
    let (mut all, mut largest, mut next) = (0, 0, Some(Place::START));
    while let Some(place) = next {
        let mut each = |found: oxiflipper_storage::Entry<'_>| {
            all += found.info.size;
            largest = found.info.size.max(largest);
            ControlFlow::Continue(())
        };
        next = finish(files.list(folder, place, &mut each)).unwrap_or(None);
    }
    all + largest
}

/// The card, while a package is checked. It tells how much of it was read.
struct Counted<'c, 't, B> {
    files: &'c mut Storage<B>,
    read: u64,
    total: u64,
    tell: &'c mut Teller<'t>,
}

impl<B: Blocks> Files for Counted<'_, '_, B> {
    async fn open(&mut self, path: &str) -> Result<File, Error> {
        self.files.open(path).await
    }

    async fn create(&mut self, path: &str) -> Result<File, Error> {
        self.files.create(path).await
    }

    async fn stat(&mut self, path: &str) -> Result<Info, Error> {
        self.files.stat(path).await
    }

    async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let count = self.files.read(file, at, into).await?;
        self.read += count as u64;
        self.tell.say(Step::Check, percent(self.read, self.total));
        Ok(count)
    }

    async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.files.write(file, at, bytes).await
    }

    async fn list(
        &mut self,
        folder: &str,
        from: Place,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        Files::list(self.files, folder, from, each).await
    }

    async fn make_folder(&mut self, path: &str) -> Result<(), Error> {
        self.files.make_folder(path).await
    }

    async fn delete(&mut self, path: &str) -> Result<(), Error> {
        self.files.delete(path).await
    }

    async fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.files.rename(from, to).await
    }

    async fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.files.replace(from, to).await
    }
}

/// The package that a firmware asked for, or none when nothing on the card says that there is one. A file that is there
/// and does not name any is a problem.
fn named<B: Blocks>(files: &mut Storage<B>, folder: Option<u32>) -> Result<Option<Path>, Problem> {
    let failed = |reason| Step::Package.problem(reason).with(Part::Pointer);
    let mut text = [0; 256];
    let mut file = match finish(files.open(POINTER)) {
        Ok(file) => file,
        Err(Error::NotFound) => return folder.map(|number| numbered(files, number)).transpose(),
        Err(error) => return Err(failed(Reason::reading(error))),
    };
    let count = finish(files.read(&mut file, 0, &mut text)).map_err(|error| failed(Reason::reading(error)))?;
    // One that fills all of the room can be longer than it.
    let name = str::from_utf8(&text[..count]).ok().filter(|_| count < text.len());
    let path = name.and_then(|name| Path::of(&[on_card(name.trim_ascii_end())?]));
    path.filter(|path| !path.is_empty()).map(Some).ok_or(failed(Reason::NotWhole))
}

/// The package with this number, as old firmwares count: the first thing in the folder is 1, whatever it is, and 0 is the
/// folder itself (**Read** in `lib/update_util/update_operation.c`).
fn numbered<B: Blocks>(files: &mut Storage<B>, number: u32) -> Result<Path, Problem> {
    let failed = |reason| Step::Package.problem(reason).with(Part::Description);
    let (mut path, mut left) = (None, number);
    if number == 0 {
        path = Path::of(&[PACKAGES, "/", DESCRIPTION]);
    }
    let mut next = Some(Place::START);
    while let Some(place) = next.filter(|_| left > 0) {
        let mut each = |found: oxiflipper_storage::Entry<'_>| {
            left -= 1;
            if left > 0 {
                return ControlFlow::Continue(());
            }
            let mut text = [0; 255];
            path = found.name.text(&mut text).and_then(|name| Path::of(&[PACKAGES, "/", name, "/", DESCRIPTION]));
            ControlFlow::Break(())
        };
        next = finish(files.list(PACKAGES, place, &mut each)).map_err(|error| failed(Reason::reading(error)))?;
    }
    path.ok_or(failed(Reason::NotWhole))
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

/// Puts the pictures of the package where the first start looks for them. Those that are there are of another version.
#[inline(never)]
fn bring_pictures<B: Blocks>(
    files: &mut Storage<B>,
    package: &Checked,
    way: Way,
    room: &mut [u8],
) -> Result<(), Reason> {
    finish(remove(files, PICTURES))?;
    let first = if way == Way::Arrive { FIRST_PICTURES } else { "" };
    let mut names = [first, &*package.package.pictures].into_iter().filter(|name| !name.is_empty());
    let Some(mut from) = names.find_map(|name| finish(files.open(&package.path(name).ok()?)).ok()) else {
        return Ok(());
    };
    match finish(files.make_folder(SETTINGS)) {
        Ok(()) | Err(Error::Exists) => {}
        Err(error) => return Err(Reason::writing(error)),
    }
    let new = Path::of(&[PICTURES, ".new"]).ok_or(Reason::CardWrite)?;
    finish(remove(files, &new))?;
    let mut to = finish(files.create(&new)).map_err(Reason::writing)?;
    let mut at = 0;
    loop {
        let count = finish(files.read(&mut from, at, room)).map_err(Reason::reading)?;
        if count == 0 {
            break;
        }
        finish(append(files, &mut to, &mut at, &room[..count]))?;
    }
    finish(files.replace(&new, PICTURES)).map_err(Reason::writing)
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
    store(files, LAST, text.as_bytes())?;
    store(files, UNTOLD, &[])
}
