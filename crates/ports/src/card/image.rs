// SPDX-License-Identifier: GPL-3.0-only

//! A disk image, which is a card of its own in a file of the card. Its files need the same code as those of the card, so
//! no job brings a second copy along. Whoever answers for an image has the card for each call of it, and not in between,
//! because the one who asked can want files of the card too before the next one.

use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::ops::DerefMut;
use core::pin::pin;
use core::str;
use core::task::{Context, Poll};

use oxiflipper_storage::{BLOCK, Block, Blocks, Error, Fault, File, Storage};

use crate::{Answer, Ask, Card, Clock, DeskOf, Path, Sheet, Slot, WakerSlot, serve};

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
    let loan = Loan::new();
    let storage = RefCell::new(Storage::new(Disk::<B>::Image(Image { slot: &slot.inside, card: &loan, file: None })));
    let desks = [&slot.desk];
    let mut answers = pin!(serve(async || storage.borrow_mut(), &desks, sheet, clock));
    let mut loans = pin!(loan.bring(lend));
    poll_fn(|cx| {
        let polled = answers.as_mut().poll(cx);
        _ = loans.as_mut().poll(cx);
        polled
    })
    .await
}

impl Card for ImageSlot<'_> {
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Error>> {
        self.desk.poll_ask(cx, ask).map(|answer| {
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

/// The card, for one call of an image at a time.
trait Lender {
    fn poll_lend(&self, cx: &mut Context<'_>) -> Poll<Result<(), Error>>;
    fn take_back(&self);
    /// These wait for the card where they are, and it is lent.
    fn open(&self, path: &str) -> Result<File, Error>;
    fn read(&self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error>;
    fn write(&self, file: &mut File, at: u64, bytes: &[u8]) -> Result<(), Error>;
}

/// Between a call of the image and who waits for a turn with the card for it.
struct Loan<L> {
    /// Somebody waits for it, and it is not lent yet.
    is_wanted: Cell<bool>,
    /// A call that waits for the card has this in use, so nobody else may look at it then.
    card: RefCell<Option<Result<L, Error>>>,
    /// Who wants it.
    asker: WakerSlot,
    lender: WakerSlot,
}

impl<L> Loan<L> {
    const fn new() -> Self {
        Self {
            is_wanted: Cell::new(false),
            card: RefCell::new(None),
            asker: WakerSlot::new(),
            lender: WakerSlot::new(),
        }
    }

    async fn bring(&self, lend: impl AsyncFn() -> Result<L, Error>) -> ! {
        loop {
            poll_fn(|cx| {
                self.lender.register(cx.waker());
                if self.is_wanted.get() { Poll::Ready(()) } else { Poll::Pending }
            })
            .await;
            let card = lend().await;
            if self.is_wanted.replace(false) {
                *self.card.borrow_mut() = Some(card);
                self.asker.wake();
            }
        }
    }
}

impl<B: Blocks, L: DerefMut<Target = Storage<B>>> Loan<L> {
    fn with<T>(&self, work: impl FnOnce(&mut Storage<B>) -> Result<T, Error>) -> Result<T, Error> {
        match &mut *self.card.borrow_mut() {
            Some(Ok(card)) => {
                // A part of an answer is of no use to an image.
                card.in_pieces(false);
                work(card)
            }
            Some(Err(error)) => Err(*error),
            None => Err(Error::InUse),
        }
    }
}

impl<B: Blocks, L: DerefMut<Target = Storage<B>>> Lender for Loan<L> {
    fn poll_lend(&self, cx: &mut Context<'_>) -> Poll<Result<(), Error>> {
        self.asker.register(cx.waker());
        if let Some(card) = &*self.card.borrow() {
            return Poll::Ready(card.as_ref().map(|_| ()).map_err(|error| *error));
        }
        if !self.is_wanted.replace(true) {
            self.lender.wake();
        }
        Poll::Pending
    }

    fn take_back(&self) {
        self.is_wanted.set(false);
        self.card.borrow_mut().take();
    }

    fn open(&self, path: &str) -> Result<File, Error> {
        self.with(|card| card.plain().open(path))
    }

    fn read(&self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.with(|card| card.plain().read(file, at, into))
    }

    fn write(&self, file: &mut File, at: u64, bytes: &[u8]) -> Result<(), Error> {
        let (mut at, mut bytes) = (at, bytes);
        self.with(|card| {
            while !bytes.is_empty() {
                let count = card.plain().write(file, at, bytes)?;
                at += count as u64;
                bytes = &bytes[count..];
            }
            Ok(())
        })
    }
}

/// The card is lent until this is dropped.
struct Lent<'a>(&'a dyn Lender);

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        self.0.take_back();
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
    fn lend(&self) -> impl Future<Output = Result<impl Sized + use<'a>, Error>> + use<'a> {
        let card = self.card;
        async move {
            let lent = Lent(card);
            poll_fn(|cx| card.poll_lend(cx)).await?;
            Ok(lent)
        }
    }

    #[inline(never)]
    fn start(&mut self) -> Result<(), Fault> {
        self.file = None;
        let Name { bytes, length } = self.slot.path.get();
        let path = str::from_utf8(&bytes[..length]).map_err(|_| Fault::Damaged)?;
        self.file = Some(self.card.open(path).map_err(|error| self.slot.fault(error))?);
        Ok(())
    }

    fn count(&self) -> u32 {
        self.file.as_ref().map_or(0, |file| (file.size() / SIZE).min(u32::MAX.into()) as u32)
    }

    #[inline(never)]
    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        let file = self.file.as_mut().ok_or(Fault::Gone)?;
        let into = into.as_flattened_mut();
        let count = self.card.read(file, u64::from(first) * SIZE, into).map_err(|error| self.slot.fault(error))?;
        if count < into.len() { Err(Fault::Damaged) } else { Ok(()) }
    }

    #[inline(never)]
    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        let count = self.count();
        let file = self.file.as_mut().ok_or(Fault::Gone)?;
        if u64::from(first) + from.len() as u64 > count.into() {
            return Err(Fault::Damaged);
        }
        self.card.write(file, u64::from(first) * SIZE, from.as_flattened()).map_err(|error| self.slot.fault(error))
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        for block in first..first.saturating_add(count) {
            self.write(block, &[[0; BLOCK]])?;
        }
        Ok(())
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
    fn run<T>(work: impl FnOnce() -> T) -> impl Future<Output = T> {
        B::run(work)
    }

    fn lend(&self) -> impl Future<Output = Result<impl Sized + use<'a, B>, Error>> + use<'a, B> {
        let (card, image) = match self {
            Self::Card(card) => (Some(card.lend()), None),
            Self::Image(image) => (None, Some(image.lend())),
        };
        async {
            Ok(match (card, image) {
                (Some(card), _) => (Some(card.await?), None),
                (_, Some(image)) => (None, Some(image.await?)),
                (None, None) => (None, None),
            })
        }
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
