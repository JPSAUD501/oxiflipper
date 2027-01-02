// SPDX-License-Identifier: GPL-3.0-only

//! The files of the cards. Next to `Name.nfc` there can be a `Name.shd`, with what a reader or the person changed. It is
//! the one that opens, and without it the card is again as it was read.

use core::ops::ControlFlow;

use oxiflipper_desfire::{Memory, Saved as SavedDesfire};
use oxiflipper_design::Line;
use oxiflipper_files::{Error as FileError, Place, Writer};
use oxiflipper_nfc::file::{Head, HeadReader, Load, save};
use oxiflipper_nfc::{Protocol, a, b, blocks};
use oxiflipper_ports::{Files, Folder, Path, Saving};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_slix::Slix;
use oxiflipper_storage::{Error, File};
use oxiflipper_type4::Tag;
use oxiflipper_ui::{Language, first_free};

use super::{
    Trouble,
    extra::{Calypso, LoadingA, LoadingB, TMoney},
    read::classic_of,
};
use crate::{
    CHANGES, DRAFT, ENDING, FOLDER,
    card::{InHand, Kind, Unnamed, without},
    held::{BLOCKS, Dump, Held, Log, MESSAGE, ROOM},
    part::{Cards, Every, Family, takes},
    said,
    work::Room,
};

/// Made when it is missing. Whatever is somewhere else has a folder already.
const CARDS: Folder = Folder::new("nfc");

pub(super) fn place(path: &str) -> Result<Path<'_>, Error> {
    let path = path.strip_prefix("/ext/").ok_or(Error::NotFound)?;
    match path.strip_prefix("nfc/") {
        Some(path) => CARDS.path(path),
        None => Folder::CARD.path(path),
    }
}

pub(super) fn path_of(name: &str) -> Line {
    Line::from_format(format_args!("{FOLDER}/{name}{ENDING}"))
}

/// Where the changes of a card are. None for a file that is one itself, and for the draft, which is always the last one.
fn changes_of(path: &str) -> Option<Line> {
    without(path, ENDING).filter(|_| path != DRAFT).map(|name| Line::from_format(format_args!("{name}{CHANGES}")))
}

/// The other file of the same card: its changes, or what they are the changes of.
fn beside(path: &str) -> Option<Line> {
    let card = || without(path, CHANGES).map(|name| Line::from_format(format_args!("{name}{ENDING}")));
    changes_of(path).or_else(card)
}

pub(super) async fn is_there(files: &mut Files<'_>, path: &str) -> Result<bool, Trouble> {
    match files.stat(place(path)?).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Whether something has this name. What was changed of a card has it too when that card is gone, or the next one with the
/// name would open as the old one.
pub(super) async fn is_taken(files: &mut Files<'_>, path: &str) -> Result<bool, Trouble> {
    if is_there(files, path).await? {
        return Ok(true);
    }
    match beside(path) {
        Some(other) => is_there(files, other.as_str()).await,
        None => Ok(false),
    }
}

/// Whether a file can get this name. The folder of the cards is made when it is missing.
pub(super) async fn room(files: &mut Files<'_>, path: &str) -> Result<Room, Trouble> {
    if is_taken(files, path).await? {
        return Ok(Room::Taken);
    }
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let is_known = matches!(folder, "/ext" | FOLDER) || is_there(files, folder).await?;
    Ok(if is_known { Room::Free } else { Room::NoFolder })
}

/// This name of a card, or the next one that no card has.
pub(super) async fn free_name(files: &mut Files<'_>, name: &str) -> Result<Line, Trouble> {
    let free = first_free(name, async |name| is_taken(files, path_of(name).as_str()).await).await?;
    free.ok_or(Trouble::Card(Error::Exists))
}

/// The same for a path with its ending.
pub(super) async fn free_path(files: &mut Files<'_>, path: &str) -> Result<Line, Trouble> {
    first_free(path, async |path| is_taken(files, path).await).await?.ok_or(Trouble::Card(Error::Exists))
}

/// Reads a card into the memory, with what was changed of it.
pub(super) async fn open(files: &mut Files<'_>, path: &Line, held: &mut Held) -> Result<Unnamed, Trouble> {
    (held.log, held.is_unkept) = (Log::default(), false);
    held.is_in(None);
    let mut changed = None;
    if let Some(changes) = changes_of(path.as_str()) {
        changed = match read(files, changes.as_str(), &mut held.dump).await {
            Ok(kind) => Some(kind),
            // Without a good one there is still the card as it was read.
            Err(Trouble::Card(Error::NotFound) | Trouble::File(_)) => None,
            Err(trouble) => {
                held.dump = Dump::Nothing;
                return Err(trouble);
            }
        };
    }
    let is_changed = changed.is_some();
    let kind = match changed {
        Some(kind) => Ok(kind),
        None => read(files, path.as_str(), &mut held.dump).await,
    };
    let kind = kind.inspect_err(|_| held.dump = Dump::Nothing)?;
    let card = said::sum::<Every>(&mut held.dump).ok_or(Trouble::Card(Error::NotFound))?;
    held.is_in(Some(path));
    let revision = revision(files, path).await?;
    Ok(InHand { is_changed, kind: kind.unwrap_or(card.kind), path: Some(path.clone()), revision, ..card })
}

/// It says the kind when the memory does not know it.
async fn read(files: &mut Files<'_>, path: &str, dump: &mut Dump) -> Result<Option<Kind>, Trouble> {
    let mut file = files.open(place(path)?).await?;
    let mut reader = HeadReader::new();
    let found = files.read_text(&mut file, Place::START, |part| match reader.read(&part) {
        Ok(None) => ControlFlow::Continue(()),
        Ok(Some(head)) => ControlFlow::Break(Ok((head, Place { offset: part.end(), line: part.place.line + 1 }))),
        Err(error) => ControlFlow::Break(Err(error)),
    });
    let ControlFlow::Break(found) = found.await? else { return Err(reader.missing().into()) };
    let (head, start) = found?;
    let mut rest = Rest { files, file, head, start };
    let is_classic = rest.head.protocol == Protocol::Classic;
    match rest.head.protocol {
        Protocol::Iso14443_3a | Protocol::Classic => {
            let mut loading = a::Loading::default();
            rest.load(&mut loading).await?;
            *dump = loading.identity().map_or(Dump::Nothing, Dump::A);
        }
        Protocol::Iso14443_4a | Protocol::Plus => {
            let mut loading = LoadingA::default();
            rest.load(&mut loading).await?;
            *dump = loading.dump();
        }
        Protocol::Iso14443_3b => {
            let mut loading = b::Loading::default();
            rest.load(&mut loading).await?;
            *dump = loading.identity().map_or(Dump::Nothing, Dump::B);
        }
        Protocol::Iso14443_4b => {
            let mut loading = LoadingB::default();
            rest.load(&mut loading).await?;
            *dump = loading.dump();
        }
        Protocol::Ultralight => {
            *dump = Dump::Ultralight(oxiflipper_ultralight::Card::new());
            if let Dump::Ultralight(card) = dump {
                rest.load(&mut oxiflipper_ultralight::Loading::new(card)).await?;
            }
        }
        Protocol::Type4 | Protocol::Ntag4xx => {
            *dump = Dump::Type4 { rest: Tag::new(&mut []).rest(), memory: [0; MESSAGE] };
            if let Dump::Type4 { rest: known, memory } = dump {
                let mut tag = Tag::new(memory);
                rest.load(&mut oxiflipper_type4::Loading::new(&mut tag)).await?;
                *known = tag.rest();
            }
        }
        Protocol::Desfire => {
            let nobody = blocks::CardA { identity: Tag::new(&mut []).identity, ats: blocks::Ats::default() };
            *dump = Dump::Desfire { card: nobody, used: 0, memory: [0; ROOM] };
            if let Dump::Desfire { card, used, memory } = dump {
                let mut loading = oxiflipper_desfire::Loading::new(Memory::new(memory));
                rest.load(&mut loading).await?;
                if let Some(found) = loading.talk() {
                    *card = found;
                }
                *used = loading.into_memory().used();
            }
        }
        Protocol::Emv => {
            let mut loading = oxiflipper_emv::Loading::default();
            rest.load(&mut loading).await?;
            *dump = match loading.talk() {
                Some(card) => Dump::Bank { card, data: loading.into_card() },
                None => Dump::Nothing,
            };
        }
        Protocol::St25tb => {
            let mut loading = oxiflipper_st25tb::Loading::default();
            rest.load(&mut loading).await?;
            *dump = Dump::St25tb(loading.into_memory());
        }
        Protocol::Felica => {
            *dump = Dump::Felica(oxiflipper_felica::Card::new());
            if let Dump::Felica(card) = dump {
                rest.load(&mut oxiflipper_felica::Loading::new(card)).await?;
            }
        }
        Protocol::Iso15693_3 => {
            *dump = Dump::V { card: oxiflipper_iso15693::Card::<[u8; BLOCKS]>::new(), slix: None };
            if let Dump::V { card, .. } = dump {
                rest.load(&mut oxiflipper_iso15693::Loading::new(card)).await?;
            }
        }
        Protocol::Slix => {
            *dump = Dump::V { card: oxiflipper_iso15693::Card::new(), slix: Some(Slix::new()) };
            if let Dump::V { card, slix: Some(slix) } = dump {
                rest.load(&mut oxiflipper_slix::Loading::new(card, slix)).await?;
            }
        }
    }
    Ok(match dump {
        Dump::A(card) if is_classic => Some(classic_of(card)),
        _ => None,
    })
}

/// A file whose head was read.
struct Rest<'a, 'f> {
    files: &'a mut Files<'f>,
    file: File,
    head: Head,
    start: Place,
}

impl Rest<'_, '_> {
    async fn load(&mut self, card: &mut dyn Load) -> Result<(), Trouble> {
        let mut line = self.start.line - 1;
        card.open(&self.head).map_err(|fault| FileError { line, fault })?;
        let flow = self.files.read_text(&mut self.file, self.start, |part| {
            line = part.place.line;
            match card.read(&part) {
                Ok(_) => ControlFlow::Continue(()),
                Err(error) => ControlFlow::Break(error),
            }
        });
        if let ControlFlow::Break(error) = flow.await? {
            return Err(error.into());
        }
        Ok(card.finish().map_err(|fault| FileError { line, fault })?)
    }
}

/// Does the same with the text of whatever card is in the memory.
macro_rules! with_text {
    ($dump:expr, $writer:ident => $then:expr) => {
        match $dump {
            Dump::Nothing => {}
            Dump::A(card) => with_text!(@ card, $writer => $then),
            Dump::Blocks(card) if const { takes::<C>(Family::Blocks) } => with_text!(@ card, $writer => $then),
            Dump::B(card) => with_text!(@ card, $writer => $then),
            Dump::BlocksB(card) if const { takes::<C>(Family::Blocks) } => with_text!(@ card, $writer => $then),
            Dump::TMoney { card, balance } if const { takes::<C>(Family::Blocks) } => with_text!(@ &TMoney(card, *balance), $writer => $then),
            Dump::Calypso { card, memory } if const { takes::<C>(Family::Blocks) } => with_text!(@ &Calypso(card, memory), $writer => $then),
            Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } => with_text!(@ card, $writer => $then),
            Dump::Type4 { rest, memory } if const { takes::<C>(Family::Type4) } => {
                let tag = Tag::with(memory, rest.clone());
                with_text!(@ &tag, $writer => $then);
            }
            Dump::Desfire { card, used, memory } if const { takes::<C>(Family::Desfire) } => {
                let memory = Memory::kept(memory, *used);
                with_text!(@ &SavedDesfire(card, &memory), $writer => $then);
            }
            Dump::Bank { card, data } if const { takes::<C>(Family::Bank) } => with_text!(@ &oxiflipper_emv::Saved(card, data), $writer => $then),
            Dump::St25tb(card) if const { takes::<C>(Family::St25tb) } => with_text!(@ card, $writer => $then),
            Dump::Felica(card) if const { takes::<C>(Family::Felica) } => with_text!(@ &oxiflipper_felica::Saving::new(card), $writer => $then),
            Dump::V { card, slix } if const { takes::<C>(Family::V) } => match slix.as_ref().and_then(|slix| oxiflipper_slix::Saving::new(card, slix)) {
                Some(saving) => with_text!(@ &saving, $writer => $then),
                None => with_text!(@ &oxiflipper_iso15693::Saving::new(card), $writer => $then),
            },
            // Whoever asks for the text knows such cards.
            _ => debug_assert!(false, "this part does not write such a card"),
        }
    };
    (@ $card:expr, $writer:ident => $then:expr) => {{
        let card = $card;
        let $writer: &mut dyn Text = &mut save(card);
        $then
    }};
}

/// The text of a card, whichever it is. So what writes it is there once and not for each kind.
trait Text {
    fn fill(&mut self, piece: &mut [u8]) -> usize;
}

impl<'a, K: oxiflipper_files::Key + 'a, I: Iterator<Item = oxiflipper_files::Line<'a, K>>> Text for Writer<I> {
    fn fill(&mut self, piece: &mut [u8]) -> usize {
        Writer::fill(self, piece)
    }
}

async fn put(text: &mut dyn Text, saving: &mut Saving<'_>) -> Result<(), Error> {
    let mut piece = [0; 256];
    loop {
        match text.fill(&mut piece) {
            0 => return Ok(()),
            count => saving.write(&piece[..count]).await?,
        }
    }
}

/// FNV-1a, which needs no table.
struct Digest(u64);

impl Digest {
    const NEW: Self = Self(0xCBF2_9CE4_8422_2325);

    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x100_0000_01B3);
        }
    }
}

pub(super) async fn write<C: Cards>(files: &mut Files<'_>, path: &str, dump: &mut Dump) -> Result<(), Trouble> {
    // A file with nothing in it would be the end of the card that was there.
    if !dump.is_of::<C>() {
        return Err(Trouble::Code(ProblemCode::Unsupported));
    }
    let mut saving = files.save(place(path)?).await?;
    with_text!(dump, text => put(text, &mut saving).await?);
    Ok(saving.finish().await?)
}

/// Keeps what is in the memory next to the file, which stays as it is.
pub(super) async fn write_change<C: Cards>(files: &mut Files<'_>, path: &Line, dump: &mut Dump) -> Result<(), Trouble> {
    let changes = changes_of(path.as_str());
    let is_last = path.as_str() == DRAFT || without(path.as_str(), CHANGES).is_some();
    // Whatever else it is, nobody could undo what is written over it.
    let path = changes.as_ref().or(is_last.then_some(path)).ok_or(Trouble::Code(ProblemCode::Unsupported))?;
    write::<C>(files, path.as_str(), dump).await
}

/// The same for what is in hand, which goes on being unkept when the SD card does not take it.
pub(super) async fn keep<C: Cards>(files: &mut Files<'_>, path: &Line, held: &mut Held) -> Result<(), Trouble> {
    held.is_unkept = true;
    write_change::<C>(files, path, &mut held.dump).await?;
    held.is_unkept = false;
    Ok(())
}

/// Whether the draft has the card that is in the memory, as it is now. Whoever wrote it, it is the file that counts.
pub(super) async fn is_drafted<C: Cards>(files: &mut Files<'_>, dump: &mut Dump) -> bool {
    let Ok(path) = place(DRAFT) else { return false };
    let Ok(file) = files.open(path).await else { return false };
    digest_of(files, file).await.is_ok_and(|there| there.0 == sum::<C>(dump))
}

/// The [`sum`] of what is in a file.
async fn digest_of(files: &mut Files<'_>, mut file: File) -> Result<Digest, Error> {
    let (mut digest, mut piece, mut at) = (Digest::NEW, [0; 256], 0);
    loop {
        match files.read(&mut file, at, &mut piece).await? {
            0 => return Ok(digest),
            count => {
                digest.add(&piece[..count]);
                at += count as u64;
            }
        }
    }
}

/// A number that is another one when anything changed that a file keeps. A card that this part does not know does not
/// change here.
pub(super) fn sum<C: Cards>(dump: &mut Dump) -> u64 {
    let mut digest = Digest::NEW;
    if !dump.is_of::<C>() {
        return digest.0;
    }
    let mut piece = [0; 64];
    with_text!(dump, text => while let count @ 1.. = text.fill(&mut piece) {
        digest.add(&piece[..count]);
    });
    digest.0
}

/// A number that is another one when anything in the file changed, or in what was changed of it. It is for a program, to
/// which 0 says that it does not matter. It is made of the file and not of the card, so whoever opens one needs nothing
/// of what writes them.
pub(super) async fn revision(files: &mut Files<'_>, path: &Line) -> Result<u32, Trouble> {
    let mut file = None;
    if let Some(changes) = changes_of(path.as_str()) {
        file = match files.open(place(changes.as_str())?).await {
            Ok(file) => Some(file),
            Err(Error::NotFound) => None,
            Err(error) => return Err(error.into()),
        };
    }
    let file = match file {
        Some(file) => file,
        None => files.open(place(path.as_str())?).await?,
    };
    let sum = digest_of(files, file).await?.0;
    Ok(((sum >> 32) as u32 ^ sum as u32).max(1))
}

/// Forgets the changes.
pub(super) async fn undo(files: &mut Files<'_>, path: &Line) -> Result<(), Trouble> {
    let changes = changes_of(path.as_str()).ok_or(Error::NotFound)?;
    // The card has to be there, or nothing of it would be left.
    files.stat(place(path.as_str())?).await?;
    Ok(files.delete(place(changes.as_str())?).await?)
}

/// The log next to the cards, in a file with a name that is free.
pub(super) async fn write_log(files: &mut Files<'_>, name: &str, log: &Log) -> Result<(), Trouble> {
    let path = free_path(files, Line::from_format(format_args!("{FOLDER}/{name}.log")).as_str()).await?;
    let mut saving = files.save(place(path.as_str())?).await?;
    for line in log.lines(Language::English) {
        saving.write(line.as_str().as_bytes()).await?;
    }
    Ok(saving.finish().await?)
}
