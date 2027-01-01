// SPDX-License-Identifier: GPL-3.0-only

//! The side of the card: what is read, in which order, and what becomes of a file that cannot be.

use core::{future::poll_fn, mem, task::Poll};

use oxiflipper_files::Fault;
use oxiflipper_old_settings::{File as OldFile, Reading as OldReading, Unusable};
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_storage::Error;
use oxiflipper_update::{OWN, OwnCheck};

use crate::{
    Choices, Desk, Offer, Shared, Which, aside,
    form::{FORM, PIECE, Piece},
    kept::{Asks, Short, Whose},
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

    /// The card is not there any more, so what it asks the person goes with it. Another one begins anew, and so does this one
    /// when it comes back.
    pub fn card_is_gone(&self) {
        self.is_gone.set(true);
        self.shell.wake();
    }

    /// Reads all settings that a card has, gives them to the shell, and writes what the card needs. It can be dropped at
    /// any moment, and the next one does what was left.
    ///
    /// Errors that are of the whole card end it. One that is of a file is said, and the others are read.
    pub async fn read(&self, files: &mut Files<'_>, why: Why, says: Says<'_>) -> Result<(), Error> {
        // Whoever asked for no more than this gets it here.
        self.why.set(self.why.get().filter(|asked| *asked > why));
        if why != Why::Changed {
            region(files, says).await?;
            move_old_names(files, says).await?;
            // What a copy has of ours is all that was set then, and the files of Momentum beside it are older.
            if !self.read_own(files, why, says).await? {
                self.read_old(files, why, says).await?;
            }
        }
        for which in Which::ALL {
            self.share(files, which, says).await?;
        }
        Ok(())
    }

    /// Takes what a copy had of the settings of this firmware, once it came back, and goes on with it for as long as it has
    /// something to ask. It says whether it is this file that counts.
    async fn read_own(&self, files: &mut Files<'_>, why: Why, says: Says<'_>) -> Result<bool, Error> {
        let rest = self.kept.borrow().asks.filter(|asks| matches!(asks.of, Whose::Own(_)) && why != Why::Restored);
        if why != Why::Restored && rest.is_none() {
            return Ok(false);
        }
        let (mut check, mut short) = (OwnCheck::new(), Short::new());
        let mut add = |piece: &[u8]| {
            check.add(piece);
            short.add(piece);
        };
        match usable(OWN, each_piece(files, OWN, &mut add).await, says)? {
            Some(true) => {}
            is_there => return Ok(is_there.is_none()),
        }
        let Ok(value) = check.finish() else { return failed(OWN, Error::Damaged, says).map(|()| true) };
        let of = Whose::own(short.sum());
        if rest.is_some_and(|rest| rest.of != of) {
            return Ok(false);
        }
        self.offer(Offer::Begins { asks: rest.unwrap_or(Asks { answered: 0, of }), is_rest: rest.is_some() }).await;
        let mut file = files.open(on_card(OWN)?).await?;
        let mut at = value.start;
        let mut form = [0];
        files.read(&mut file, at, &mut form).await?;
        let is_text = at < value.end && form != [FORM];
        at += u64::from(form == [FORM]);
        while at < value.end {
            let mut piece = Piece { is_text, bytes: [0; PIECE], length: 0 };
            let left = (value.end - at).min(PIECE as u64) as usize;
            piece.length = files.read(&mut file, at, &mut piece.bytes[..left]).await?;
            piece.end_with_a_whole_one();
            if piece.length == 0 {
                break;
            }
            at += piece.length as u64;
            self.offer(Offer::Own(piece)).await;
        }
        self.offer(Offer::OwnEnds).await;
        Ok(true)
    }

    /// Goes through the files of old settings when that was never done, and again for as long as they have something to ask.
    async fn read_old(&self, files: &mut Files<'_>, why: Why, says: Says<'_>) -> Result<(), Error> {
        let taken = self.kept.borrow().old;
        let asks = self.kept.borrow().asks.filter(|asks| matches!(asks.of, Whose::Old { .. }));
        let is_restored = why == Why::Restored;
        if taken.is_some() && asks.is_none() && !is_restored {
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
        let is_the_same = taken == Some(short.sum());
        if !is_there || is_the_same && asks.is_none() {
            return Ok(());
        }
        let rest = asks.filter(|_| is_the_same);
        self.offer(Offer::Begins {
            asks: rest.unwrap_or(Asks { answered: 0, of: Whose::Old { wins: is_restored } }),
            is_rest: rest.is_some(),
        })
        .await;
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
                    self.offer(Offer::Old(old)).await;
                }
                // Another firmware reads it there.
                Err(why @ (Unusable::OtherKind | Unusable::OtherVersion(_))) => {
                    short = with;
                    says(Said::Unusable { path, why: Some(why), aside: None });
                }
                Err(why) => self.put_aside(files, path, file as usize, Some(why), says).await?,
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
                self.put_aside(files, path, OldFile::ALL.len() + which as usize, None, says).await?;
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
        place: usize,
        why: Option<Unusable>,
        says: Says<'_>,
    ) -> Result<(), Error> {
        for number in 1..=9 {
            let aside = aside(path, number);
            let aside = aside.as_str().trim_start_matches("/ext/");
            match files.rename(on_card(path)?, on_card(aside)?).await {
                Err(Error::Exists) => {}
                Ok(()) => {
                    says(Said::Unusable { path, why, aside: Some(aside) });
                    self.unreadable.borrow_mut()[place] = number;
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
