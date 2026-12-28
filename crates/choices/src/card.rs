// SPDX-License-Identifier: GPL-3.0-only

//! The side of the card: what is read, in which order, and what becomes of a file that cannot be.

use core::{future::poll_fn, mem, task::Poll};

use oxiflipper_design::Text;
use oxiflipper_files::Fault;
use oxiflipper_old_settings::{File as OldFile, Reading as OldReading, Unusable};
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_storage::Error;

use crate::{
    Choices, Desk, Offer, Shared, Which,
    kept::Short,
    shared::{self, ROOM},
};

/// Why the files are read.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Why {
    /// Something was chosen here that belongs into one of the files of both firmwares.
    Changed,
    /// The card is another one, or the device started.
    Card,
    /// The person took back what a copy has. So where that is other than what was taken over before, it counts more than
    /// what was chosen here.
    Restored,
}

/// What there is to say on the way.
#[derive(Clone, Copy, Debug)]
pub enum Said<'a> {
    /// The file that says in which country the device is, as it is, or that there is none. An error is of a file that is
    /// there.
    Region(Result<Option<&'a [u8]>, Error>),
    /// A line could not be used, or not all of it.
    Line { path: &'static str, name: &'a str, fault: Fault },
    /// It is not what it should be. When it has no name of its own any more, it is where it was, for the firmware that can
    /// read it.
    Unusable { path: &'static str, why: Option<Unusable>, aside: Option<&'a str> },
    /// The card did not give it or did not take it.
    Failed { path: &'static str, error: Error },
}

type Says<'s> = &'s dyn Fn(Said<'_>);

/// Where the app of the phone puts it.
const REGION: &str = ".int/.region_data";
/// Six bands and the country need less.
const REGION_ROOM: usize = 192;

/// What was in this folder has another place since.
const CONFIG: &str = ".config";
/// Momentum's `/int`.
const INT: &str = ".int";

/// With whom Momentum is paired. Nothing here reads it, but Momentum does when the person goes back to it. Whoever keeps the
/// favorites, the menu, the arrows and the dolphin moves theirs.
const PAIRED: (&str, &str) = (".config/bt.keys", ".int/.bt.keys");

impl Choices {
    /// Asks whoever has the files to read them again. Whoever changed them calls it, such as a restore.
    pub fn read_again(&self, why: Why) {
        self.why.set(self.why.get().max(Some(why)));
        self.card.wake();
    }

    /// Waits until somebody asked for it, and says why.
    pub async fn asked(&self) -> Why {
        poll_fn(|cx| {
            self.card.register(cx.waker());
            self.why.take().map_or(Poll::Pending, Poll::Ready)
        })
        .await
    }

    /// Reads all settings that a card has, gives them to the shell, and writes what the card needs. It can be dropped at
    /// any moment, and the next one does what was left.
    ///
    /// Errors that are of the whole card end it. One that is of a file is said, and the others are read.
    pub async fn read(&self, files: &mut Files<'_>, why: Why, says: Says<'_>) -> Result<(), Error> {
        struct Reading<'c>(&'c Choices);
        impl Drop for Reading<'_> {
            fn drop(&mut self) {
                self.0.is_reading.set(false);
                // Whoever has the shell can now ask the person for what is only theirs.
                self.0.shell.wake();
            }
        }

        self.is_reading.set(true);
        let _reading = Reading(self);
        if why != Why::Changed {
            region(files, says).await?;
            move_old_names(files, says).await?;
            self.read_old(files, why, says).await?;
        }
        for which in Which::ALL {
            self.share(files, which, says).await?;
        }
        Ok(())
    }

    async fn read_old(&self, files: &mut Files<'_>, why: Why, says: Says<'_>) -> Result<(), Error> {
        let taken = self.kept.borrow().old;
        let is_restored = why == Why::Restored;
        if taken.is_some() && !is_restored {
            return Ok(());
        }
        let (mut short, mut is_there) = (Short::new(), false);
        for file in OldFile::ALL {
            let path = file.path();
            let mut with = short.with(path.as_bytes());
            if usable(path, each_piece(files, path, &mut |piece| with.add(piece)).await, says)? == Some(true) {
                (short, is_there) = (with, true);
            }
        }
        if !is_there || taken == Some(short.sum()) {
            return Ok(());
        }
        // What stays on the card, because a file that is put aside is no longer one of them.
        let mut short = Short::new();
        for file in OldFile::ALL {
            let path = file.path();
            let mut with = short.with(path.as_bytes());
            let mut say = |name: &str, fault| says(Said::Line { path, name, fault });
            let mut reading = OldReading::new(file);
            let mut take = |piece: &[u8]| {
                with.add(piece);
                reading.read(piece, &mut say);
            };
            if usable(path, each_piece(files, path, &mut take).await, says)? != Some(true) {
                continue;
            }
            match reading.finish(&mut say) {
                Ok(old) => {
                    short = with;
                    self.offer(Offer::Old { old, wins: is_restored }).await;
                }
                // Another firmware reads it there.
                Err(why @ (Unusable::OtherKind | Unusable::OtherVersion(_))) => {
                    short = with;
                    says(Said::Unusable { path, why: Some(why), aside: None });
                }
                Err(why) => self.put_aside(files, path, Some(why), says).await?,
            }
        }
        // It counts from here on. One that ends before is done again, and what it took already is then the same.
        self.offer(Offer::Taken(short.sum())).await;
        Ok(())
    }

    async fn share(&self, files: &mut Files<'_>, which: Which, says: Says<'_>) -> Result<(), Error> {
        let path = which.path();
        let theirs = {
            let mut say = |name: &str, fault| says(Said::Line { path, name, fault });
            let mut reading = shared::Reading::new(which);
            let read = each_piece(files, path, &mut |piece| reading.read(piece, &mut say)).await;
            let is_there = match usable(path, read, says)? {
                Some(is_there) => is_there,
                None if is_missing(files, path).await? => false,
                // It is there and the card does not give it, so nothing is known about it.
                None => return Ok(()),
            };
            is_there.then(|| reading.finish(&mut say))
        };
        let theirs = match theirs {
            None => None,
            Some(Some(mut theirs)) => {
                if let Some(layout) = theirs.layout().and_then(|layout| layout.strip_prefix("/ext/"))
                    && !is_layout(files, layout).await?
                {
                    theirs.forget_layout();
                }
                Some(theirs)
            }
            Some(None) => {
                self.put_aside(files, path, None, says).await?;
                None
            }
        };
        let Some(ours) = self.offer(Offer::Shared { which, theirs }).await else { return Ok(()) };
        let (text, length) = ours.text();
        match save(files, path, &text[..length]).await {
            Ok(()) => {
                self.offer(Offer::Written(ours)).await;
                Ok(())
            }
            Err(error) => failed(path, error, says),
        }
    }

    /// Gives something to the shell, and waits until it took it. That can be when the person opens the device.
    async fn offer(&self, offer: Offer) -> Option<Shared> {
        struct Lying<'c>(&'c Choices);
        impl Drop for Lying<'_> {
            fn drop(&mut self) {
                self.0.desk.replace(Desk::Free);
            }
        }

        self.desk.replace(Desk::Offered(offer));
        let _lying = Lying(self);
        self.shell.wake();
        poll_fn(|cx| {
            self.card.register(cx.waker());
            let mut desk = self.desk.borrow_mut();
            match mem::replace(&mut *desk, Desk::Free) {
                Desk::Answered(answer) => Poll::Ready(answer),
                other => {
                    *desk = other;
                    Poll::Pending
                }
            }
        })
        .await
    }

    /// Gives the file another name beside its own, so that nobody loses it, and tells the person.
    async fn put_aside(
        &self,
        files: &mut Files<'_>,
        path: &'static str,
        why: Option<Unusable>,
        says: Says<'_>,
    ) -> Result<(), Error> {
        for number in 1..=9 {
            let aside = Text::<64>::from_format(format_args!("{path}.old{number}"));
            match files.rename(on_card(path)?, on_card(aside.as_str())?).await {
                Err(Error::Exists) => {}
                Ok(()) => {
                    says(Said::Unusable { path, why, aside: Some(aside.as_str()) });
                    self.unreadable.set(Some(path));
                    return Ok(());
                }
                Err(error) => return failed(path, error, says),
            }
        }
        failed(path, Error::Exists, says)
    }
}

const fn on_card(path: &str) -> Result<Path<'_>, Error> {
    Folder::CARD.path(path)
}

/// Whether nothing more can be asked of this card now.
const fn is_of_card(error: Error) -> bool {
    matches!(error, Error::Gone | Error::Changed | Error::InUse)
}

fn failed(path: &'static str, error: Error, says: Says<'_>) -> Result<(), Error> {
    if is_of_card(error) {
        return Err(error);
    }
    says(Said::Failed { path, error });
    Ok(())
}

/// Whether there is such a file. There is no answer when the card did not give all of it, which is said.
fn usable(path: &'static str, read: Result<bool, Error>, says: Says<'_>) -> Result<Option<bool>, Error> {
    match read {
        Ok(is_there) => Ok(Some(is_there)),
        Err(error) => failed(path, error, says).map(|()| None),
    }
}

/// Reads a file from its start to its end, and says whether there is one.
async fn each_piece(files: &mut Files<'_>, path: &str, give: &mut dyn FnMut(&[u8])) -> Result<bool, Error> {
    let mut file = match files.open(on_card(path)?).await {
        Err(Error::NotFound) => return Ok(false),
        file => file?,
    };
    let (mut at, mut piece) = (0, [0; 64]);
    loop {
        let count = files.read(&mut file, at, &mut piece).await?;
        give(&piece[..count]);
        at += count as u64;
        if count < piece.len() {
            return Ok(true);
        }
    }
}

async fn is_missing(files: &mut Files<'_>, path: &str) -> Result<bool, Error> {
    match files.stat(on_card(path)?).await {
        Err(Error::NotFound) => Ok(true),
        Err(error) if is_of_card(error) => Err(error),
        Err(_) | Ok(_) => Ok(false),
    }
}

/// Momentum goes back to the usual one when there is no such file, or one of another size.
async fn is_layout(files: &mut Files<'_>, path: &str) -> Result<bool, Error> {
    const SIZE: u64 = 256;
    let Ok(path) = on_card(path) else { return Ok(false) };
    match files.stat(path).await {
        Ok(info) => Ok(info.size == SIZE),
        Err(error) if is_of_card(error) => Err(error),
        Err(_) => Ok(false),
    }
}

async fn region(files: &mut Files<'_>, says: Says<'_>) -> Result<(), Error> {
    let (mut bytes, mut length) = ([0; REGION_ROOM], 0);
    let mut take = |piece: &[u8]| {
        if let Some(room) = bytes.get_mut(length..length + piece.len()) {
            room.copy_from_slice(piece);
        }
        length += piece.len();
    };
    let file = match each_piece(files, REGION, &mut take).await {
        Err(error) if is_of_card(error) => return Err(error),
        // Less than all of it could be another country.
        Ok(true) => bytes.get(..length).map(Some).ok_or(Error::TooLarge),
        other => other.map(|_| None),
    };
    says(Said::Region(file));
    Ok(())
}

/// Gives the files of older firmwares the names of today. One whose place is taken stays where it is.
async fn move_old_names(files: &mut Files<'_>, says: Says<'_>) -> Result<(), Error> {
    let has_config = !is_missing(files, CONFIG).await?;
    let settings =
        OldFile::ALL.into_iter().flat_map(|file| file.old_places().iter().map(move |old| (*old, file.path())));
    for (from, to) in [PAIRED].into_iter().chain(settings) {
        if from.starts_with(CONFIG) && !has_config {
            continue;
        }
        if is_missing(files, from).await? || !is_missing(files, to).await? {
            continue;
        }
        if to.starts_with(INT)
            && let Err(error) = files.make_folder(on_card(INT)?).await
            && error != Error::Exists
        {
            return failed(INT, error, says);
        }
        if let Err(error) = files.rename(on_card(from)?, on_card(to)?).await {
            failed(from, error, says)?;
        }
    }
    if has_config
        && let Err(error) = files.delete(on_card(CONFIG)?).await
        && is_of_card(error)
    {
        return Err(error);
    }
    Ok(())
}

/// The folder is made when it is missing.
async fn save(files: &mut Files<'_>, path: &'static str, text: &[u8]) -> Result<(), Error> {
    const { assert!(ROOM == oxiflipper_ports::ROOM, "it goes over the desk at once") };
    for (end, _) in path.match_indices('/') {
        match files.make_folder(on_card(path.get(..end).unwrap_or_default())?).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
    }
    let mut saving = files.save(on_card(path)?).await?;
    saving.write(text).await?;
    saving.finish().await
}
