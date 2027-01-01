// SPDX-License-Identifier: GPL-3.0-only

mod apps;

use oxiflipper_bluetooth::{Pairings, PairingsFault, RootKeys};
use oxiflipper_files::SAVED_HEADER;
use oxiflipper_ports::{Card, Files, Folder, Path, Store, Unkept};
use oxiflipper_storage::Error;

use crate::kept::{keep, read};

/// The pairings of one of the devices that others take the Flipper for. Each has its own, as in Momentum, so a computer
/// can know the remote and not the scripts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Book {
    /// The phones, and who else uses their apps.
    Phones = 0,
    /// The remote control.
    Remote = 1,
    /// The keyboard that scripts type on.
    Scripts = 2,
}

/// The file of an open book, in the memory that both cores share. After its first [`START`] bytes the second core reads
/// and writes the devices, so a book is read and kept without another copy.
pub type Sheet = [u8; Pairings::LONGEST];

/// The header and the keys.
pub const START: usize = Pairings::LONGEST - Pairings::MOST_DEVICE_BYTES;

/// Where the books are kept: on the device, and on the card as Momentum has them.
///
/// The copy on the device is the one that counts, so Bluetooth is the same without a card. A file on the card counts
/// when it is not the one that this device wrote there last, because then another firmware did.
pub struct Shelf<'p> {
    store: &'p dyn Store,
    files: Files<'p>,
    written: [Option<Written>; Book::ALL.len()],
}

/// What was the same the last time that the card and the device met.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Written {
    /// The sum of the file on the card.
    file: u32,
    /// And of the one here. It is another one when the file was of an older kind, or shorter.
    here: u32,
}

/// What a person has to know of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// The file on the card makes no sense. It is beside its place now, and its name ends in `.bad`.
    Unreadable(Book),
    /// The device has no room to keep who paired.
    Unkept(Book),
    /// The same, of an app.
    UnkeptOfApp,
    /// The device could not write that an app forgets who paired with it, so that app still knows them.
    NotForgottenByApp,
}

/// A file on the card.
enum Found {
    Nothing,
    /// The one that is known here. It may still be where an older version of Momentum had it.
    Ours(Path<'static>),
    Others {
        path: Path<'static>,
        sum: u32,
    },
}

/// How much of a file is in memory at once, when it is not the sheet.
const PIECE: usize = 128;

const INTERNAL: Folder = Folder::new(".int");
const REMOTE: Folder = Folder::new("apps_data/hid_ble");
const SCRIPTS: Folder = Folder::new("apps_data/bad_kb");
const OLD_CONFIG: Folder = Folder::new(".config");
const OLD_TOOLS: Folder = Folder::new("apps/Tools");

/// Every file of pairings that Momentum has: the books, where an older version had them, and other apps. All of them go when
/// the person forgets all.
const OF_MOMENTUM: [Path<'static>; 9] = [
    Book::Phones.path(),
    Book::Remote.path(),
    Book::Scripts.path(),
    at(OLD_CONFIG, "bt.keys"),
    at(OLD_TOOLS, ".bt_hid.keys"),
    at(Folder::new("apps_data/air_mouse"), ".bt_hid.keys"),
    at(Folder::new("apps_data/vgm_air_mouse"), ".bt_hid.keys"),
    at(Folder::new("apps_data/pc_monitor"), ".bt_serial.keys"),
    at(Folder::new("apps_data/totp"), ".bt_hid_00.keys"),
];

const fn at(folder: Folder, name: &'static str) -> Path<'static> {
    match folder.path(name) {
        Ok(path) => path,
        Err(_) => panic!("not a name"),
    }
}

impl Book {
    pub const ALL: [Self; 3] = [Self::Phones, Self::Remote, Self::Scripts];

    /// What it is kept under in the store, with up to [`Pairings::LONGEST`] bytes.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Phones => "bluetooth.phones",
            Self::Remote => "bluetooth.remote",
            Self::Scripts => "bluetooth.scripts",
        }
    }

    const fn path(self) -> Path<'static> {
        const PATHS: [Path<'static>; 3] =
            [at(INTERNAL, ".bt.keys"), at(REMOTE, ".bt_hid.keys"), at(SCRIPTS, ".bt_hid.keys")];
        PATHS[self as usize]
    }

    /// Where an older version of Momentum has it.
    const fn old_path(self) -> Option<Path<'static>> {
        const PATHS: [Option<Path<'static>>; 3] =
            [Some(at(OLD_CONFIG, "bt.keys")), Some(at(OLD_TOOLS, ".bt_hid.keys")), None];
        PATHS[self as usize]
    }

    /// For a file that nobody can read.
    const fn bad_path(self) -> Path<'static> {
        const PATHS: [Path<'static>; 3] =
            [at(INTERNAL, ".bt.keys.bad"), at(REMOTE, ".bt_hid.keys.bad"), at(SCRIPTS, ".bt_hid.keys.bad")];
        PATHS[self as usize]
    }
}

impl<'p> Shelf<'p> {
    /// What the sums of the files that were written are kept under in the store.
    pub const SUMS: &'static str = "bluetooth.card";
    /// And the most bytes of them.
    pub const LONGEST: usize = size_of::<Written>() * Book::ALL.len();

    pub fn new(store: &'p dyn Store, card: &'p dyn Card) -> Self {
        let mut bytes = [0; Self::LONGEST];
        read(store, Self::SUMS, 0, &mut bytes);
        let mut written = [None; Book::ALL.len()];
        // Nothing was written when both are 0.
        for (written, bytes) in written.iter_mut().zip(bytes.as_chunks::<8>().0).filter(|(_, bytes)| **bytes != [0; 8])
        {
            let [a, b, c, d, e, f, g, h] = *bytes;
            *written = Some(Written { file: u32::from_le_bytes([a, b, c, d]), here: u32::from_le_bytes([e, f, g, h]) });
        }
        Self { store, files: Files::new(card), written }
    }

    pub const fn store(&self) -> &'p dyn Store {
        self.store
    }

    /// Opens a book, and gives the keys that all of its pairings come from. None when there is no such book yet, and then
    /// the sheet is one for [`Shelf::begin`]. Only while no role is on, because the second core has the sheet then.
    pub async fn open(&mut self, book: Book, has_card: bool, sheet: &mut Sheet) -> (Option<RootKeys>, Option<Trouble>) {
        // A card that does not answer is like none.
        let (keys, trouble) =
            if has_card { self.open_file(book, sheet).await.unwrap_or_default() } else { (None, None) };
        if keys.is_some() {
            return (keys, trouble);
        }
        let length = read(self.store, book.name(), 0, sheet);
        let keys = settle(sheet, length).ok();
        if keys.is_none() {
            sheet.fill(0);
        }
        (keys, trouble)
    }

    /// Whether the card has a book of another firmware, for [`Shelf::open`] to take.
    pub async fn has_another(&mut self, book: Book) -> bool {
        matches!(self.find(book).await, Ok(Found::Others { .. }))
    }

    async fn open_file(&mut self, book: Book, sheet: &mut Sheet) -> Result<(Option<RootKeys>, Option<Trouble>), Error> {
        let Found::Others { path, sum } = self.find(book).await? else { return Ok((None, None)) };
        let Some(keys) = self.read_file(path, sheet).await? else {
            self.files.replace(path, book.bad_path()).await?;
            return Ok((None, Some(Trouble::Unreadable(book))));
        };
        let kept = self.keep(book, sheet).and_then(|_| {
            self.written[book as usize] = Some(Written { file: sum, here: sum_of(sheet) });
            self.keep_written()
        });
        Ok((Some(keys), kept.err().map(|_| Trouble::Unkept(book))))
    }

    /// Puts a file on the sheet, and gives its keys. None when it is no file of pairings.
    async fn read_file(&mut self, path: Path<'_>, sheet: &mut Sheet) -> Result<Option<RootKeys>, Error> {
        let mut file = self.files.open(path).await?;
        if file.size() > Pairings::LONGEST as u64 {
            return Ok(None);
        }
        let length = self.files.read(&mut file, 0, sheet).await?;
        Ok(settle(sheet, length).ok())
    }

    /// Starts a book with nobody in it.
    pub fn begin(&mut self, book: Book, keys: RootKeys, sheet: &mut Sheet) -> Result<(), Unkept> {
        sheet.fill(0);
        head(sheet, keys);
        self.keep(book, sheet).map(drop)
    }

    /// Keeps an open book on the device, and says whether something in it was new. The second core may not write to the
    /// sheet meanwhile.
    pub fn keep(&mut self, book: Book, sheet: &mut Sheet) -> Result<bool, Unkept> {
        let keys = keys_of(sheet);
        head(sheet, keys);
        if self.sum(book) == Some(sum_of(sheet)) {
            return Ok(false);
        }
        keep(self.store, book.name(), &[sheet])?;
        Ok(true)
    }

    /// Brings the file on the card up to what is kept here. It leaves the file of another firmware as it is.
    pub async fn write(&mut self, book: Book) -> Result<(), Error> {
        let Some(here) = self.sum(book) else { return Ok(()) };
        let path = book.path();
        let old = match self.find(book).await? {
            Found::Others { .. } => return Ok(()),
            Found::Nothing => None,
            Found::Ours(there) => {
                if there == path && self.written[book as usize].is_some_and(|written| written.here == here) {
                    return Ok(());
                }
                Some(there).filter(|there| *there != path)
            }
        };
        let store = self.store;
        let mut saving = self.files.save(path).await?;
        let mut from = 0;
        let mut next = |room: &mut [u8]| {
            let length = read(store, book.name(), from, room);
            from += length;
            length
        };
        saving.write_with(&mut next).await?;
        saving.finish().await?;
        if let Some(old) = old {
            self.files.delete(old).await?;
        }
        self.written[book as usize] = Some(Written { file: here, here });
        // When it is not kept, the file is taken for that of another firmware, and is the same.
        _ = self.keep_written();
        Ok(())
    }

    /// Takes every book from the device and from the card, the pairings of apps, and the files that those of Momentum have. Each begins again
    /// when it is opened.
    pub async fn clear(&mut self, has_card: bool) -> Result<(), Unkept> {
        for name in Book::ALL.map(Book::name).into_iter().chain([Self::APPS]) {
            keep(self.store, name, &[])?;
        }
        if has_card {
            for path in OF_MOMENTUM {
                // One that is not there is fine, and without the card there is nothing to do.
                _ = self.files.delete(path).await;
            }
        }
        Ok(())
    }

    async fn find(&mut self, book: Book) -> Result<Found, Error> {
        for path in [Some(book.path()), book.old_path()].into_iter().flatten() {
            let mut file = match self.files.open(path).await {
                Err(Error::NotFound) => continue,
                file => file?,
            };
            if file.size() > Pairings::LONGEST as u64 {
                // Longer than any file of pairings, so nobody needs to know it again.
                return Ok(Found::Others { path, sum: 0 });
            }
            let (mut sum, mut from) = (Sum::new(), 0);
            loop {
                let mut piece = [0; PIECE];
                let length = self.files.read(&mut file, from, &mut piece).await?;
                sum.add(piece.get(..length).unwrap_or_default());
                from += length as u64;
                if length < PIECE {
                    break;
                }
            }
            let sum = sum.end();
            let is_written = self.written[book as usize].is_some_and(|written| written.file == sum);
            let is_ours = is_written || path == book.path() && self.sum(book) == Some(sum);
            return Ok(if is_ours { Found::Ours(path) } else { Found::Others { path, sum } });
        }
        Ok(Found::Nothing)
    }

    /// The sum of the book that is kept here. None when there is none.
    fn sum(&self, book: Book) -> Option<u32> {
        let mut sum = Sum::new();
        let mut is_empty = true;
        self.store.show(book.name(), &mut |piece| {
            is_empty &= piece.is_empty();
            sum.add(piece);
        });
        (!is_empty).then(|| sum.end())
    }

    fn keep_written(&self) -> Result<(), Unkept> {
        let bytes = self.written.map(|written| {
            let Written { file, here } = written.unwrap_or(Written { file: 0, here: 0 });
            [file.to_le_bytes(), here.to_le_bytes()]
        });
        keep(self.store, Self::SUMS, &[bytes.as_flattened().as_flattened()])
    }
}

/// Makes a sheet of a file of so many bytes that is at the start of it, of any version. What is there is anything after
/// a fault.
fn settle(sheet: &mut Sheet, length: usize) -> Result<RootKeys, PairingsFault> {
    let Pairings { keys, devices } = Pairings::read(sheet.get(..length).unwrap_or_default())?;
    let count = devices.len();
    sheet.copy_within(length - count..length, START);
    sheet[START + count..].fill(0);
    head(sheet, keys);
    Ok(keys)
}

/// Writes what comes before the devices, which are there.
fn head(sheet: &mut Sheet, keys: RootKeys) {
    let (start, devices) = sheet.split_at_mut(START);
    start.copy_from_slice(&Pairings { keys, devices }.start());
}

fn keys_of(sheet: &Sheet) -> RootKeys {
    let mut keys = RootKeys { encryption: [0; 16], identity: [0; 16] };
    let words = keys.encryption.iter_mut().chain(&mut keys.identity);
    words.zip(&sheet[SAVED_HEADER..]).for_each(|(to, from)| *to = *from);
    keys
}

/// CRC-32, by which a file is known again.
struct Sum(u32);

impl Sum {
    const fn new() -> Self {
        Self(u32::MAX)
    }

    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u32::from(*byte);
            for _ in 0..8 {
                self.0 = self.0 >> 1 ^ if self.0 & 1 == 1 { 0xEDB8_8320 } else { 0 };
            }
        }
    }

    const fn end(self) -> u32 {
        !self.0
    }
}

fn sum_of(sheet: &Sheet) -> u32 {
    let mut sum = Sum::new();
    sum.add(sheet);
    sum.end()
}
