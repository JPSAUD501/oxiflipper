// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{ControlFlow, Range};

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{Change, Data, Header, Kind as FileKind, Line as Written, Part, Place, Update, header};
use oxiflipper_ports::codes::{
    BinRaw, Cipher, Code, Codes, Edit, Extra, Maker, Name, Preset, Radio, RadioReader, Refused, Registers, Remote,
    Saved, Secret, Settings, SettingsReader, Signal, lines,
};
use oxiflipper_ports::{Clock, Files, Folder, Listed, Path, Random, Saving, Stopped};
use oxiflipper_storage::{Error, File, Place as From, Stamp};
use oxiflipper_transmit::has_mode;
use oxiflipper_ui::{NewNames, Words, first_free, options::Value as _};

use super::air::{HOPS, go_through};
use super::{SIGNALS, Trouble, owner, place, read, report, secret, secret_of_new, update};
use crate::{
    Again, Changes, Chosen, ENDING, Found, Given, Held, Kept, Kind, List, ListEdit, Lists, Meaning, Model, Modulation,
    Numbers, Opened, edit::fits_counter, folder::AUTOSAVE, held::is_same_remote, name::PROPOSED, name_of,
};

/// The frequencies and presets of the person, here and in Momentum.
pub const LISTS: &str = "/ext/subghz/assets/setting_user";
const LISTS_KINDS: &[FileKind<()>] = &[FileKind { name: "Flipper SubGhz Setting File", versions: 1..=1, kind: () }];
const HAS_OURS: &str = "Add_standard_frequencies";
const FIRST: &str = "Default_frequency";

/// The name of a file, from the one that the person knows.
pub fn file_of(name: &str) -> Line {
    Line::from_format(format_args!("{name}{ENDING}"))
}

async fn is_there(files: &mut Files<'_>, path: Path<'_>) -> Result<bool, Error> {
    match files.stat(path).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

/// This name for a signal in this folder, or the next one with a number that nothing has.
pub async fn free(files: &mut Files<'_>, folder: Folder, wanted: &str) -> Result<Line, Trouble> {
    let is_taken = async |name: &str| is_there(files, folder.path(file_of(name).as_str())?).await;
    Ok(first_free(wanted, is_taken).await?.ok_or(Error::Exists)?)
}

/// Puts a free path in the place of one that is taken, and says which. Without `is_numbered` that is all.
pub async fn number(
    path: &mut Line,
    is_numbered: bool,
    files: &mut Files<'_>,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let free =
        first_free(path.as_str(), async |path| is_there(files, place(path)?).await).await?.ok_or(Error::Exists)?;
    if free == *path {
        return Ok(());
    }
    tell.fact(Found::NameTaken(free.clone())).await;
    *path = free;
    if is_numbered { Ok(()) } else { Err(Error::Exists.into()) }
}

/// Writes something that was heard. It is there once the answer is finished.
pub async fn write<'f>(
    files: &'f mut Files<'_>,
    path: Path<'_>,
    kept: &Kept<'_>,
    radio: &Radio,
) -> Result<Saving<'f>, Error> {
    let mut saving = files.save(path).await?;
    let (mut code_lines, mut bit_lines);
    let all: &mut dyn Iterator<Item = Written<'_>> = match kept {
        Kept::Code(code) => {
            // Three, as the log has them, so that there is one writer for both.
            code_lines = [radio.lines(), code.lines(), lines(&[])].into_iter().flatten();
            &mut code_lines
        }
        Kept::Bits(bits) => {
            bit_lines = radio.lines().chain(bits.lines());
            &mut bit_lines
        }
        Kept::Report { report, when } => {
            report::write(report, radio, *when, &mut saving).await?;
            return Ok(saving);
        }
    };
    saving.write_text(all).await?;
    Ok(saving)
}

/// A work that is over once its file is, and does nothing when it is stopped before that.
pub async fn finish(ready: Result<Result<Saving<'_>, Trouble>, Stopped>) -> Result<Result<(), Trouble>, Stopped> {
    Ok(match ready? {
        Ok(saving) => saving.finish().await.map_err(Trouble::Card),
        Err(trouble) => Err(trouble),
    })
}

/// The file of a remote that nobody has yet.
pub async fn make<'f>(
    path: &str,
    radio: &Radio,
    code: &Code,
    files: &'f mut Files<'_>,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>, Trouble> {
    let mut path = Line::of(path);
    number(&mut path, false, files, tell).await?;
    Ok(write(files, place(path.as_str())?, &Kept::Code(*code), radio).await?)
}

/// The place for a new file.
pub async fn is_free<'p>(path: &'p str, files: &mut Files<'_>) -> Result<Path<'p>, Error> {
    let to = place(path)?;
    if is_there(files, to).await? { Err(Error::Exists) } else { Ok(to) }
}

/// Says which name is free when this one is not.
pub async fn check_name(name: &str, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let free = free(files, SIGNALS, name).await?;
    if free.as_str() == name {
        return Ok(());
    }
    tell.fact(Found::NameTaken(free)).await;
    Err(Error::Exists.into())
}

/// The draft has all of it already, so it only gets its name.
pub async fn name_draft(name: &str, files: &mut Files<'_>) -> Result<(), Trouble> {
    files.rename(place(crate::DRAFT)?, SIGNALS.path(file_of(name).as_str())?).await?;
    Ok(())
}

/// The numbers of a new remote, once it is sure that it can be made. Those that somebody typed are as such a remote would
/// have them.
pub async fn roll(
    model: Model,
    typed: Option<Numbers>,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    random: &dyn Random,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let recipe = model.recipe();
    let numbers = match typed {
        Some(typed) => recipe.checked(codes, typed).ok_or(Trouble::Invalid)?,
        None => {
            secret_of_new(files, cipher, codes, recipe).await?;
            recipe.roll(codes, random)?
        }
    };
    tell.fact(Found::Rolled(numbers)).await;
    Ok(())
}

/// A remote for a program. `path` is where it is in the end.
#[allow(clippy::too_many_arguments, reason = "each is a part of the device, or says what to make")]
pub async fn create<'f>(
    path: &mut Line,
    model: Model,
    given: &Given,
    is_numbered: bool,
    files: &'f mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    random: &dyn Random,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>, Trouble> {
    let recipe = model.recipe();
    let numbers = recipe.given(recipe.roll(codes, random)?, given);
    let numbers = numbers.and_then(|numbers| recipe.checked(codes, numbers)).ok_or(Trouble::Invalid)?;
    number(path, is_numbered, files, tell).await?;
    let secret = secret_of_new(files, cipher, codes, recipe).await?;
    let code = recipe.code(codes, &numbers, &secret)?;
    Ok(write(files, place(path.as_str())?, &Kept::Code(code), &recipe.radio()).await?)
}

pub async fn save_heard<'f>(
    at: u8,
    name: &str,
    files: &'f mut Files<'_>,
    again: Again,
    held: &Held,
) -> Result<Saving<'f>, Trouble> {
    let (kept, radio, _) = held.get(at, again).ok_or(Trouble::Gone)?;
    Ok(write(files, SIGNALS.path(file_of(name).as_str())?, &kept, &radio).await?)
}

/// Makes a remote with these numbers, as it is saved.
pub async fn save_new<'f>(
    model: Model,
    numbers: &Numbers,
    name: &str,
    files: &'f mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
) -> Result<Saving<'f>, Trouble> {
    let recipe = model.recipe();
    let secret = secret_of_new(files, cipher, codes, recipe).await?;
    let code = recipe.code(codes, numbers, &secret)?;
    Ok(write(files, SIGNALS.path(file_of(name).as_str())?, &Kept::Code(code), &recipe.radio()).await?)
}

/// One that was heard. Its maker is known from then on.
pub async fn open_heard(
    at: u8,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    again: Again,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let (kept, radio, when) = held.get(at, again).ok_or(Trouble::Gone)?;
    let kind = match kept {
        Kept::Bits(bits) => Kind::Bits { bits: bits.bits(), pulse: bits.pulse() },
        Kept::Report { report, .. } => Kind::Report(report),
        Kept::Code(code) => {
            let (code, kind) = code_kind(code, 0, files, cipher, codes).await;
            held.change(at, &code);
            kind
        }
    };
    tell.fact(Found::Opened(Opened::new(&radio, kind, when))).await;
    Ok(())
}

/// A file that may also be one of a sensor or of a page. Only a part that such a file can come to has this, because it is
/// two more readers.
pub async fn open_any(
    path: &str,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    match open_file(path, files, cipher, codes, tell).await {
        Err(Trouble::File(fault)) if report::may_be(&fault) => {
            let when = files.stat(place(path)?).await?.modified;
            let opened = report::open(path, files, fault, when).await?;
            tell.fact(Found::Opened(opened)).await;
            Ok(())
        }
        done => done,
    }
}

pub async fn open_file(
    path: &str,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let mut bits = BinRaw::EMPTY;
    let when = files.stat(place(path)?).await?.modified;
    let (saved, mut file) = read(files, codes, place(path)?, &mut bits).await?;
    let kind = match saved.signal {
        Signal::Code(code) => code_kind(code, saved.mode, files, cipher, codes).await.1,
        Signal::BinRaw => Kind::Bits { bits: bits.bits(), pulse: bits.pulse() },
        Signal::Raw(from) => {
            let mut pulses = 0;
            let length = go_through(files, &mut file, from, tell, async |_, _| {
                pulses += 1;
                ControlFlow::Continue(())
            })
            .await?;
            Kind::Recording { milliseconds: u32::try_from(length / 1_000).unwrap_or(u32::MAX), pulses }
        }
    };
    tell.fact(Found::Opened(Opened::new(&saved.radio, kind, when))).await;
    Ok(())
}

async fn code_kind(
    code: Code,
    mode: u32,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
) -> (Code, Kind) {
    let (code, secret) = secret(files, cipher, codes, code).await;
    (code, Kind::Code { code, means: Meaning::read(codes, &code, &secret), mode })
}

pub async fn look_for_names(
    word: &Words,
    when: Option<Stamp>,
    names: NewNames,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let language = names.language();
    let made = names.name(word.of(language), when.unwrap_or_else(|| clock.date()), clock.now());
    let made = free(files, SIGNALS, made.as_str()).await?;
    let mut taken = 0;
    for (at, (name, _)) in PROPOSED.iter().enumerate() {
        match files.stat(SIGNALS.path(file_of(name.of(language)).as_str())?).await {
            Ok(_) => taken |= 1 << at,
            Err(Error::NotFound) => {}
            Err(error) => return Err(error.into()),
        }
    }
    tell.fact(Found::Names { made, taken }).await;
    Ok(())
}

pub async fn change<'f>(
    path: &str,
    to: &Changes,
    files: &'f mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
) -> Result<Saving<'f>, Trouble> {
    let mut bits = BinRaw::EMPTY;
    let (saved, _) = read(files, codes, place(path)?, &mut bits).await?;
    let code = match saved.signal {
        Signal::Code(code) if to.mode.is_some_and(|mode| !has_mode(code.protocol(), mode)) => {
            return Err(Trouble::Invalid);
        }
        Signal::Code(code) if to.are_in_code() => Some(changed(code, to, files, cipher, codes).await?),
        Signal::BinRaw | Signal::Raw(_) if to.are_in_code() || to.mode.is_some() => {
            return Err(Refused::CannotBeSent.into());
        }
        _ => None,
    };
    let edit = Edit { code: code.as_ref(), mode: to.mode, frequency: to.frequency };
    Ok(update(files, path, edit.update()).await?)
}

/// The remote as somebody wants it.
async fn changed(
    code: Code,
    to: &Changes,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
) -> Result<Code, Trouble> {
    let protocol = code.protocol();
    let (mut code, mut secret) = secret(files, cipher, codes, code).await;
    let old = codes.remote(&code, &secret).ok_or(Refused::CannotBeSent)?;
    if let Some(name) = &to.maker {
        let Extra::Maker(Maker { seed, .. }) = *code.extra() else { return Err(Trouble::Invalid) };
        let owner = owner(files, cipher, codes, name.as_str()).await.ok_or(Refused::NoMaker)?;
        code = code.with(Extra::Maker(Maker { name: Some(*owner.name()), seed }));
        secret = Secret::Maker(owner);
    }
    if let Some(seed) = to.seed {
        code = code.with(match *code.extra() {
            Extra::Maker(Maker { name, .. }) => Extra::Maker(Maker { name, seed: Some(seed) }),
            Extra::Seed(_) => Extra::Seed(Some(seed)),
            _ => return Err(Trouble::Invalid),
        });
    }
    let counter = match to.counter {
        Some(counter) if protocol.is_rolling() && fits_counter(protocol, counter) => Some(counter),
        Some(_) => return Err(Trouble::Invalid),
        // It goes on from where it was. When nobody could read that before, the new key or seed may be the one that can.
        None => old.counter.or_else(|| codes.remote(&code, &secret)?.counter),
    };
    if protocol.is_rolling() && counter.is_none() {
        return Err(Refused::NoMaker.into());
    }
    let button = to.button.unwrap_or(old.button);
    let serial = to.serial.map_or(old.serial, u64::from);
    let code = match codes.with_remote(&code, &Remote { serial, button, counter }, &secret) {
        Err(Refused::NoSuchButton) => return Err(Trouble::Invalid),
        code => code?,
    };
    // A number that is too long loses its first digits, and some buttons say something else in the place of the counter.
    let is_it = codes.remote(&code, &secret).is_some_and(|remote| {
        (remote.serial, remote.button, remote.counter.is_some()) == (serial, button, counter.is_some())
    });
    if is_it { Ok(code) } else { Err(Trouble::Invalid) }
}

pub async fn list(folder: &str, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    each(SIGNALS.path(folder)?, files, async |_, name, is_folder| {
        if let Some(name) = Line::whole(name) {
            tell.fact(Found::File { name, is_folder }).await;
        }
        ControlFlow::Continue(())
    })
    .await
}

/// The name of the file that has this remote, in whichever folder. A file that makes no sense is another one, and what was
/// saved without a key has no name that says anything.
pub async fn known(code: &Code, files: &mut Files<'_>, codes: &dyn Codes) -> Option<Line> {
    /// Somebody may have a collection of thousands, and nothing is heard while they are read.
    const MOST_IN_FOLDERS: usize = 200;
    let (mut found, mut left) = (None, MOST_IN_FOLDERS);
    let mut bits = BinRaw::EMPTY;
    let looked = each_within(
        files,
        |folder| folder != AUTOSAVE,
        async |files, name| {
            if name.contains('/') {
                if left == 0 {
                    return ControlFlow::Break(());
                }
                left -= 1;
            }
            if let Ok(path) = SIGNALS.path(name)
                && let Ok((Saved { signal: Signal::Code(other), .. }, _)) = read(files, codes, path, &mut bits).await
                && is_same_remote(codes, &other, code)
            {
                found = Some(Line::of(name_of(name)));
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        },
    );
    // Without a card nothing is known.
    let _ = looked.await;
    found
}

/// Gives the path of every signal in the folder of the area and in the folders in it that `is_wanted` takes. What is in a
/// folder comes before what is in the ones in it.
pub async fn each_within(
    files: &mut Files<'_>,
    is_wanted: impl Fn(&str) -> bool,
    mut give: impl AsyncFnMut(&mut Files<'_>, &str) -> ControlFlow<()>,
) -> Result<(), Trouble> {
    /// How many folders deep. There is no room to remember more.
    const DEEPEST: usize = 8;
    // None for a path that is too long for a line.
    let within = |path: &Line, name: &str| {
        let slash = if path.as_str().is_empty() { "" } else { "/" };
        let inside = Line::from_format(format_args!("{}{slash}{name}", path.as_str()));
        (inside.as_str().len() == path.as_str().len() + slash.len() + name.len()).then_some(inside)
    };
    let mut path = Line::default();
    // Where the next folder is looked for, in each of the folders that lead to this one.
    let mut from = [None; DEEPEST];
    let mut depth = 0;
    let mut is_new = true;
    loop {
        if is_new {
            let mut flow = ControlFlow::Continue(());
            each(SIGNALS.path(path.as_str())?, files, async |files, name, is_folder| {
                if let Some(signal) = within(&path, name).filter(|_| !is_folder) {
                    flow = give(files, signal.as_str()).await;
                }
                flow
            })
            .await?;
            if flow.is_break() {
                return Ok(());
            }
            from[depth] = Some(From::default());
        }
        let (mut inside, mut has_one) = (None, false);
        if let Some(place) = from[depth] {
            let next = files.list(SIGNALS.path(path.as_str())?, place, |listed| {
                if has_one {
                    return ControlFlow::Break(());
                }
                if listed.info.is_folder && is_ours(&listed) {
                    (inside, has_one) = (within(&path, listed.name), true);
                }
                ControlFlow::Continue(())
            });
            from[depth] = match next.await {
                // Nobody saved anything yet.
                Err(Error::NotFound) if depth == 0 => None,
                next => next?,
            };
        }
        is_new = false;
        match inside {
            Some(inside) if depth + 1 < DEEPEST && is_wanted(inside.as_str()) => {
                (path, depth, is_new) = (inside, depth + 1, true);
            }
            Some(_) => {}
            None if from[depth].is_some() => {}
            None if depth == 0 => return Ok(()),
            None => {
                path = Line::of(path.as_str().rsplit_once('/').map_or("", |(over, _)| over));
                depth -= 1;
            }
        }
    }
}

/// Gives what is in a folder and belongs here, and whether it is a folder itself.
pub async fn each(
    folder: Path<'_>,
    files: &mut Files<'_>,
    mut give: impl AsyncFnMut(&mut Files<'_>, &str, bool) -> ControlFlow<()>,
) -> Result<(), Trouble> {
    /// How many names wait to be given.
    const AT_ONCE: usize = 4;
    let mut from = Some(From::default());
    while let Some(place) = from {
        let mut names: [Option<(Line, bool)>; AT_ONCE] = [const { None }; AT_ONCE];
        let mut count = 0;
        let next = files.list(folder, place, |listed| {
            let Some(room) = names.get_mut(count) else { return ControlFlow::Break(()) };
            if is_ours(&listed) {
                *room = Line::whole(listed.name).map(|name| (name, listed.info.is_folder));
                count += usize::from(room.is_some());
            }
            ControlFlow::Continue(())
        });
        from = match next.await {
            // Nobody saved anything yet.
            Err(Error::NotFound) if folder.rest().is_empty() => None,
            next => next?,
        };
        for (name, is_folder) in names.iter().flatten() {
            if give(files, name.as_str(), *is_folder).await.is_break() {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Whether it belongs to the area.
fn is_ours(listed: &Listed<'_>) -> bool {
    let is_one = if listed.info.is_folder { listed.name != "assets" } else { is_signal(listed.name) };
    // The draft is one of the hidden ones.
    is_one && !listed.is_cut && !listed.info.is_hidden && !listed.name.starts_with('.')
}

fn is_signal(name: &str) -> bool {
    let start = name.len().saturating_sub(ENDING.len());
    start > 0 && name.as_bytes()[start..].eq_ignore_ascii_case(ENDING.as_bytes())
}

const fn key_of(list: List) -> &'static str {
    match list {
        List::Mine => "Frequency",
        List::Hopping => "Hopper_frequency",
    }
}

/// The file of the lists. None when the person has none.
async fn open_lists(files: &mut Files<'_>) -> Result<Option<File>, Trouble> {
    match files.open(place(LISTS)?).await {
        Ok(file) => Ok(Some(file)),
        Err(Error::NotFound) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Gives each modulation of the person, until one was the last that somebody needs. One with the name of one of ours is
/// left out, because nobody could tell the two apart.
async fn own_presets(
    files: &mut Files<'_>,
    codes: &dyn Codes,
    mut is_last: impl AsyncFnMut(Name, Registers) -> bool,
) -> Result<(), Trouble> {
    let Some(mut file) = open_lists(files).await? else { return Ok(()) };
    let mut from = Place::START;
    let mut reader = SettingsReader::default();
    let mut settings = Settings::<HOPS, 1>::new();
    loop {
        // One after the other, because there is no room for all of them.
        let next = files.read_text(&mut file, from, |part| {
            // What is wrong is only about one line.
            let _ = codes.read_settings(&mut reader, &part, &mut settings);
            let next = Place { offset: part.end(), line: part.place.line + 1 };
            settings.take_preset().map_or(ControlFlow::Continue(()), |own| ControlFlow::Break((own, next)))
        });
        let ControlFlow::Break(((name, registers), next)) = next.await? else { return Ok(()) };
        from = next;
        if Modulation::read(name.as_str()).is_none() && is_last(name, registers).await {
            return Ok(());
        }
    }
}

pub async fn read_own(files: &mut Files<'_>, codes: &dyn Codes, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    own_presets(files, codes, async |name, _| {
        tell.fact(Found::Own(name)).await;
        false
    })
    .await
}

pub async fn preset_of(modulation: &Chosen, files: &mut Files<'_>, codes: &dyn Codes) -> Result<Preset, Trouble> {
    let name = match modulation {
        Chosen::Ours(modulation) => return Ok(modulation.preset()),
        Chosen::Own(name) => name,
    };
    let mut found = None;
    own_presets(files, codes, async |other, registers| {
        if other == *name {
            found = Some(Preset::Custom(registers));
        }
        found.is_some()
    })
    .await?;
    found.ok_or(Trouble::NoModulation)
}

/// The modulation that a file was made for. It costs a fraction of the code that reads all of a file.
pub async fn preset_in(path: Path<'_>, files: &mut Files<'_>) -> Result<Preset, Trouble> {
    let mut file = files.open(path).await?;
    let (mut radio, mut line) = (RadioReader::default(), 0);
    let flow = files.read_text(&mut file, Place::START, |part| {
        line = part.place.line;
        radio.read(&part).map_or_else(ControlFlow::Break, |_| ControlFlow::Continue(()))
    });
    match flow.await? {
        ControlFlow::Break(error) => Err(error.into()),
        ControlFlow::Continue(()) => Ok(radio.finish(line)?.preset),
    }
}

/// Where listening begins, when the person wrote that down.
pub async fn first(files: &mut Files<'_>) -> Result<Option<u32>, Trouble> {
    let Some(mut file) = open_lists(files).await? else { return Ok(None) };
    let flow = files.read_text(&mut file, Place::START, |part| match first_in(&part) {
        Some(first) => ControlFlow::Break(first),
        None => ControlFlow::Continue(()),
    });
    Ok(flow.await?.break_value())
}

fn first_in(part: &Part<'_>) -> Option<u32> {
    part.field.filter(|field| field.key == FIRST).and_then(|field| field.value.numbers().one().ok())
}

pub async fn read_lists(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut lists = Lists::NONE;
    let (mut has_ours, mut first) = (None, None);
    if let Some(mut file) = open_lists(files).await? {
        let mut header = Header::new(LISTS_KINDS);
        let flow = files.read_text(&mut file, Place::START, |part| {
            if let Err(error) = header.read(&part) {
                return ControlFlow::Break(error);
            }
            first = first.or_else(|| first_in(&part));
            let Some(field) = part.field else { return ControlFlow::Continue(()) };
            if field.key == HAS_OURS {
                has_ours = has_ours.or(field.value.switches().one().ok());
            }
            for list in [List::Mine, List::Hopping] {
                if field.key == key_of(list)
                    && let Ok(frequency) = field.value.numbers().one()
                {
                    lists.add(list, frequency);
                }
            }
            ControlFlow::Continue(())
        });
        if let ControlFlow::Break(error) = flow.await? {
            return Err(error.into());
        }
    }
    lists.has_ours = has_ours.unwrap_or(true);
    if let Some(first) = first {
        tell.fact(Found::First(first)).await;
    }
    tell.fact(Found::Lists(lists)).await;
    Ok(())
}

/// Only the line that it is about changes. The rest of the file, with the presets, stays as the person has it.
pub async fn change_lists<'f>(edit: ListEdit, files: &'f mut Files<'_>) -> Result<Saving<'f>, Trouble> {
    let path = place(LISTS)?;
    let (key, value) = match edit {
        ListEdit::Add(list, frequency) | ListEdit::Remove(list, frequency) => (key_of(list), Data::Number(frequency)),
        ListEdit::Ours(is_on) => (HAS_OURS, Data::Switch(is_on)),
        ListEdit::First(frequency) => (FIRST, Data::Number(frequency)),
    };
    let line = Written::Field(key, value);
    let Some(mut file) = open_lists(files).await? else {
        let mut saving = files.save(path).await?;
        saving.write_text(header(LISTS_KINDS[0].name, 1)).await?;
        if !matches!(edit, ListEdit::Remove(..)) {
            saving.write_text([line]).await?;
        }
        return Ok(saving);
    };

    let mut header = Header::new(LISTS_KINDS);
    let mut update = Update::new([(key, Change::Set(value))]);
    let mut found: Option<Range<u64>> = None;
    let (mut end, mut is_open) = (0, false);
    let flow = files.read_text(&mut file, Place::START, |part| {
        if let Err(error) = header.read(&part) {
            return ControlFlow::Break(error);
        }
        update.scan(&part);
        (end, is_open) = (u64::from(part.end()), !part.raw.ends_with(b"\n"));
        if let (Some(field), ListEdit::Remove(_, frequency)) = (part.field, edit)
            && field.key == key
            && field.value.numbers().one() == Ok(frequency)
        {
            found.get_or_insert(part.place.offset.into()..part.end().into());
        }
        ControlFlow::Continue(())
    });
    if let ControlFlow::Break(error) = flow.await? {
        return Err(error.into());
    }

    let mut saving = files.save(path).await?;
    match edit {
        ListEdit::Ours(_) | ListEdit::First(_) => saving.write_pieces(&mut file, &mut update.pieces()).await?,
        ListEdit::Remove(..) => {
            let line = found.unwrap_or(end..end);
            saving.copy(&mut file, 0..line.start).await?;
            saving.copy(&mut file, line.end..end).await?;
        }
        ListEdit::Add(..) => {
            saving.copy(&mut file, 0..end).await?;
            if is_open {
                saving.write(b"\n").await?;
            }
            saving.write_text([line]).await?;
        }
    }
    Ok(saving)
}
