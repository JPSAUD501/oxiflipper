// SPDX-License-Identifier: GPL-3.0-only

use core::alloc::Layout;

use oxiflipper_calls::{Card, DESK, LONGEST_CARD, OLDEST, VERSION};
use oxiflipper_hash::Sha256;
use oxiflipper_kit::Rights;
use oxiflipper_modules::{Bytes, Mover, Unfilled, fill};
use oxiflipper_stays::Stays;

use crate::{
    cage::Placed,
    cover::grain,
    shipped::{List, Shelf},
};

/// How a package starts. The last byte is the version of the file format, and goes up when a firmware that only knows this
/// one could not read it.
const MARK: [u8; 8] = *b"OXIAPP\0\x01";
/// How the apps for other firmwares start.
const ELF: [u8; 4] = *b"\x7FELF";
/// The most of a file that is on the stack at once.
const PIECE: usize = 128;
/// What the core puts there as the app starts takes 104 bytes.
const LEAST_STACK: u32 = 512;

/// The start of a package. After it come the card, the code, the data, the [moves](oxiflipper_modules::Moves), and the
/// [`List`] of the files that come with the app and those files, with nothing between them. What comes after those is not
/// looked at: there is the place for a signature.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Head {
    /// The version of `oxiflipper-calls` that the app was built with.
    pub calls: u16,
    /// How long the [`Card`] is.
    pub card: u16,
    pub sizes: Sizes,
    /// How long the [`List`] is, or 0 when no files come with the app.
    pub list: u32,
    /// By SHA-256, of all the rest: what is before it, and what comes after it up to the end of the list, which has the
    /// hash of the files.
    pub hash: [u8; 32],
}

/// In bytes, and all of them multiples of 8 but the last.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sizes {
    /// With what never changes. It begins with the first instruction.
    pub code: u32,
    pub stack: u32,
    /// What starts with a value.
    pub data: u32,
    /// What starts as zeros.
    pub zeros: u32,
    pub moves: u32,
}

/// Why a package does not run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal<E> {
    /// The file is something else.
    NotAnApp,
    /// It is an app for another firmware, a `.fap`.
    OtherFirmware,
    /// It needs a newer Oxiflipper.
    TooNew,
    /// It has to be made again: this firmware does not know its calls any more.
    TooOld,
    /// The file ends too early, as when it was not copied to its end.
    Cut,
    /// The file is not as it was made.
    Changed,
    /// The person did not allow this file. It may be a newer one of an app that they did allow.
    NotAllowed,
    /// There is not enough memory for it beside what is open, or on any Flipper.
    NoRoom,
    /// The file could not be read.
    Unread(E),
}

impl<E> From<Unfilled<E>> for Refusal<E> {
    fn from(unfilled: Unfilled<E>) -> Self {
        match unfilled {
            Unfilled::Cut => Self::Cut,
            Unfilled::Unread(error) => Self::Unread(error),
        }
    }
}

impl Sizes {
    /// Where the parts are once it is in memory, how much that takes and what it starts at a multiple of. The packer goes
    /// by this too, so it is a part of the format.
    ///
    /// The stack is the lowest of what the app may write, so when it is full it runs into what cannot be written, and not
    /// into the app's own data. It also gets what the memory protection cannot leave out.
    pub fn place(&self) -> Option<(Placed, Layout)> {
        let all_data = [self.stack, DESK as u32, self.data, self.zeros].into_iter().try_fold(0, u32::checked_add)?;
        let (for_code, for_data) = (grain(self.code)?, grain(all_data)?);
        let code = 0..self.code.next_multiple_of(for_code);
        let start = code.end.next_multiple_of(for_data);
        let data = start..start + all_data.next_multiple_of(for_data);
        let desk = data.end - self.zeros - self.data - DESK as u32;
        let layout = Layout::from_size_align(data.end as usize, for_code.max(for_data) as usize).ok()?;
        Some((Placed { entry: 1, code, stack: data.start..desk, desk: desk..desk + DESK as u32, data }, layout))
    }
}

impl Head {
    pub const LENGTH: usize = 68;
    /// How much of it the hash is of, which comes behind that.
    pub const HASHED: usize = 36;

    pub fn write(&self) -> [u8; Self::LENGTH] {
        let Sizes { code, stack, data, zeros, moves } = self.sizes;
        let mut head = [0; Self::LENGTH];
        let numbers = [u32::from(self.calls) | u32::from(self.card) << 16, code, stack, data, zeros, moves, self.list];
        head[..MARK.len()].copy_from_slice(&MARK);
        for (place, number) in head[MARK.len()..].as_chunks_mut().0.iter_mut().zip(numbers) {
            *place = number.to_le_bytes();
        }
        head[Self::HASHED..].copy_from_slice(&self.hash);
        head
    }

    fn read<E>(head: &[u8; Self::LENGTH]) -> Result<Self, Refusal<E>> {
        let (mark, format) = (&head[..7], head[7]);
        if mark != &MARK[..7] {
            return Err(Refusal::NotAnApp);
        }
        if format != MARK[7] {
            return Err(Refusal::TooNew);
        }
        let mut hash = [0; 32];
        hash.copy_from_slice(&head[Self::HASHED..]);
        let mut numbers = head[MARK.len()..].as_chunks().0.iter().map(|bytes| u32::from_le_bytes(*bytes));
        let mut number = || numbers.next().unwrap_or_default();
        let first = number();
        let sizes = Sizes { code: number(), stack: number(), data: number(), zeros: number(), moves: number() };
        let head = Self { calls: first as u16, card: (first >> 16) as u16, sizes, list: number(), hash };
        if head.calls > VERSION {
            return Err(Refusal::TooNew);
        }
        if head.calls < OLDEST {
            return Err(Refusal::TooOld);
        }
        let is_whole = [sizes.code, sizes.stack, sizes.data, sizes.zeros].into_iter().all(|size| size % 8 == 0);
        let is_right = is_whole
            && sizes.moves.is_multiple_of(2)
            && sizes.code > 0
            && sizes.stack >= LEAST_STACK
            && (head.list == 0 || head.list as usize >= List::LENGTH)
            && usize::from(head.card) <= LONGEST_CARD;
        if is_right { Ok(head) } else { Err(Refusal::Changed) }
    }

    /// Reads it from the start of a file.
    async fn next<B: Bytes>(file: &mut B, hash: &mut Sha256) -> Result<Self, Refusal<B::Error>> {
        let mut head = [0; Self::LENGTH];
        // The first four bytes tell what it is, also of a file that has no more.
        fill(file, &mut head[..4], hash).await.map_err(|unfilled| match unfilled {
            Unfilled::Cut => Refusal::NotAnApp,
            unfilled => unfilled.into(),
        })?;
        if head.starts_with(&ELF) {
            return Err(Refusal::OtherFirmware);
        }
        if head[..4] != MARK[..4] {
            return Err(Refusal::NotAnApp);
        }
        fill(file, &mut head[4..Self::HASHED], hash).await?;
        fill(file, &mut head[Self::HASHED..], &mut Sha256::new()).await?;
        Self::read(&head)
    }
}

/// What a file says about the app in it. Nobody knows yet whether it is true, or whether the rest of the file is there.
/// It is enough for a list.
#[derive(Clone, Copy)]
pub struct Package<'a> {
    pub card: Card<'a>,
    head: Head,
    layout: Layout,
}

impl<'a> Package<'a> {
    pub async fn look<B: Bytes>(file: &mut B, room: &'a mut [u8; LONGEST_CARD]) -> Result<Self, Refusal<B::Error>> {
        Self::next(file, room, &mut Sha256::new()).await
    }

    async fn next<B: Bytes>(
        file: &mut B,
        room: &'a mut [u8; LONGEST_CARD],
        hash: &mut Sha256,
    ) -> Result<Self, Refusal<B::Error>> {
        let head = Head::next(file, hash).await?;
        let card = &mut room[..head.card.into()];
        fill(file, card, hash).await?;
        let card = Card::read(card).map_err(|_| Refusal::Changed)?;
        let (_, layout) = head.sizes.place().ok_or(Refusal::NoRoom)?;
        Ok(Self { card, head, layout })
    }

    /// Whether this is the file that the person allowed, as far as its start says it. [`load`] looks at all of it.
    pub fn is(&self, allowed: &Allowed) -> bool {
        self.head.hash == allowed.hash
    }

    /// The memory that it takes while it is open.
    pub fn memory(&self) -> Layout {
        self.layout
    }

    /// Where the files are that come with the app, for [`Home::with_shipped`](crate::Home::with_shipped).
    pub fn shelf(&self) -> Option<Shelf> {
        let Head { card, sizes: Sizes { code, data, moves, .. }, list, .. } = self.head;
        let start = Head::LENGTH as u64 + u64::from(card) + [code, data, moves].map(u64::from).iter().sum::<u64>();
        (list > 0).then(|| Shelf(start..start + u64::from(list)))
    }
}

/// A package that is as it was made, down to the last bit. That says nothing about who made it: anyone can make a whole one.
/// Nobody signs packages yet, so the maker of each is unknown, and it is up to the person.
#[derive(Clone, Copy)]
pub struct Checked<'a>(Package<'a>);

impl<'a> Checked<'a> {
    /// Reads all of it, from its start on.
    pub async fn new<B: Bytes>(file: &mut B, room: &'a mut [u8; LONGEST_CARD]) -> Result<Self, Refusal<B::Error>> {
        let mut hash = Sha256::new();
        let package = Package::next(file, room, &mut hash).await?;
        let Sizes { code, data, moves, .. } = package.head.sizes;
        skip(file, u64::from(code) + u64::from(data) + u64::from(moves), &mut hash).await?;
        let mut files = None;
        if package.head.list > 0 {
            let mut list = [0; List::LENGTH];
            fill(file, &mut list, &mut hash).await?;
            skip(file, u64::from(package.head.list) - List::LENGTH as u64, &mut hash).await?;
            files = Some(List::read(&list));
        }
        // It is not read any further when this is wrong, because then nobody knows how much there is.
        if hash.finish() != package.head.hash {
            return Err(Refusal::Changed);
        }
        if let Some(List { bytes, hash }) = files {
            let mut found = Sha256::new();
            skip(file, bytes.into(), &mut found).await?;
            if found.finish() != hash {
                return Err(Refusal::Changed);
            }
        }
        Ok(Self(package))
    }

    pub fn package(&self) -> &Package<'a> {
        &self.0
    }

    /// The person was asked on the device and said yes, to the app and to these of the rights that it asks for.
    ///
    /// `before` is what they allowed before of the same app: this very file with other rights, or one that they said this
    /// is a newer version of. Only then does it get the key that the one before had. A name, an id or a folder that is the
    /// same says nothing, because anybody can write it into a package.
    pub fn allow(&self, rights: Rights, before: Option<&Allowed>) -> Allowed {
        let hash = self.0.head.hash;
        Allowed { hash, first: before.map_or(hash, |before| before.first), rights: rights.and(self.0.card.rights) }
    }
}

/// What a person allowed: this very file, and what it may do. Another version of the same app is another file, so the person
/// is asked again.
///
/// An app never gets the right to send. That takes a key for each signal, which only the firmware sees.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Allowed {
    hash: [u8; 32],
    /// The hash of the first file of this app that they allowed. Its key is made from this.
    first: [u8; 32],
    rights: Rights,
}

// The rights are bits, and the rest is bytes.
impl Stays for Allowed {}

impl Allowed {
    pub const LENGTH: usize = 66;

    pub fn rights(&self) -> Rights {
        self.rights
    }

    pub(crate) fn first(&self) -> &[u8; 32] {
        &self.first
    }

    /// As it is kept, so that the person is asked once. Whoever keeps it does so where no app and no program can write, or
    /// with a sum that takes [`Secret::list_key`](crate::Secret::list_key).
    pub fn to_bytes(self) -> [u8; Self::LENGTH] {
        let mut bytes = [0; Self::LENGTH];
        bytes[..32].copy_from_slice(&self.hash);
        bytes[32..64].copy_from_slice(&self.first);
        bytes[64..].copy_from_slice(&self.rights.bits().to_le_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8; Self::LENGTH]) -> Option<Self> {
        let (hash, rest) = bytes.split_first_chunk()?;
        let (first, rights) = rest.split_first_chunk()?;
        Some(Self {
            hash: *hash,
            first: *first,
            rights: Rights::from_bits(u16::from_le_bytes(rights.try_into().ok()?))?,
        })
    }
}

/// Goes on by this much, and adds it to the hash.
async fn skip<B: Bytes>(file: &mut B, bytes: u64, hash: &mut Sha256) -> Result<(), Refusal<B::Error>> {
    let (mut piece, mut left) = ([0; PIECE], bytes);
    while left > 0 {
        let piece = &mut piece[..left.min(PIECE as u64) as usize];
        fill(file, piece, hash).await?;
        left -= piece.len() as u64;
    }
    Ok(())
}

/// Puts an app in memory. Every byte is one that the person allowed when this is `Ok`, and until then none of it may run.
/// Everything else gets its turn while it reads, and it can be dropped there. The files that come with the app are not read
/// again: they are only for the app, as any file of its own.
///
/// `into` is what [`Package::memory`] asks for, and `base` is the address of the first byte.
pub async fn load<B: Bytes>(
    file: &mut B,
    allowed: &Allowed,
    into: &mut [u8],
    base: u32,
) -> Result<Placed, Refusal<B::Error>> {
    let mut hash = Sha256::new();
    let head = Head::next(file, &mut hash).await?;
    if head.hash != allowed.hash {
        return Err(Refusal::NotAllowed);
    }
    let Sizes { code, data, moves, .. } = head.sizes;
    let (placed, layout) = head.sizes.place().ok_or(Refusal::NoRoom)?;
    let into = into.get_mut(..layout.size()).ok_or(Refusal::NoRoom)?;
    // Nothing of whoever had the memory before is there for the app to find.
    into.fill(0);

    let mut piece = [0; PIECE];
    skip(file, head.card.into(), &mut hash).await?;
    fill(file, &mut into[..code as usize], &mut hash).await?;
    fill(file, &mut into[placed.desk.end as usize..][..data as usize], &mut hash).await?;
    // The firmware lends an app nothing of its own.
    let mut mover = Mover::new(base, |_| None);
    let mut is_right = true;
    let mut left = moves as usize;
    while left > 0 {
        let piece = &mut piece[..left.min(PIECE)];
        fill(file, piece, &mut hash).await?;
        for word in piece.as_chunks().0 {
            is_right &= mover.feed(u16::from_le_bytes(*word), into).is_ok();
        }
        left -= piece.len();
    }
    skip(file, head.list.into(), &mut hash).await?;
    if is_right && mover.is_done() && hash.finish() == head.hash { Ok(placed) } else { Err(Refusal::Changed) }
}
