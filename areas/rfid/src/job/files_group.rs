// SPDX-License-Identifier: GPL-3.0-only

//! What only reads and writes the SD card: a card file is opened, a country is named, free names are found, a card is
//! saved or kept, and the recordings of the folder are listed.

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_files::{Change, Data, Header, Line as Written, Place, Update};
use oxiflipper_ports::{Files, Saving};
use oxiflipper_rfid::{COUNTRY_KINDS, Card, CountryReader, t5577::Password};
use oxiflipper_storage::{Error, Place as From};
use oxiflipper_tags::Wanted;

use super::{ASSETS, CARDS, PASSWORD_FIELD, Trouble, place, read_card, revision};
use crate::card::wrong;
use crate::screen::Recordings;
use crate::{Found, Half, Raw, Recording, Saved};

/// Gives the card of a `.rfid` file, or which halves a recording has.
pub async fn open(path: &str, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    if let Some(mut recording) = Recording::of(path) {
        for (index, half) in Half::ALL.into_iter().enumerate() {
            let file = recording.file(half);
            recording.has[index] = match files.stat(place(file.as_str())?).await {
                Ok(_) => true,
                Err(Error::NotFound) => false,
                Err(error) => return Err(error.into()),
            };
        }
        tell.fact(Found::Recording(recording)).await;
        return Ok(());
    }
    open_card(path, files, tell).await
}

/// Gives the card of a `.rfid` file.
pub async fn open_card(path: &str, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let (card, password) = read_card(files, place(path)?).await?;
    tell.fact(Found::Card { card, password }).await;
    Ok(())
}

/// Finds the name of the country of an animal in the list on the SD card. Without the list, or without the country,
/// there is nothing to say and the card keeps its number.
pub async fn country(code: u16, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut file = match files.open(ASSETS.path("iso3166.lfrfid")?).await {
        Ok(file) => file,
        Err(Error::NotFound) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let reader = CountryReader::new(code);
    let mut header = Header::new(COUNTRY_KINDS);
    let mut name = None;
    let flow = files.read_text(&mut file, Place::START, |part| {
        let _ = header.read(&part);
        match reader.read(&part) {
            Ok(Some(country)) => {
                name = Some(Text::of(country.name));
                ControlFlow::Break(())
            }
            _ => ControlFlow::Continue(()),
        }
    });
    let _: ControlFlow<()> = flow.await?;
    if let Some(name) = name {
        tell.fact(Found::Country(name)).await;
    }
    Ok(())
}

/// Looks for the first number that no card has, for each name that the screen offers.
pub async fn names(wanted: &Wanted, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    let mut free = [1; Wanted::COUNT];
    for (row, number) in free.iter_mut().enumerate() {
        *number = first_free(wanted, row, files).await?;
    }
    tell.fact(Found::Free(free)).await;
    Ok(())
}

/// The lowest number from one on whose name no card in the folder has.
async fn first_free(wanted: &Wanted, row: usize, files: &mut Files<'_>) -> Result<u8, Trouble> {
    for number in 1..=u8::MAX {
        let file = file_of(wanted.name(row, number).as_str());
        if !exists(files, file.as_str()).await? {
            return Ok(number);
        }
    }
    Ok(u8::MAX)
}

/// Prepares a file, and never in the place of another one. It gives the saving and where it will be, so that the caller
/// tells [`Found::Saved`] only once the file is finished. `None` when the name was taken, and the number that frees it
/// was told instead.
pub async fn save<'f>(
    name: &str,
    card: &Card,
    password: Password,
    by: Saved,
    files: &'f mut Files<'_>,
    tell: &Tell<'_, Found>,
) -> Result<Option<(Saving<'f>, Line)>, Trouble> {
    let mut name = Line::of(name);
    if exists(files, file_of(name.as_str()).as_str()).await? {
        match by {
            Saved::Person => {
                tell.fact(Found::Taken(free_number(name.as_str(), files).await?)).await;
                return Ok(None);
            }
            Saved::Program { numbered: false } => return Err(Error::Exists.into()),
            Saved::Program { numbered: true } => {
                let number = free_number(name.as_str(), files).await?;
                name = Line::from_format(format_args!("{} {number}", name.as_str()));
            }
        }
    }
    let file = file_of(name.as_str());
    let mut saving = files.save(place(file.as_str())?).await?;
    write_card(&mut saving, card, password).await?;
    Ok(Some((saving, file)))
}

/// A program changes the number of a saved card. It opens the file to learn the kind and its revision, builds the new
/// card and keeps the file's other lines, such as the password. CHANGED when the file is no longer what was read, and
/// INVALID when the new bytes are not a card of that kind, or its check is wrong and `as_typed` is off.
pub async fn edit(
    path: &str,
    want: u32,
    number: &Raw,
    as_typed: bool,
    files: &mut Files<'_>,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let (old, password) = read_card(files, place(path)?).await?;
    if want != 0 && want != revision(&old) {
        return Err(Trouble::Stale);
    }
    let card = Card::new(old.protocol(), number.bytes()).ok_or(Trouble::Bad)?;
    if !as_typed && wrong(&card).is_some() {
        return Err(Trouble::Bad);
    }
    if let Some(saving) = keep(path, &card, files).await? {
        saving.finish().await.map_err(Trouble::Card)?;
    }
    // The file is whole, so the program is told the card it now holds.
    tell.fact(Found::Card { card, password }).await;
    Ok(())
}

/// The number that makes this name free, for [`save`] to say when it is taken.
async fn free_number(name: &str, files: &mut Files<'_>) -> Result<u8, Trouble> {
    for number in 2..=u8::MAX {
        let numbered = Line::from_format(format_args!("{name} {number}"));
        let file = file_of(numbered.as_str());
        if !exists(files, file.as_str()).await? {
            return Ok(number);
        }
    }
    Ok(u8::MAX)
}

/// Changes the card of a file, and keeps its other lines, such as the password, as they were. It is there once the
/// answer is finished.
pub async fn keep<'f>(path: &str, card: &Card, files: &'f mut Files<'_>) -> Result<Option<Saving<'f>>, Trouble> {
    let path = place(path)?;
    let mut file = files.open(path).await?;
    let mut update: Update<'_, 2> = Update::new([
        ("Key type", Change::Set(Data::Text(card.protocol().name()))),
        ("Data", Change::Set(Data::Bytes(card.data()))),
    ]);
    let _: ControlFlow<()> = files
        .read_text(&mut file, Place::START, |part| {
            update.scan(&part);
            ControlFlow::Continue(())
        })
        .await?;
    let mut saving = files.save(path).await?;
    saving.write_pieces(&mut file, &mut update.pieces()).await?;
    Ok(Some(saving))
}

/// Tells the recordings of the folder from `first` on, as many as a screen has room for, and how many there are. One row
/// stands for the two halves of a recording. Nobody saved anything yet is no recordings, not a failure.
pub async fn recordings(first: u16, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Trouble> {
    /// How many names wait to be looked at between two lists.
    const AT_ONCE: usize = 8;
    let window = first..first.saturating_add(Recordings::ROOM);
    let folder = CARDS.itself();
    let mut from = Some(From::default());
    let mut at = 0;
    while let Some(place) = from {
        let mut names: [Option<Line>; AT_ONCE] = [const { None }; AT_ONCE];
        let mut count = 0;
        let next = files.list(folder, place, |listed| {
            let is_ours = !listed.info.is_folder && !listed.is_cut && Recording::of(listed.name).is_some();
            if is_ours && !listed.name.starts_with('.') {
                let Some(room) = names.get_mut(count) else { return ControlFlow::Break(()) };
                *room = Line::whole(listed.name);
                count += usize::from(room.is_some());
            }
            ControlFlow::Continue(())
        });
        from = match next.await {
            // Nobody saved anything yet.
            Err(Error::NotFound) => {
                tell.fact(Found::Count(0)).await;
                return Ok(());
            }
            next => next?,
        };
        for name in names.into_iter().flatten() {
            if let Some(recording) = canonical(name.as_str(), files).await? {
                if window.contains(&at) {
                    tell.fact(Found::Row { at, recording }).await;
                }
                at = at.saturating_add(1);
            }
        }
    }
    tell.fact(Found::Count(at)).await;
    Ok(())
}

/// A recording for the one of its files that stands for it, so that its two halves make one row. `None` for the second
/// half of a recording whose first half is there too. Its path is the whole one, so that it can be sent later.
async fn canonical(name: &str, files: &mut Files<'_>) -> Result<Option<Recording>, Trouble> {
    let Some(bare) = Recording::of(name) else { return Ok(None) };
    let path = Line::from_format(format_args!("{SAVED_IN}{}", bare.path.as_str()));
    let mut has = [false; 2];
    for (half, flag) in Half::ALL.into_iter().zip(&mut has) {
        let file = Line::from_format(format_args!("{}{}", path.as_str(), half.end()));
        *flag = exists(files, file.as_str()).await?;
    }
    // The first half stands for the pair; a recording that has only the second half stands for itself.
    let is_first = name.ends_with(Half::First.end());
    Ok((is_first || !has[0]).then_some(Recording { path, has }))
}

/// Whether this file is there.
pub(super) async fn exists(files: &mut Files<'_>, path: &str) -> Result<bool, Trouble> {
    match files.stat(place(path)?).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// The start of the path of whatever a person saves here.
pub(super) const SAVED_IN: &str = "/ext/lfrfid/";

/// Where the file of a card is. The person only gives it a name, and a program says the folder too.
fn file_of(name: &str) -> Line {
    let folder = if name.starts_with("/ext/") { "" } else { SAVED_IN };
    Line::from_format(format_args!("{folder}{name}.rfid"))
}

/// Writes the card and, when it has one, the password that only our files keep.
async fn write_card(saving: &mut Saving<'_>, card: &Card, password: Password) -> Result<(), Trouble> {
    saving.write_text(card.lines()).await?;
    if let Some(password) = password {
        let hex = Text::<8>::from_format(format_args!("{password:08X}"));
        saving.write_text([Written::Field(PASSWORD_FIELD, Data::Text(hex.as_str()))]).await?;
    }
    Ok(())
}
