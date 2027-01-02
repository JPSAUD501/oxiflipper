// SPDX-License-Identifier: GPL-3.0-only

//! What is asked of the card. Every question is one flat record, whatever it is about, and everybody waits for the answer
//! with the same future. It asks again for the next part of something long, so who asks has no loop for it.

use core::marker::PhantomData;
use core::ops::{ControlFlow, Range};
use core::pin::Pin;
use core::task::{Context, Poll, ready};

use oxiflipper_storage::{Error, File, Info, Place, Space, Stamp, System};

use crate::{Card, Folder, Path};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Open,
    Create,
    Stat,
    List,
    Read,
    Write,
    Shorten,
    Lengthen,
    MakeFolder,
    Delete,
    Rename,
    Replace,
    Save,
    Append,
    Copy,
    Keep,
    Finish,
    Mount,
    Unmount,
    Space,
}

/// What a folder has.
#[derive(Clone, Copy, Debug)]
pub struct Listed<'a> {
    pub name: &'a str,
    /// The name is longer than a path can be. This is its start, and it cannot be opened by it.
    pub is_cut: bool,
    pub info: Info,
    /// To start a list with this one.
    pub place: Place,
}

/// What goes over a desk in parts.
pub(super) enum With<'a> {
    Nothing,
    Into(&'a mut [u8]),
    From(&'a [u8]),
    /// Gets what was read, or the room for what is to be written, and says how much of it that was. Less than all is the end.
    Each(&'a mut dyn FnMut(&mut [u8]) -> usize),
    Listed(&'a mut dyn FnMut(Listed<'_>) -> ControlFlow<()>),
}

/// A question to the card, and then its answer. [`Files`](crate::Files) and [`Saving`](crate::Saving) say what there is to
/// ask.
pub struct Ask<'a> {
    pub(super) kind: Kind,
    pub(super) path: Path<'a>,
    /// The other name.
    pub(super) to: Path<'a>,
    pub(super) file: Option<&'a mut File>,
    /// A place in the file or in the list, or a size. In the answer it is how far it came.
    pub(super) at: u64,
    /// Where a copy ends. In the answer it is the second number that it has.
    pub(super) end: u64,
    pub(super) with: With<'a>,
    /// How many bytes went over by now.
    pub(super) count: usize,
    /// Gets how much there is of the file that is being saved.
    pub(super) total: Option<&'a mut u64>,
}

/// The place of a list that is at its end.
pub(super) const NO_PLACE: u64 = u64::MAX;

impl<'a> Ask<'a> {
    pub(super) const fn new(kind: Kind) -> Self {
        let nowhere = Folder::CARD.itself();
        let (file, with, total) = (None, With::Nothing, None);
        Self { kind, path: nowhere, to: nowhere, file, at: 0, end: 0, with, count: 0, total }
    }

    pub(super) const fn about(kind: Kind, path: Path<'a>) -> Self {
        let mut ask = Self::new(kind);
        ask.path = path;
        ask
    }

    pub(super) const fn of(kind: Kind, file: &'a mut File, at: u64) -> Self {
        let mut ask = Self::new(kind);
        (ask.file, ask.at) = (Some(file), at);
        ask
    }

    pub(super) const fn read(file: &'a mut File, at: u64, with: With<'a>) -> Self {
        let mut ask = Self::of(Kind::Read, file, at);
        ask.with = with;
        ask
    }

    pub(super) const fn write(file: &'a mut File, at: u64, bytes: &'a [u8]) -> Self {
        let mut ask = Self::of(Kind::Write, file, at);
        ask.with = With::From(bytes);
        ask
    }

    pub(super) const fn append(with: With<'a>, total: Option<&'a mut u64>) -> Self {
        let mut ask = Self::new(Kind::Append);
        (ask.with, ask.total) = (with, total);
        ask
    }

    pub(super) const fn copy(file: &'a mut File, range: Range<u64>, total: Option<&'a mut u64>) -> Self {
        let mut ask = Self::of(Kind::Copy, file, range.start);
        (ask.end, ask.total) = (range.end, total);
        ask
    }

    pub(super) const fn list(
        folder: Path<'a>,
        from: Place,
        each: &'a mut dyn FnMut(Listed<'_>) -> ControlFlow<()>,
    ) -> Self {
        let mut ask = Self::about(Kind::List, folder);
        (ask.at, ask.with) = (from.number() as u64, With::Listed(each));
        ask
    }

    pub(super) const fn move_to(kind: Kind, from: Path<'a>, to: Path<'a>) -> Self {
        let mut ask = Self::about(kind, from);
        ask.to = to;
        ask
    }
}

/// What somebody wants to know, from a question that was answered.
pub trait Found: Sized {
    fn found(ask: &Ask<'_>) -> Self;
}

impl Found for () {
    fn found(_: &Ask<'_>) -> Self {}
}

/// How many bytes went over.
impl Found for usize {
    fn found(ask: &Ask<'_>) -> Self {
        ask.count
    }
}

impl Found for u64 {
    fn found(ask: &Ask<'_>) -> Self {
        ask.at
    }
}

impl Found for Option<Place> {
    fn found(ask: &Ask<'_>) -> Self {
        (ask.at != NO_PLACE).then(|| Place::at(ask.at as u32))
    }
}

impl Found for Info {
    fn found(ask: &Ask<'_>) -> Self {
        info_of([ask.at, ask.end])
    }
}

impl Found for Space {
    fn found(ask: &Ask<'_>) -> Self {
        Self { total: ask.at, free: ask.end }
    }
}

impl Found for System {
    fn found(ask: &Ask<'_>) -> Self {
        [Self::Fat12, Self::Fat16, Self::Fat32, Self::ExFat][ask.at as usize % 4]
    }
}

/// What there is to know about a file as two numbers, its size and the rest. Of that one the last 16 bits are free.
pub(super) fn numbers_of(info: &Info) -> [u64; 2] {
    let Info { is_folder, is_read_only, is_hidden, size, modified } = *info;
    let has = u64::from(is_folder) | u64::from(is_read_only) << 1 | u64::from(is_hidden) << 2;
    [size, u64::from(modified.packed()) | has << 32]
}

pub(super) fn info_of([size, rest]: [u64; 2]) -> Info {
    let has = |flag: u64| rest >> (32 + flag) & 1 != 0;
    let modified = Stamp::unpacked(rest as u32);
    Info { is_folder: has(0), is_read_only: has(1), is_hidden: has(2), size, modified }
}

/// A question on its way, whatever it is about. When this is dropped before the answer, it is taken back.
pub(super) struct Asked<'a> {
    card: &'a dyn Card,
    pub ask: Ask<'a>,
    is_open: bool,
}

impl<'a> Asked<'a> {
    pub const fn new(card: &'a dyn Card, ask: Ask<'a>) -> Self {
        Self { card, ask, is_open: false }
    }

    #[inline(never)]
    pub fn poll(&mut self, cx: &mut Context<'_>, opened: Option<&mut File>) -> Poll<Result<(), Error>> {
        self.is_open = true;
        let answer = ready!(self.card.poll_ask(cx, &mut self.ask, opened));
        self.is_open = false;
        Poll::Ready(answer)
    }
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        if self.is_open {
            self.card.give_up();
        }
    }
}

/// Waits for what a question finds.
pub struct Waiting<'a, T> {
    asked: Asked<'a>,
    finds: PhantomData<fn() -> T>,
}

impl<'a, T> Waiting<'a, T> {
    pub(super) const fn new(card: &'a dyn Card, ask: Ask<'a>) -> Self {
        Self { asked: Asked::new(card, ask), finds: PhantomData }
    }
}

impl<T: Found> Future for Waiting<'_, T> {
    type Output = Result<T, Error>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let asked = &mut self.get_mut().asked;
        asked.poll(cx, None).map_ok(|()| T::found(&asked.ask))
    }
}

/// The same for a file.
pub struct Opening<'a>(pub(super) Asked<'a>);

impl Future for Opening<'_> {
    type Output = Result<File, Error>;

    #[inline(never)]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut file = File::NONE;
        self.get_mut().0.poll(cx, Some(&mut file)).map_ok(|()| file)
    }
}
