// SPDX-License-Identifier: GPL-3.0-only

//! A disk image, which is a card of its own in a file of the card. Its files need the same code as those of the card, so
//! no job brings a second copy along. Whoever answers for an image has the card for each call of it, and not in between,
//! because the one who asked can want files of the card too before the next one.

use core::cell::{Cell, RefCell};
use core::future::Future;
use core::ops::DerefMut;
use core::str;
use core::task::{Context, Poll};

use oxiflipper_storage::{Act, BLOCK, Block, Blocks, Error, Fault, File, Storage};

use super::desk::Round;
use crate::{Ask, Card, Clock, DeskOf, Path, Sheet, Slot};

/// The slot for one disk image. What is asked of it as a [`Card`] is about the files of the image that is in it, where each
/// path begins as on the card. A job uses it through [`open_image`].
pub trait Images: Card {
    /// The next [`Ask::Mount`] is for this one.
    fn put(&self, image: Path<'_>);
}

/// Opens an image. From then on its files are what is asked for of `images`, until [`close_image`].
///
/// When whoever opened it goes away without closing it, the image is as a card that was pulled out, and the next one that is
/// opened takes its place.
pub async fn open_image(images: &dyn Images, image: Path<'_>) -> Result<(), Error> {
    images.put(image);
    Slot::new(images).mount().await.map(|_| ())
}

/// Closes the image that is open, with all that was written.
pub async fn close_image(images: &dyn Images) -> Result<(), Error> {
    Slot::new(images).unmount().await
}

/// The slot itself. It is answered by [`serve_image`].
#[derive(Default)]
pub struct ImageSlot<'s> {
    desk: DeskOf<'s>,
    inside: Inside,
}

/// What is in the slot.
#[derive(Default)]
struct Inside {
    path: Cell<Name>,
    /// Why the card did not do what the image needed. The file system of the image only knows that a block did not come,
    /// and whoever asked has to hear when the card is in use and the image is fine.
    refusal: Cell<Option<Error>>,
}

#[derive(Clone, Copy)]
struct Name {
    bytes: [u8; Path::LONGEST],
    length: usize,
}

impl Default for Name {
    fn default() -> Self {
        Self { bytes: [0; Path::LONGEST], length: 0 }
    }
}

impl<'s> ImageSlot<'s> {
    pub const fn new() -> Self {
        let path = Cell::new(Name { bytes: [0; Path::LONGEST], length: 0 });
        Self { desk: DeskOf::new(), inside: Inside { path, refusal: Cell::new(None) } }
    }
}

/// Answers what is asked of the image in a slot, as [`serve`] does for the card, for as long as it is polled. `lend` waits
/// for a turn with the card, or says why there is none. The code of the storage is the one of a card `B`.
pub async fn serve_image<'s, B, C, L>(
    slot: &ImageSlot<'s>,
    lend: impl AsyncFn() -> Result<L, Error>,
    sheet: &'s Sheet,
    clock: &dyn Clock,
) -> !
where
    B: Blocks,
    C: Blocks,
    L: DerefMut<Target = Storage<C>>,
{
    let card = RefCell::new(None);
    let image = Image { slot: &slot.inside, card: &card, file: None };
    let mut storage = Storage::new(Disk::<B>::Image(image));
    let desks = [&slot.desk];
    let mut round = Round::new(&desks, sheet, clock);
    loop {
        let next = round.next().await;
        match lend().await {
            Ok(mut lent) => {
                // A part of an answer is of no use to an image.
                lent.in_pieces(false);
                card.replace(Some(lent));
                round.go(&mut storage, next, false).await;
                card.take();
            }
            Err(error) => round.refuse(next, error),
        }
    }
}

impl Card for ImageSlot<'_> {
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>, opened: Option<&mut File>) -> Poll<Result<(), Error>> {
        self.desk.poll_ask(cx, ask, opened).map(|answer| {
            let refusal = self.inside.refusal.take();
            answer.map_err(|error| refusal.unwrap_or(error))
        })
    }

    fn give_up(&self) {
        self.desk.give_up();
    }
}

impl Images for ImageSlot<'_> {
    fn put(&self, image: Path<'_>) {
        let mut name = Name::default();
        name.length = image.write(&mut name.bytes);
        self.inside.path.set(name);
    }
}

/// The card, which is there for one act of an image at a time. It waits for the card where it is.
trait Lender {
    fn act(&self, act: Act<'_>) -> Result<(), Error>;
}

impl<B: Blocks, L: DerefMut<Target = Storage<B>>> Lender for RefCell<Option<L>> {
    fn act(&self, act: Act<'_>) -> Result<(), Error> {
        self.borrow_mut().as_mut().ok_or(Error::InUse)?.plain().act(act)
    }
}

/// The blocks of a disk image. It never gets longer or shorter.
pub struct Image<'a> {
    slot: &'a Inside,
    card: &'a dyn Lender,
    file: Option<File>,
}

const SIZE: u64 = BLOCK as u64;

impl Inside {
    fn fault(&self, error: Error) -> Fault {
        match error {
            Error::Gone | Error::Changed => Fault::Gone,
            // The card does not work in pieces for this.
            Error::Unfinished => Fault::Stopped,
            error => {
                self.refusal.set(Some(error));
                Fault::Damaged
            }
        }
    }
}

/// Each goes to the card through a pointer, and is a function of its own, because `cargo budget` knows by these that the
/// stack gets a call of the card on top of one of the image.
impl<'a> Blocks for Image<'a> {
    #[inline(never)]
    fn start(&mut self) -> Result<(), Fault> {
        self.file = None;
        let Name { bytes, length } = self.slot.path.get();
        let path = str::from_utf8(&bytes[..length]).map_err(|_| Fault::Damaged)?;
        let file = self.file.insert(File::NONE);
        self.card.act(Act::Open(path, file)).map_err(|error| self.slot.fault(error))
    }

    fn count(&self) -> u32 {
        self.file.as_ref().map_or(0, |file| (file.size() / SIZE).min(u32::MAX.into()) as u32)
    }

    #[inline(never)]
    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        let file = self.file.as_mut().ok_or(Fault::Gone)?;
        let into = into.as_flattened_mut();
        let (mut count, length) = (0, into.len());
        let read = Act::Read(file, u64::from(first) * SIZE, into, &mut count);
        self.card.act(read).map_err(|error| self.slot.fault(error))?;
        if count < length { Err(Fault::Damaged) } else { Ok(()) }
    }

    #[inline(never)]
    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        let count = self.count();
        let file = self.file.as_mut().ok_or(Fault::Gone)?;
        if u64::from(first) + from.len() as u64 > count.into() {
            return Err(Fault::Damaged);
        }
        let (mut at, mut bytes) = (u64::from(first) * SIZE, from.as_flattened());
        while !bytes.is_empty() {
            let mut count = 0;
            self.card.act(Act::Write(file, at, bytes, &mut count)).map_err(|error| self.slot.fault(error))?;
            at += count as u64;
            bytes = bytes.get(count..).unwrap_or_default();
        }
        Ok(())
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        let all = self.count();
        let file = self.file.as_mut().ok_or(Fault::Gone)?;
        if first.checked_add(count).is_none_or(|end| end > all) {
            return Err(Fault::Damaged);
        }
        let clear = Act::Clear(file, u64::from(first) * SIZE, u64::from(count) * SIZE);
        self.card.act(clear).map_err(|error| self.slot.fault(error))
    }
}

/// A card, or an image on it. The code of a storage is there once for each kind of blocks, so one that has both has this
/// kind for the two.
pub enum Disk<'a, B> {
    Card(B),
    Image(Image<'a>),
}

impl<B> Disk<'_, B> {
    pub const fn card(&self) -> Option<&B> {
        match self {
            Self::Card(card) => Some(card),
            Self::Image(_) => None,
        }
    }
}

impl<'a, B: Blocks> Blocks for Disk<'a, B> {
    fn run(work: &mut dyn FnMut()) -> impl Future<Output = ()> {
        B::run(work)
    }

    fn start(&mut self) -> Result<(), Fault> {
        match self {
            Self::Card(card) => card.start(),
            Self::Image(image) => image.start(),
        }
    }

    fn count(&self) -> u32 {
        match self {
            Self::Card(card) => card.count(),
            Self::Image(image) => image.count(),
        }
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        match self {
            Self::Card(card) => card.read(first, into),
            Self::Image(image) => image.read(first, into),
        }
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        match self {
            Self::Card(card) => card.write(first, from),
            Self::Image(image) => image.write(first, from),
        }
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        match self {
            Self::Card(card) => card.zero(first, count),
            Self::Image(image) => image.zero(first, count),
        }
    }
}
