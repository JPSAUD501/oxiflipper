// SPDX-License-Identifier: GPL-3.0-only

use core::alloc::Layout;

use oxiflipper_calls::{Card, DESK, LONGEST_CARD, OLDEST, VERSION};
use oxiflipper_hash::Sha256;
use oxiflipper_kit::Rights;
use oxiflipper_modules::Mover;
use oxiflipper_ports::Missed;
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
const PIECE: usize = 256;
/// What the core puts there as the app starts takes 104 bytes.
const LEAST_STACK: u32 = 512;

/// Where a package is read from, from its start on.
pub trait Source {
    /// Writes the bytes that come next at the start of `into`, and says how many. The file is over when it is none.
    fn read(&mut self, into: &mut [u8]) -> Result<usize, Missed>;
}

impl Source for &[u8] {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, Missed> {
        let (now, rest) = self.split_at(self.len().min(into.len()));
        into[..now.len()].copy_from_slice(now);
        *self = rest;
        Ok(now.len())
    }
}

/// A package while it is read, with the hash of what was read until now.
struct Reading<'f> {
    file: &'f mut dyn Source,
    hash: &'f mut Sha256,
}

impl Reading<'_> {
    /// Reads exactly as much as there is room for, and leaves it out of the hash.
    fn take(&mut self, into: &mut [u8]) -> Result<(), Refusal> {
        let mut at = 0;
        while at < into.len() {
            match self.file.read(&mut into[at..]).map_err(Refusal::Unread)? {
                0 => return Err(Refusal::Cut),
                count => at += count,
            }
        }
        Ok(())
    }

    fn fill(&mut self, into: &mut [u8]) -> Result<(), Refusal> {
        self.take(into)?;
        self.hash.update(into);
        Ok(())
    }

    fn skip(&mut self, bytes: u32) -> Result<(), Refusal> {
        let (mut piece, mut left) = ([0; PIECE], bytes as usize);
        while left > 0 {
            let piece = &mut piece[..left.min(PIECE)];
            self.fill(piece)?;
            left -= piece.len();
        }
        Ok(())
    }

    /// Whether that was the hash of all since the last time.
    fn ends_with(&mut self, hash: &[u8; 32]) -> Result<(), Refusal> {
        let found = core::mem::take(self.hash).finish();
        if found == *hash { Ok(()) } else { Err(Refusal::Changed) }
    }
}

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
pub enum Refusal {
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
    Unread(Missed),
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
        let (code, size) = (0..self.code.next_multiple_of(for_code), all_data.next_multiple_of(for_data));
        // It begins where its own regions let it, in what those of the code have too much, as long as it ends after them.
        let start = self.code.next_multiple_of(for_data).max(code.end.saturating_sub(size).next_multiple_of(for_data));
        let data = start..start + size;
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

    fn read(head: &[u8; Self::LENGTH]) -> Result<Self, Refusal> {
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
    fn next(from: &mut Reading<'_>) -> Result<Self, Refusal> {
        let mut head = [0; Self::LENGTH];
        // The first four bytes tell what it is, also of a file that has no more.
        from.fill(&mut head[..4]).map_err(|refusal| match refusal {
            Refusal::Cut => Refusal::NotAnApp,
            refusal => refusal,
        })?;
        if head.starts_with(&ELF) {
            return Err(Refusal::OtherFirmware);
        }
        if head[..4] != MARK[..4] {
            return Err(Refusal::NotAnApp);
        }
        from.fill(&mut head[4..Self::HASHED])?;
        from.take(&mut head[Self::HASHED..])?;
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
    pub fn look(file: &mut dyn Source, room: &'a mut [u8; LONGEST_CARD]) -> Result<Self, Refusal> {
        Self::next(&mut Reading { file, hash: &mut Sha256::new() }, room)
    }

    fn next(from: &mut Reading<'_>, room: &'a mut [u8; LONGEST_CARD]) -> Result<Self, Refusal> {
        let head = Head::next(from)?;
        let card = room.get_mut(..head.card.into()).ok_or(Refusal::Changed)?;
        from.fill(card)?;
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

impl Head {
    /// Reads all that comes after the card, and whether it is as the package was made.
    fn reads_rest(&self, from: &mut Reading<'_>) -> Result<(), Refusal> {
        let Head { sizes: Sizes { code, data, moves, .. }, list, .. } = *self;
        for bytes in [code, data, moves] {
            from.skip(bytes)?;
        }
        let mut files = None;
        if list > 0 {
            let mut start = [0; List::LENGTH];
            from.fill(&mut start)?;
            from.skip(list - List::LENGTH as u32)?;
            files = Some(List::read(&start));
        }
        // It is not read any further when this is wrong, because then nobody knows how much there is.
        from.ends_with(&self.hash)?;
        if let Some(List { bytes, hash }) = files {
            from.skip(bytes)?;
            from.ends_with(&hash)?;
        }
        Ok(())
    }
}

/// A package that is as it was made, down to the last bit. That says nothing about who made it: anyone can make a whole one.
/// Nobody signs packages yet, so the maker of each is unknown, and it is up to the person.
#[derive(Clone, Copy)]
pub struct Checked<'a>(Package<'a>);

impl<'a> Checked<'a> {
    /// Reads all of it, from its start on.
    pub fn new(file: &mut dyn Source, room: &'a mut [u8; LONGEST_CARD]) -> Result<Self, Refusal> {
        let mut hash = Sha256::new();
        let from = &mut Reading { file, hash: &mut hash };
        let checked = Package::next(from, room).map(Self);
        if let Ok(Self(package)) = &checked {
            package.head.reads_rest(from)?;
        }
        checked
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
    /// Of no package, for a place where one comes.
    pub(crate) const NOTHING: Self = Self { hash: [0; 32], first: [0; 32], rights: Rights::NONE };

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

/// An app on its way to memory. Every byte is one that the person allowed once [`go_on`](Self::go_on) says that it is there,
/// and until then none of it may run. The files that come with the app are not read again: they are only for the app, as any
/// file of its own.
pub struct Loading {
    hash: Sha256,
    head: Head,
    placed: Placed,
    /// The firmware lends an app nothing of its own.
    mover: Mover<'static>,
    is_right: bool,
    /// Which of the [parts](Self::parts) comes next, and how much of it is there.
    part: usize,
    at: u32,
}

impl Loading {
    /// `into` is what [`Package::memory`] asks for, and `base` is the address of the first byte. It is the same one each time.
    pub fn begin(file: &mut dyn Source, allowed: &Allowed, into: &mut [u8], base: u32) -> Result<Self, Refusal> {
        let mut hash = Sha256::new();
        let head = Head::next(&mut Reading { file, hash: &mut hash })?;
        if head.hash != allowed.hash {
            return Err(Refusal::NotAllowed);
        }
        let (placed, layout) = head.sizes.place().ok_or(Refusal::NoRoom)?;
        let into = into.get_mut(..layout.size()).ok_or(Refusal::NoRoom)?;
        // Nothing of whoever had the memory before is there for the app to find.
        into.fill(0);
        let mover = Mover::new(base, &[]);
        Ok(Self { hash, head, placed, mover, is_right: true, part: 0, at: 0 })
    }

    /// How long each of what comes after the head is, and where it goes.
    fn parts(&self) -> [(u32, Goes); 5] {
        let Head { card, sizes: Sizes { code, data, moves, .. }, list, .. } = self.head;
        [
            (card.into(), Goes::Nowhere),
            (code, Goes::To(0)),
            (data, Goes::To(self.placed.desk.end)),
            (moves, Goes::Moves),
            (list, Goes::Nowhere),
        ]
    }

    /// Goes on by about this many bytes, with a file that is where it was. It gives where everything is once it is all there.
    pub fn go_on(&mut self, file: &mut dyn Source, into: &mut [u8], bytes: u32) -> Result<Option<Placed>, Refusal> {
        let parts = self.parts();
        let from = &mut Reading { file, hash: &mut self.hash };
        let (mut piece, mut left) = ([0; PIECE], bytes);
        while let Some(&(length, goes)) = parts.get(self.part) {
            let count = length - self.at;
            if count == 0 {
                (self.part, self.at) = (self.part + 1, 0);
                continue;
            }
            if left == 0 {
                return Ok(None);
            }
            let most = if let Goes::To(_) = goes { left } else { left.min(PIECE as u32) };
            let count = count.min(most);
            let place = match goes {
                Goes::To(start) => {
                    let start = (start + self.at) as usize;
                    into.get_mut(start..start + count as usize).ok_or(Refusal::NoRoom)?
                }
                Goes::Nowhere | Goes::Moves => &mut piece[..count as usize],
            };
            from.fill(place)?;
            if let Goes::Moves = goes {
                for word in piece[..count as usize].as_chunks().0 {
                    self.is_right &= self.mover.feed(u16::from_le_bytes(*word), into).is_ok();
                }
            }
            (self.at, left) = (self.at + count, left - count);
        }
        from.ends_with(&self.head.hash)?;
        if self.is_right && self.mover.is_done() { Ok(Some(self.placed.clone())) } else { Err(Refusal::Changed) }
    }
}

/// Where a part of the file goes.
#[derive(Clone, Copy)]
enum Goes {
    Nowhere,
    /// From here on in the memory of the app.
    To(u32),
    /// It says where addresses are, once the rest is there.
    Moves,
}

/// Puts an app in memory in one go: see [`Loading`].
pub fn load(file: &mut dyn Source, allowed: &Allowed, into: &mut [u8], base: u32) -> Result<Placed, Refusal> {
    let mut loading = Loading::begin(file, allowed, into, base)?;
    loop {
        if let Some(placed) = loading.go_on(file, into, u32::MAX)? {
            return Ok(placed);
        }
    }
}
