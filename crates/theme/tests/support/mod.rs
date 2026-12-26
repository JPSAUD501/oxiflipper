// SPDX-License-Identifier: GPL-3.0-only

//! A theme that is made here, and a flash that loses its power.

use std::{
    cell::RefCell,
    collections::{BTreeSet, VecDeque},
    rc::Rc,
};

use embassy_futures::{
    select::{Either, select},
    yield_now,
};
use oxiflipper_kept::{NotWritten, PAGE, Pages, Piece, Torn, Writer};
use oxiflipper_ports::{Desk, Files};
use oxiflipper_theme::{Block, Header, Kind, Shelf, Summary, Workshop};

const PIECES: usize = PAGE / size_of::<Piece>();

/// The five pages of the theme. Its clones are the same flash.
#[derive(Clone)]
pub struct Flash(Rc<RefCell<Inside>>);

struct Inside {
    bytes: Vec<u8>,
    /// Pieces that cannot be read.
    torn: BTreeSet<usize>,
    /// The power goes after so many writes and erases.
    left: Option<usize>,
    is_gone: bool,
    changes: usize,
}

impl Flash {
    /// With what another firmware left there.
    pub fn new() -> Self {
        let bytes = (0..Self::COUNT * PAGE).map(|at| (at * 31 / 8) as u8).collect();
        Self(Rc::new(RefCell::new(Inside { bytes, torn: BTreeSet::new(), left: None, is_gone: false, changes: 0 })))
    }

    pub fn cut_after(&self, changes: usize) {
        self.0.borrow_mut().left = Some(changes);
    }

    pub fn is_gone(&self) -> bool {
        self.0.borrow().is_gone
    }

    pub fn restart(&self) {
        let mut inside = self.0.borrow_mut();
        (inside.left, inside.is_gone) = (None, false);
    }

    pub fn changes(&self) -> usize {
        self.0.borrow().changes
    }

    pub fn damage(&self, at: usize) {
        self.0.borrow_mut().bytes[at] ^= 1;
    }
}

impl Inside {
    /// What is being written when the power goes cannot be read after it.
    fn change(&mut self, pieces: std::ops::Range<usize>, set: impl FnOnce(&mut [u8])) -> Result<(), NotWritten> {
        if self.is_gone {
            return Err(NotWritten);
        }
        self.changes += 1;
        if self.left == Some(0) {
            self.is_gone = true;
            self.torn.extend(pieces);
            return Err(NotWritten);
        }
        self.left = self.left.map(|left| left - 1);
        self.torn.retain(|piece| !pieces.contains(piece));
        set(&mut self.bytes[pieces.start * 8..pieces.end * 8]);
        Ok(())
    }
}

impl Pages for Flash {
    const COUNT: usize = 5;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        let inside = self.0.borrow();
        if inside.torn.range(from / 8..(from + into.len()).div_ceil(8)).next().is_some() {
            return Err(Torn);
        }
        into.copy_from_slice(&inside.bytes[from..from + into.len()]);
        Ok(())
    }
}

impl Shelf for Flash {
    fn bytes(&self) -> &'static [u8] {
        self.0.borrow().bytes.clone().leak()
    }
}

impl Writer for Flash {
    type Pages = Self;

    fn pages(&self) -> &Self {
        self
    }

    async fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        self.0.borrow_mut().change(page * PIECES..(page + 1) * PIECES, |bytes| bytes.fill(0xff))?;
        yield_now().await;
        Ok(())
    }

    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        self.0.borrow_mut().change(piece..piece + 1, |place| {
            assert_eq!(*place, [0xff; 8], "piece {piece} is written twice");
            place.copy_from_slice(bytes);
        })?;
        yield_now().await;
        Ok(())
    }
}

/// A device with a card, and a flash that may be written until a job begins whose time counts.
pub struct Bench<'d> {
    pub desk: &'d Desk,
    pub flash: Flash,
    /// After so many changes of the flash, for the first ones who write.
    pub jobs: RefCell<VecDeque<usize>>,
}

impl Workshop for Bench<'_> {
    type Writer = Flash;

    async fn still(&self) {}

    async fn unless_timed<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let Some(changes) = self.jobs.borrow_mut().pop_front() else { return Some(work.await) };
        let job = async {
            while self.flash.changes() < changes {
                yield_now().await;
            }
        };
        if let Either::First(result) = select(work, job).await { Some(result) } else { None }
    }

    async fn with_card<T>(&self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T {
        work(&mut Files::new(self.desk)).await
    }

    async fn writer(&self) -> Result<Flash, NotWritten> {
        Ok(self.flash.clone())
    }
}

/// A letter as a full box, so many dots wide and high, on the line that letters stand on.
#[derive(Clone, Copy)]
pub struct Boxed {
    pub code: u8,
    pub width: u8,
    pub height: u8,
    pub below: u8,
}

/// Letters in the format of u8g2, one dot apart.
pub fn font(letters: &[Boxed]) -> Vec<u8> {
    const RUN: u8 = 8;
    const NUMBER: u8 = 6;
    let mut list = Vec::new();
    let (mut capitals, mut small) = (None, None);
    for Boxed { code, width, height, below } in letters.iter().copied() {
        if code >= b'A' {
            capitals.get_or_insert(list.len());
        }
        if code >= b'a' {
            small.get_or_insert(list.len());
        }
        let mut bits = Vec::new();
        let mut push = |number: u8, count: u8| bits.extend((0..count).map(|at| number >> at & 1));
        for number in [width, height] {
            push(number, NUMBER);
        }
        for signed in [0, -(below as i8), width as i8 + 1] {
            push((signed + (1 << (NUMBER - 1))) as u8, NUMBER);
        }
        if width * height > 0 {
            push(0, RUN);
            push(width * height, RUN);
            push(0, 1);
        }
        let dots =
            bits.chunks(8).map(|bits| bits.iter().rev().fold(0, |byte, bit| byte << 1 | bit)).collect::<Vec<_>>();
        list.extend([code, 2 + dots.len() as u8]);
        list.extend(dots);
    }
    let end = list.len();
    list.extend([0, 0]);
    let mut font = vec![letters.len() as u8, 0, RUN, RUN, NUMBER, NUMBER, NUMBER, NUMBER, NUMBER];
    font.resize(17, 0);
    font.extend((capitals.unwrap_or(end) as u16).to_be_bytes());
    font.extend((small.unwrap_or(end) as u16).to_be_bytes());
    font.extend([0, 0]);
    font.extend(list);
    font
}

/// The prepared file of a theme with these letters, and icons that are all dark, by their names and sizes.
pub fn prepared(digest: u32, fonts: &[(&str, Vec<u8>)], icons: &[(&str, u8, u8)]) -> Vec<u8> {
    let summary = Summary { letters: fonts.len() as u8, icons: icons.len() as u8, ..Summary::default() };
    let mut file = Header { summary, digest }.write().to_vec();
    let mut add = |kind, name: &str, bytes: &[u8]| {
        file.extend(Block { kind, name: name.len() as u8, bytes: bytes.len() as u16 }.write());
        file.extend(name.as_bytes());
        file.extend(bytes);
    };
    for (name, font) in fonts {
        add(Kind::Letters, name, font);
    }
    for (name, width, height) in icons {
        let mut icon = vec![*width, *height];
        icon.resize(2 + usize::from(width.div_ceil(8)) * usize::from(*height), 0xff);
        add(Kind::Icon, name, &icon);
    }
    file
}
