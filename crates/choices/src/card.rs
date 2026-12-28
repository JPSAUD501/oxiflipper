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

/// How long a file of a layout is.
const LAYOUT: u64 = 256;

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
        match read(files, OWN, &mut add, says).await? {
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
        let (mut at, mut is_text) = (value.start, true);
        while at < value.end {
            let mut piece = Piece { is_text, bytes: [0; PIECE], length: 0 };
            let left = (value.end - at).min(PIECE as u64) as usize;
            piece.length = files.read(&mut file, at, &mut piece.bytes[..left]).await?;
            if at == value.start && piece.bytes[..piece.length].starts_with(&[FORM]) {
                (at, is_text) = (at + 1, false);
                continue;
            }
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
        // The first time only looks which files there are, and the second one takes what they have.
        for takes in [false, true] {
            // What stays on the card, because a file that is put aside is no longer one of them.
            let (mut short, mut is_there) = (Short::new(), false);
            for file in OldFile::ALL {
                let path = file.path();
                let mut with = short.with(path.as_bytes());
                let mut say = |name: &str, fault| says(Said::Line { path, name, fault });
                let mut reading = takes.then(|| OldReading::new(file));
                let mut take = |piece: &[u8]| {
                    with.add(piece);
                    if let Some(reading) = &mut reading {
                        reading.read(piece, &mut say);
                    }
                };
                if read(files, path, &mut take, says).await? != Some(true) {
                    continue;
                }
                is_there = true;
                match reading.map(|reading| reading.finish(&mut say)) {
                    None => short = with,
                    Some(Ok(old)) => {
                        short = with;
                        self.offer(Offer::Old(old)).await;
                    }
                    // Another firmware reads it there.
                    Some(Err(why @ (Unusable::OtherKind | Unusable::OtherVersion(_)))) => {
                        short = with;
                        says(Said::Unusable { path, why: Some(why), aside: None });
                    }
                    Some(Err(why)) => self.put_aside(files, path, file as usize, Some(why), says).await?,
                }
            }
            if takes {
                // It counts from here on. One that ends before is done again, and what it took already is then the same.
                self.offer(Offer::Taken(short.sum())).await;
                break;
            }
            let is_the_same = taken == Some(short.sum());
            if !is_there || is_the_same && asks.is_none() {
                break;
            }
            let rest = asks.filter(|_| is_the_same);
            let asks = rest.unwrap_or(Asks { answered: 0, of: Whose::Old { wins: is_restored } });
            self.offer(Offer::Begins { asks, is_rest: rest.is_some() }).await;
        }
        Ok(())
    }

    async fn share(&self, files: &mut Files<'_>, which: Which, says: Says<'_>) -> Result<(), Error> {
        let path = which.path();
        let theirs = {
            let mut say = |name: &str, fault| says(Said::Line { path, name, fault });
            let mut reading = shared::Reading::new(which);
            let mut take = |piece: &[u8]| reading.read(piece, &mut say);
            // When the card does not give it, nothing is known about it.
            let Some(is_there) = read(files, path, &mut take, says).await? else { return Ok(()) };
            is_there.then(|| reading.finish(&mut say))
        };
        let theirs = match theirs {
            None => None,
            Some(Some(mut theirs)) => {
                // Momentum goes back to the usual one when there is no such file, or one of another size.
                if let Some(layout) = theirs.layout().and_then(|layout| layout.strip_prefix("/ext/"))
                    && (on_card(layout).is_err() || look(files, layout).await? != There::File(LAYOUT))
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
        // Not there any more while the shell hears of it, so that this is no larger for it.
        let (sum, saved) = {
            let Some(ours) = self.offer(Offer::Shared { which, theirs }).await else { return Ok(()) };
            (ours.in_short(), save(files, &ours).await)
        };
        match saved {
            Ok(()) => {
                self.offer(Offer::Written { which, sum }).await;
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

/// Reads a file from its start to its end, and says whether there is one. There is no answer when the card did not give all
/// of it, which is said.
async fn read(
    files: &mut Files<'_>,
    path: &'static str,
    give: &mut dyn FnMut(&[u8]),
    says: Says<'_>,
) -> Result<Option<bool>, Error> {
    match each_piece(files, path, give).await {
        Ok(is_there) => Ok(Some(is_there)),
        Err(error) => failed(path, error, says).map(|()| None),
    }
}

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

/// What is there, or that nothing is.
#[derive(PartialEq, Eq)]
enum There {
    Nothing,
    /// With so many bytes.
    File(u64),
    /// The card does not say what.
    Something,
}

async fn look(files: &mut Files<'_>, path: &str) -> Result<There, Error> {
    match files.stat(on_card(path)?).await {
        Ok(info) => Ok(There::File(info.size)),
        Err(Error::NotFound) => Ok(There::Nothing),
        Err(error) if is_of_card(error) => Err(error),
        Err(_) => Ok(There::Something),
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

/// An old place of a file and the one of today, by its number in the list of all of them.
fn old_name(mut number: usize) -> Option<(&'static str, &'static str)> {
    for file in OldFile::ALL {
        if let Some(old) = file.old_places().get(number) {
            return Some((old, file.path()));
        }
        number -= file.old_places().len();
    }
    (number == 0).then_some(PAIRED)
}

/// Gives the files of older firmwares the names of today. One whose place is taken stays where it is.
async fn move_old_names(files: &mut Files<'_>, says: Says<'_>) -> Result<(), Error> {
    let has_config = look(files, CONFIG).await? != There::Nothing;
    let mut number = 0;
    while let Some((from, to)) = old_name(number) {
        number += 1;
        if from.starts_with(CONFIG) && !has_config || look(files, from).await? == There::Nothing {
            continue;
        }
        if to.starts_with(INT) {
            match files.make_folder(on_card(INT)?).await {
                Ok(()) | Err(Error::Exists) => {}
                Err(error) => return failed(INT, error, says),
            }
        }
        match files.rename(on_card(from)?, on_card(to)?).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => failed(from, error, says)?,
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

async fn save(files: &mut Files<'_>, shared: &Shared) -> Result<(), Error> {
    const { assert!(ROOM == oxiflipper_ports::ROOM, "it goes over the desk at once") };
    let mut saving = files.save(shared.which().place()?).await?;
    let mut text = Some(shared);
    saving.write_with(&mut |room| text.take().map_or(0, |shared| shared.write(room))).await?;
    saving.finish().await
}
