// SPDX-License-Identifier: GPL-3.0-only

mod apps;

use oxiflipper_bluetooth::{Pairings, PairingsFault, RootKeys};
use oxiflipper_files::SAVED_HEADER;
use oxiflipper_ports::{Card, Folder, Missed, Path, PlainFiles, Stand, Store, Unkept};
use oxiflipper_storage::Error;

use crate::{
    AppFolder, Wish,
    kept::{keep, read},
};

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

/// Whose pairings they are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whose {
    Book(Book),
    App(AppFolder),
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
///
/// What needs the card is plain code that stands somewhere. The rest is over at once.
pub struct Shelf<'p> {
    store: &'p dyn Store,
    card: &'p dyn Card,
    written: [Written; Book::ALL.len()],
}

/// What was the same the last time that the card and the device met, as it is kept: the sum of the file on the card, and
/// that of the one here. They differ when the file was of an older kind, or shorter. All of it is 0 when nothing was
/// written.
type Written = [[u8; 4]; 2];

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

/// The file of a book on the card.
struct Found {
    path: Path<'static>,
    /// None when it is the one that is known here. It may still be where an older version of Momentum had it.
    others: Option<u32>,
}

/// How much of a file is in memory at once, when it is not the sheet.
const PIECE: usize = 128;

const fn at(folder: &'static str, name: &'static str) -> Path<'static> {
    match Folder::new(folder).path(name) {
        Ok(path) => path,
        Err(_) => panic!("not a name"),
    }
}

/// Where each book is, where an older version of Momentum had it, and its place when nobody can read it.
const PATHS: [[Option<Path<'static>>; 3]; Book::ALL.len()] = [
    [Some(at(".int", ".bt.keys")), Some(at(".config", "bt.keys")), Some(at(".int", ".bt.keys.bad"))],
    [
        Some(at("apps_data/hid_ble", ".bt_hid.keys")),
        Some(at("apps/Tools", ".bt_hid.keys")),
        Some(at("apps_data/hid_ble", ".bt_hid.keys.bad")),
    ],
    [Some(at("apps_data/bad_kb", ".bt_hid.keys")), None, Some(at("apps_data/bad_kb", ".bt_hid.keys.bad"))],
];
const PLACES: usize = 2;

/// The pairings that other apps of Momentum have. They go with the books when the person forgets all.
const OF_OTHER_APPS: [Path<'static>; 4] = [
    at("apps_data/air_mouse", ".bt_hid.keys"),
    at("apps_data/vgm_air_mouse", ".bt_hid.keys"),
    at("apps_data/pc_monitor", ".bt_serial.keys"),
    at("apps_data/totp", ".bt_hid_00.keys"),
];

impl Whose {
    /// Those that this needs before it begins.
    pub fn of(wish: &Wish) -> Option<Self> {
        wish.app().map(|app| Self::App(app.folder)).or(wish.book().map(Self::Book))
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
}

impl<'p> Shelf<'p> {
    /// What the sums of the files that were written are kept under in the store.
    pub const SUMS: &'static str = "bluetooth.card";
    /// And the most bytes of them.
    pub const LONGEST: usize = size_of::<Written>() * Book::ALL.len();

    pub fn new(store: &'p dyn Store, card: &'p dyn Card) -> Self {
        let mut written = [[[0; 4]; 2]; Book::ALL.len()];
        read(store, Self::SUMS, 0, written.as_flattened_mut().as_flattened_mut());
        Self { store, card, written }
    }

    pub const fn store(&self) -> &'p dyn Store {
        self.store
    }

    /// Puts pairings on the sheet, and gives the keys that all of them come from. None when there are none yet, and then
    /// nobody is on the sheet: see [`begin`]. Only while no role is on, because the second core has the sheet then.
    ///
    /// When something on it came from the card and is not kept here yet, `is_new` says so.
    pub fn open(&mut self, here: Stand<'_>, whose: &Whose, has_card: bool, sheet: &mut Sheet) -> Opened {
        let mut opened = Opened::default();
        // A card that does not answer is like none.
        match whose {
            Whose::Book(book) => {
                if has_card {
                    _ = self.open_file(here, *book, sheet, &mut opened);
                }
                if opened.keys.is_none() {
                    let length = read(self.store, book.name(), 0, sheet);
                    opened.keys = settle(sheet, length).ok();
                }
            }
            Whose::App(folder) => {
                let record = self.record(folder);
                opened.keys = match &record {
                    Some(record) => self.open_record(record, sheet),
                    None if has_card => self.open_of_momentum(here, folder, sheet),
                    None => None,
                };
                // An app that never paired here has the file of Momentum's.
                opened.is_new = opened.keys.is_some() && record.is_none();
            }
        }
        if opened.keys.is_none() {
            sheet.fill(0);
        }
        opened
    }

    /// Whether the card has a book of another firmware, for [`Shelf::open`] to take.
    pub fn has_another(&self, here: Stand<'_>, book: Book) -> bool {
        self.find(here, book).is_ok_and(|found| found.is_some_and(|found| found.others.is_some()))
    }

    fn open_file(&mut self, here: Stand<'_>, book: Book, sheet: &mut Sheet, opened: &mut Opened) -> Result<(), Missed> {
        let Some(Found { path, others: Some(sum) }) = self.find(here, book)? else { return Ok(()) };
        let keys = self.read_file(here, path, sheet)?;
        if keys.is_none() {
            let [.., Some(bad)] = PATHS[book as usize] else { return Ok(()) };
            PlainFiles::new(self.card, here).replace(path, bad)?;
            opened.trouble = Some(Trouble::Unreadable(book));
            return Ok(());
        }
        opened.keys = keys;
        let kept = self.keep_book(book, sheet).and_then(|_| self.wrote(book, sum, sum_of(sheet)));
        opened.trouble = kept.err().map(|_| Trouble::Unkept(book));
        Ok(())
    }

    /// Puts a file on the sheet, and gives its keys. None when it is no file of pairings.
    fn read_file(&self, here: Stand<'_>, path: Path<'_>, sheet: &mut Sheet) -> Result<Option<RootKeys>, Missed> {
        let files = PlainFiles::new(self.card, here);
        let mut file = files.open(path)?;
        if file.size() > Pairings::LONGEST as u64 {
            return Ok(None);
        }
        let length = files.read(&mut file, 0, sheet)?;
        Ok(settle(sheet, length).ok())
    }

    /// Keeps what is on the sheet on the device, and says whether something in it was new. The second core may not write
    /// to the sheet meanwhile.
    pub fn keep(&mut self, whose: &Whose, sheet: &mut Sheet) -> Result<bool, Unkept> {
        match whose {
            Whose::Book(book) => self.keep_book(*book, sheet),
            Whose::App(folder) => {
                head(sheet, keys_of(sheet));
                self.keep_app(folder, sheet)
            }
        }
    }

    /// The same for a book, which takes little of the stack.
    pub fn keep_book(&mut self, book: Book, sheet: &mut Sheet) -> Result<bool, Unkept> {
        head(sheet, keys_of(sheet));
        if self.sum(book) == Some(sum_of(sheet)) {
            return Ok(false);
        }
        keep(self.store, book.name(), &[sheet])?;
        Ok(true)
    }

    /// Brings the file on the card up to what is kept here. It leaves the file of another firmware as it is.
    pub fn write(&mut self, here: Stand<'_>, book: Book) -> Result<(), Missed> {
        let Some(sum) = self.sum(book) else { return Ok(()) };
        let [Some(path), ..] = PATHS[book as usize] else { return Ok(()) };
        let found = self.find(here, book)?;
        let old = match &found {
            Some(Found { others: Some(_), .. }) => return Ok(()),
            Some(found) if found.path == path => {
                if self.written[book as usize][1] == sum.to_le_bytes() {
                    return Ok(());
                }
                None
            }
            found => found.as_ref().map(|found| found.path),
        };
        let files = PlainFiles::new(self.card, here);
        files.save(path, &mut |saving| {
            let (mut piece, mut from) = ([0; PIECE], 0);
            loop {
                let length = read(self.store, book.name(), from, &mut piece);
                saving.write(&piece[..length])?;
                from += length;
                if length < PIECE {
                    return Ok(());
                }
            }
        })?;
        if let Some(old) = old {
            files.delete(old)?;
        }
        // When it is not kept, the file is taken for that of another firmware, and is the same.
        _ = self.wrote(book, sum, sum);
        Ok(())
    }

    /// Takes every book and the pairings of apps from the device. Each begins again when it is opened.
    pub fn clear(&mut self) -> Result<(), Unkept> {
        Book::ALL.map(Book::name).into_iter().chain([Self::APPS]).try_for_each(|name| keep(self.store, name, &[]))
    }

    /// And the files that those of Momentum have from the card. One that is not there is fine, and without the card there
    /// is nothing to do.
    pub fn clear_card(&self, here: Stand<'_>) {
        for path in PATHS.iter().flat_map(|paths| &paths[..PLACES]).flatten().chain(&OF_OTHER_APPS) {
            _ = PlainFiles::new(self.card, here).delete(*path);
        }
    }

    fn find(&self, here: Stand<'_>, book: Book) -> Result<Option<Found>, Missed> {
        let files = PlainFiles::new(self.card, here);
        for path in PATHS[book as usize][..PLACES].iter().flatten().copied() {
            let mut file = match files.open(path) {
                Err(Missed::Card(Error::NotFound)) => continue,
                file => file?,
            };
            if file.size() > Pairings::LONGEST as u64 {
                // Longer than any file of pairings, so nobody needs to know it again.
                return Ok(Some(Found { path, others: Some(0) }));
            }
            let (mut sum, mut from) = (Sum::new(), 0);
            loop {
                let mut piece = [0; PIECE];
                let length = files.read(&mut file, from, &mut piece)?;
                sum.add(piece.get(..length).unwrap_or_default());
                from += length as u64;
                if length < PIECE {
                    break;
                }
            }
            let sum = sum.end();
            let is_written = self.written[book as usize][0] == sum.to_le_bytes();
            let is_ours = is_written || Some(path) == PATHS[book as usize][0] && self.sum(book) == Some(sum);
            return Ok(Some(Found { path, others: (!is_ours).then_some(sum) }));
        }
        Ok(None)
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

    /// The card and the device are the same from now on.
    fn wrote(&mut self, book: Book, file: u32, here: u32) -> Result<(), Unkept> {
        self.written[book as usize] = [file.to_le_bytes(), here.to_le_bytes()];
        keep(self.store, Self::SUMS, &[self.written.as_flattened().as_flattened()])
    }
}

/// What [`Shelf::open`] found.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Opened {
    pub keys: Option<RootKeys>,
    pub trouble: Option<Trouble>,
    /// [`Shelf::keep`] has something to do.
    pub is_new: bool,
}

/// Starts pairings with nobody in them, for [`Shelf::keep`].
pub fn begin(keys: RootKeys, sheet: &mut Sheet) {
    sheet.fill(0);
    head(sheet, keys);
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
