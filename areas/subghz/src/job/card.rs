// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::ops::{ControlFlow, Range};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, free_name};
use oxiflipper_files::{Change, Data, Header, Kind as FileKind, Line as Written, Place, Update, header};
use oxiflipper_ports::codes::{
    BinRaw, Cipher, Code, Codes, Edit, Extra, Maker, Name, Preset, Radio, Refused, Registers, Remote, Saved, Secret,
    Settings, SettingsReader, Signal,
};
use oxiflipper_ports::{Files, Folder, Path, Random, Saving, Stopped};
use oxiflipper_storage::{Error, File, Place as From, Stamp};
use oxiflipper_ui::{Language, options::Value as _};

use super::air::go_through;
use super::{SIGNALS, Trouble, owner, path_of, place, read, report, secret, secret_of_new, update};
use crate::{
    Changes, Chosen, ENDING, Found, Given, Held, Kept, Kind, List, ListEdit, Lists, Meaning, Model, Modulation,
    Numbers, Opened, What,
    edit::{fits_counter, has_mode},
    held::is_same_remote,
    name::{PROPOSED, moment as named},
    name_of,
};

/// The frequencies and presets of the person, here and in Momentum.
pub const LISTS: &str = "/ext/subghz/assets/setting_user";
const LISTS_KINDS: &[FileKind<()>] = &[FileKind { name: "Flipper SubGhz Setting File", versions: 1..=1, kind: () }];
const HAS_OURS: &str = "Add_standard_frequencies";
const FIRST: &str = "Default_frequency";

pub fn moment(when: Stamp) -> Line {
    named(when)
}

/// The name of a file, from the one that the person knows.
pub fn file_of(name: &str) -> Line {
    Line::from_format(format_args!("{name}{ENDING}"))
}

/// This name, or the next one with a number that nothing has.
async fn first_free(wanted: &str, mut is_taken: impl AsyncFnMut(&str) -> Result<bool, Error>) -> Result<Line, Trouble> {
    for number in 0..=99 {
        let asked = Cell::new(0);
        let name = free_name(wanted, |_| asked.replace(asked.get() + 1) < number).ok_or(Error::BadName)?;
        if !is_taken(name.as_str()).await? {
            return Ok(name);
        }
    }
    Err(Error::Exists.into())
}

async fn is_there(files: &mut Files<'_>, path: Path<'_>) -> Result<bool, Error> {
    match files.stat(path).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

/// The same for a signal in this folder.
pub async fn free(files: &mut Files<'_>, folder: Folder, wanted: &str) -> Result<Line, Trouble> {
    let is_taken = async |name: &str| is_there(files, folder.path(file_of(name).as_str())?).await;
    first_free(wanted, is_taken).await
}

/// Puts a free path in the place of one that is taken, and says which. Without `is_numbered` that is all.
pub async fn number(
    path: &mut Line,
    is_numbered: bool,
    files: &mut Files<'_>,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let free = first_free(path.as_str(), async |path| is_there(files, place(path)?).await).await?;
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
    match kept {
        Kept::Code(code) => saving.write_text(radio.lines().chain(code.lines())).await?,
        Kept::Bits(bits) => saving.write_text(radio.lines().chain(bits.lines())).await?,
        Kept::Report { report, when } => report::write(report, radio, *when, &mut saving).await?,
    }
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
    let to = match is_free(path, files).await {
        Err(Error::Exists) => {
            tell.fact(Found::NameTaken(free_beside(path, files).await?)).await;
            return Err(Error::Exists.into());
        }
        to => to?,
    };
    Ok(write(files, to, &Kept::Code(*code), radio).await?)
}

/// The place for a new file.
pub async fn is_free<'p>(path: &'p str, files: &mut Files<'_>) -> Result<Path<'p>, Error> {
    let to = place(path)?;
    if is_there(files, to).await? { Err(Error::Exists) } else { Ok(to) }
}

/// The name of a file that is free in the folder of this one, which is taken.
async fn free_beside(path: &str, files: &mut Files<'_>) -> Result<Line, Trouble> {
    let (folder, name) = path.rsplit_once('/').ok_or(Error::BadName)?;
    for number in 1..=99 {
        let asked = Cell::new(0);
        let name = free_name(name, |_| asked.replace(asked.get() + 1) < number).ok_or(Error::BadName)?;
        let path = Line::from_format(format_args!("{folder}/{}", name.as_str()));
        match is_free(path.as_str(), files).await {
            Ok(_) => return Ok(name),
            Err(Error::Exists) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(Error::Exists.into())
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
            secret_of_new(files, cipher, recipe).await?;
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
    let secret = secret_of_new(files, cipher, recipe).await?;
    let code = recipe.code(codes, &numbers, &secret)?;
    Ok(write(files, place(path.as_str())?, &Kept::Code(code), &recipe.radio()).await?)
}

pub async fn save<'f>(
    what: &What,
    name: &str,
    files: &'f mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    held: &Held,
) -> Result<Saving<'f>, Trouble> {
    let file = file_of(name);
    let to = SIGNALS.path(file.as_str())?;
    if let What::Heard(at) = what {
        let (kept, radio, _) = held.get(*at).ok_or(Trouble::Gone)?;
        return Ok(write(files, to, &kept, &radio).await?);
    }
    if let What::New { model, numbers } = what {
        let recipe = model.recipe();
        let secret = secret_of_new(files, cipher, recipe).await?;
        let code = recipe.code(codes, numbers, &secret)?;
        return Ok(write(files, to, &Kept::Code(code), &recipe.radio()).await?);
    }
    let mut from = files.open(place(path_of(what).unwrap_or_default())?).await?;
    let size = from.size();
    let mut saving = files.save(to).await?;
    saving.copy(&mut from, 0..size).await?;
    Ok(saving)
}

pub async fn open(
    what: &What,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let mut bits = BinRaw::EMPTY;
    let (radio, signal, mode, when, file) = match (what, path_of(what)) {
        (What::Heard(at), _) => {
            let (kept, radio, when) = held.get(*at).ok_or(Trouble::Gone)?;
            let signal = match kept {
                Kept::Code(code) => Signal::Code(code),
                Kept::Bits(heard) => {
                    bits = heard.clone();
                    Signal::BinRaw
                }
                Kept::Report { report, when } => {
                    tell.fact(Found::Opened(Opened::new(&radio, Kind::Report(report), when))).await;
                    return Ok(());
                }
            };
            (radio, signal, 0, when, None)
        }
        (What::New { .. } | What::Told { .. } | What::Wave(_), _) => return Err(Trouble::Gone),
        (_, path) => {
            let path = path.unwrap_or_default();
            let when = files.stat(place(path)?).await?.modified;
            let (saved, file) = match read(files, path, &mut bits).await {
                Err(Trouble::File(error)) if report::may_be(&error) => {
                    let opened = report::open(path, files, error, when).await?;
                    tell.fact(Found::Opened(opened)).await;
                    return Ok(());
                }
                read => read?,
            };
            (saved.radio, saved.signal, saved.mode, when, Some(file))
        }
    };
    let kind = match (signal, file) {
        (Signal::Code(code), _) => {
            let (code, secret) = secret(files, cipher, codes, code).await;
            if let What::Heard(at) = what {
                held.change(*at, &code);
            }
            Kind::Code { code, means: Meaning::read(codes, &code, &secret), mode }
        }
        (Signal::BinRaw, _) => Kind::Bits { bits: bits.bits(), pulse: bits.pulse() },
        (Signal::Raw(from), Some(mut file)) => {
            let mut pulses = 0;
            let length = go_through(files, &mut file, from, tell, async |_, _| {
                pulses += 1;
                ControlFlow::Continue(())
            })
            .await?;
            Kind::Recording { milliseconds: u32::try_from(length / 1_000).unwrap_or(u32::MAX), pulses }
        }
        (Signal::Raw(_), None) => return Err(Trouble::Gone),
    };
    tell.fact(Found::Opened(Opened::new(&radio, kind, when))).await;
    Ok(())
}

pub async fn look_for_names(files: &mut Files<'_>, language: Language, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut taken = 0;
    for (at, (name, _)) in PROPOSED.iter().enumerate() {
        match files.stat(SIGNALS.path(file_of(name.of(language)).as_str())?).await {
            Ok(_) => taken |= 1 << at,
            Err(Error::NotFound) => {}
            Err(error) => return Err(error.into()),
        }
    }
    tell.fact(Found::Taken(taken)).await;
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
    let (saved, _) = read(files, path, &mut bits).await?;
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
    update(files, path, edit.update()).await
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
        let owner = owner(files, cipher, name.as_str()).await.ok_or(Refused::NoMaker)?;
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
        tell.fact(Found::File { name, is_folder }).await;
        ControlFlow::Continue(())
    })
    .await
}

/// The name of the file that has this remote. It is not looked for in the folders of the person, and a file that makes no
/// sense is another one.
pub async fn known(code: &Code, files: &mut Files<'_>, codes: &dyn Codes) -> Option<Line> {
    let mut found = None;
    let mut bits = BinRaw::EMPTY;
    let looked = each(SIGNALS.itself(), files, async |files, name, is_folder| {
        if is_folder {
            return ControlFlow::Continue(());
        }
        let path = Line::from_format(format_args!("{}/{}", crate::FOLDER, name.as_str()));
        if let Ok((Saved { signal: Signal::Code(other), .. }, _)) = read(files, path.as_str(), &mut bits).await
            && is_same_remote(codes, &other, code)
        {
            found = Some(Line::of(name_of(name.as_str())));
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    });
    // Without a card nothing is known.
    let _ = looked.await;
    found
}

/// Gives what is in a folder and belongs here, and whether it is a folder itself.
pub async fn each(
    folder: Path<'_>,
    files: &mut Files<'_>,
    mut give: impl AsyncFnMut(&mut Files<'_>, Line, bool) -> ControlFlow<()>,
) -> Result<(), Trouble> {
    /// How many names wait to be given.
    const AT_ONCE: usize = 4;
    let mut from = Some(From::default());
    while let Some(place) = from {
        let mut names: [Option<(Line, bool)>; AT_ONCE] = [const { None }; AT_ONCE];
        let mut count = 0;
        let next = files.list(folder, place, |listed| {
            let Some(room) = names.get_mut(count) else { return ControlFlow::Break(()) };
            let is_folder = listed.info.is_folder;
            let is_ours = if is_folder { listed.name != "assets" } else { is_signal(listed.name) };
            // The draft is one of the hidden ones.
            if is_ours && !listed.is_cut && !listed.info.is_hidden && !listed.name.starts_with('.') {
                *room = Line::whole(listed.name).map(|name| (name, is_folder));
                count += usize::from(room.is_some());
            }
            ControlFlow::Continue(())
        });
        from = match next.await {
            // Nobody saved anything yet.
            Err(Error::NotFound) if folder.rest().is_empty() => None,
            next => next?,
        };
        for (name, is_folder) in names.into_iter().flatten() {
            if give(files, name, is_folder).await.is_break() {
                return Ok(());
            }
        }
    }
    Ok(())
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
    mut is_last: impl AsyncFnMut(Name, Registers) -> bool,
) -> Result<(), Trouble> {
    let Some(mut file) = open_lists(files).await? else { return Ok(()) };
    let mut from = Place::START;
    let mut reader = SettingsReader::default();
    let mut settings = Settings::<0, 1>::new();
    loop {
        // One after the other, because there is no room for all of them.
        let next = files.read_text(&mut file, from, |part| {
            // What is wrong is only about one line.
            let _ = reader.read(&part, &mut settings);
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

pub async fn read_own(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    own_presets(files, async |name, _| {
        tell.fact(Found::Own(name)).await;
        false
    })
    .await
}

pub async fn preset_of(modulation: &Chosen, files: &mut Files<'_>) -> Result<Preset, Trouble> {
    let name = match modulation {
        Chosen::Ours(modulation) => return Ok(modulation.preset()),
        Chosen::Own(name) => name,
    };
    let mut found = None;
    own_presets(files, async |other, registers| {
        if other == *name {
            found = Some(Preset::Custom(registers));
        }
        found.is_some()
    })
    .await?;
    found.ok_or(Trouble::NoModulation)
}

pub async fn read_lists(files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut lists = Lists::NONE;
    let mut has_ours = None;
    if let Some(mut file) = open_lists(files).await? {
        let mut header = Header::new(LISTS_KINDS);
        let flow = files.read_text(&mut file, Place::START, |part| {
            if let Err(error) = header.read(&part) {
                return ControlFlow::Break(error);
            }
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
