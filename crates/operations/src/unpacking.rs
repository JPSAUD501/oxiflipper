// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::poll_fn;
use core::mem;
use core::str;
use core::task::Poll;

use embassy_futures::select::{Either, select};
use oxiflipper_device::{NotOpen, Unpacked};
use oxiflipper_packages::OnCard;
use oxiflipper_ports::{Card, Errands as Stacks, PlainFiles, Stand, Stop, WakerSlot};
use oxiflipper_update::{Extraction, Found, Workspace};

use crate::{Absent, Errands};

/// Two paths as long as the longest that can be taken out of an archive.
const ROOM: usize = 512;

#[derive(Clone, Copy)]
enum Ask {
    Open,
    GoOn,
    Stop,
}

enum Said {
    /// Whether it is an archive, and now open.
    Open(bool),
    Came(Unpacked),
    Stopped,
    /// Nobody can do it.
    Nobody,
}

/// How far the code that takes one apart is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Code {
    Away,
    Wanted,
    There,
    /// It was wanted, and could not come.
    Absent(Absent),
}

/// Takes archives apart for programs and for the command line, one at a time. The code is on the card, and only there for
/// as long as one is open, and so are the 40 KB that it needs. This lives in a `static` of the firmware.
pub struct Unpacking {
    errands: Errands<Ask, Said>,
    /// The archive and its folder on the way there, and the name of what comes out on the way back.
    names: RefCell<[u8; ROOM]>,
    /// How much of that is the archive, and where the folder ends.
    lengths: Cell<(usize, usize)>,
    code: Cell<Code>,
    /// Somebody still has the memory.
    is_there: Cell<bool>,
    keeper: WakerSlot,
    caller: WakerSlot,
}

/// Nothing began when whoever opens it is dropped, or hears no.
struct Opening<'u>(&'u Unpacking);

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        self.0.send_away();
    }
}

impl Default for Unpacking {
    fn default() -> Self {
        Self::new()
    }
}

impl Unpacking {
    pub const fn new() -> Self {
        Self {
            errands: Errands::new(),
            names: RefCell::new([0; ROOM]),
            lengths: Cell::new((0, 0)),
            code: Cell::new(Code::Away),
            is_there: Cell::new(false),
            keeper: WakerSlot::new(),
            caller: WakerSlot::new(),
        }
    }

    pub async fn open(&self, archive: &str, folder: &str) -> Result<(), NotOpen> {
        if self.code.get() == Code::Away {
            self.gone().await;
        }
        if self.code.get() != Code::Away {
            return Err(NotOpen::NoArchive);
        }
        let (middle, end) = (archive.len(), archive.len() + folder.len());
        {
            let names = &mut *self.names.borrow_mut();
            let Some(room) = names.get_mut(..end) else { return Err(NotOpen::NoArchive) };
            room[..middle].copy_from_slice(archive.as_bytes());
            room[middle..].copy_from_slice(folder.as_bytes());
        }
        self.lengths.set((middle, end));
        self.code.set(Code::Wanted);
        self.keeper.wake();
        let opening = Opening(self);
        match self.ask(Ask::Open).await {
            Said::Open(true) => {
                mem::forget(opening);
                Ok(())
            }
            Said::Nobody => Err(match self.code.get() {
                Code::Absent(absent) => NotOpen::NoCode(absent.text()),
                _ => NotOpen::NoArchive,
            }),
            _ => Err(NotOpen::NoArchive),
        }
    }

    /// Does the next piece. What comes out is named in `into`.
    pub async fn go_on(&self, into: &mut [u8]) -> Unpacked {
        let Said::Came(unpacked) = self.ask(Ask::GoOn).await else { return Unpacked::Failed };
        if let Unpacked::File(length) | Unpacked::Folder(length) = unpacked {
            let names = self.names.borrow();
            let (Some(room), Some(name)) = (into.get_mut(..length), names.get(..length)) else {
                return Unpacked::Failed;
            };
            room.copy_from_slice(name);
        }
        unpacked
    }

    /// The memory is free after this, whatever the card does. What is out stays, and a file that is not whole goes.
    pub async fn stop(&self) {
        self.ask(Ask::Stop).await;
        self.send_away();
        self.gone().await;
    }

    /// One that was let go of may still be on its way out.
    async fn gone(&self) {
        poll_fn(|cx| {
            self.caller.register(cx.waker());
            if self.is_there.get() { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
    }

    async fn ask(&self, what: Ask) -> Said {
        match self.code.get() {
            Code::Wanted | Code::There => self.errands.ask(what).await,
            Code::Away | Code::Absent(_) => Said::Nobody,
        }
    }

    fn send_away(&self) {
        self.code.set(Code::Away);
        self.keeper.wake();
    }

    /// Has the code there while an archive is open. `does` brings it, with all that it needs, and is over when it cannot
    /// come.
    pub async fn keep(&self, mut does: impl AsyncFnMut() -> Absent) -> ! {
        loop {
            self.when(|code| code == Code::Wanted).await;
            self.is_there.set(true);
            self.code.set(Code::There);
            if let Either::Second(absent) = select(self.when(|code| code == Code::Away), does()).await {
                self.code.set(Code::Absent(absent));
                self.errands.say(Said::Nobody);
            }
            self.is_there.set(false);
            self.caller.wake();
        }
    }

    async fn when(&self, is_right: impl Fn(Code) -> bool) {
        poll_fn(|cx| {
            self.keeper.register(cx.waker());
            if is_right(self.code.get()) { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }
}

/// What an archive is taken apart with.
pub struct UnpackDrivers<'d> {
    pub unpacking: &'d Unpacking,
    pub card: &'d dyn Card,
    pub space: &'d mut Workspace,
}

/// Takes one apart, for as long as this is there. Each step of it stands on `stack`.
pub async fn serve_unpacking(drivers: UnpackDrivers<'_>, stack: &impl Stacks) -> ! {
    let UnpackDrivers { unpacking, card, space } = drivers;
    let Unpacking { errands, names, lengths, .. } = unpacking;
    let mut open = None::<Extraction>;
    let mut does = |here: Stand<'_>, ask| {
        let files = &mut OnCard::new(PlainFiles::new(card, here), None);
        match (ask, &mut open) {
            (Ask::Open, open) => {
                let (names, (middle, end)) = (names.borrow(), lengths.get());
                let [archive, folder] = [0..middle, middle..end].map(|part| str::from_utf8(&names[part]).unwrap_or(""));
                *open = Extraction::new(files, archive, folder, space).ok();
                Said::Open(open.is_some())
            }
            (Ask::GoOn, Some(extraction)) => {
                let (is_file, name) = match extraction.step(files, space) {
                    Ok(Found::Nothing) => return Said::Came(Unpacked::More),
                    Ok(Found::Folder(name)) => (false, name),
                    Ok(Found::File(name)) => (true, name),
                    Ok(Found::End) => return Said::Came(Unpacked::Done),
                    Err(_) => return Said::Came(Unpacked::Failed),
                };
                names.borrow_mut()[..name.len()].copy_from_slice(name.as_bytes());
                Said::Came(if is_file { Unpacked::File(name.len()) } else { Unpacked::Folder(name.len()) })
            }
            (Ask::GoOn, None) => Said::Came(Unpacked::Failed),
            (Ask::Stop, Some(extraction)) => {
                // The half of a file stays when the card is gone.
                _ = extraction.stop(files);
                Said::Stopped
            }
            (Ask::Stop, None) => Said::Stopped,
        }
    };
    errands.run(async |ask| stack.run(&Stop::new(), |here| does(here, ask)).await).await
}
