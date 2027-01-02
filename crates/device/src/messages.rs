// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, mem, ops::ControlFlow};

use oxiflipper_hash::Md5;
use oxiflipper_link::{Empty, INSIDE, KEYS, Link, NotSaid, TOUCHES, Ticket, say};
use oxiflipper_protocol::{
    Write, Writer,
    gui::{SendAsciiEventRequest, SendInputEventRequest},
    pb::CommandStatus,
    storage::{
        DeleteRequest, File as ProtocolFile, ListRequest, ListResponse, RenameRequest, StatRequest, TarExtractRequest,
    },
    system::{DateTime, RebootRequest, SetDateTimeRequest},
};
use oxiflipper_storage::{Blocks, Error, File, Info, Place, Volume};

use crate::{
    Card, Device, End, Failure, Moment, NotOpen, Path, Power, PowerDebug, Unpacked,
    door::with_files,
    facts::{Form, LONGEST_NAME, Paper, Source},
    part::{self, Part},
    tree::Remove,
};

/// How much of a file is in one message. Some programs count on it to show how far they are.
const PART: usize = 512;
/// How many files are in one message, as upstream has them.
const FILES: usize = 8;
/// What the names in one message can take, with [`AROUND_NAME`] for each. The rest of the message fits beside it.
const NAMES: usize = 1_000;
const AROUND_NAME: usize = 16;

/// The fields of a moment, in the order in which [`moment_of`] takes them.
const CLOCK: [u32; 7] = [
    DateTime::HOUR,
    DateTime::MINUTE,
    DateTime::SECOND,
    DateTime::DAY,
    DateTime::MONTH,
    DateTime::YEAR,
    DateTime::WEEKDAY,
];

/// What the answers are called here.
mod answer {
    use oxiflipper_protocol::pb::SaidMain as Main;

    pub const EMPTY: u32 = Main::EMPTY;
    pub const LIST: u32 = Main::STORAGE_LIST_RESPONSE;
    pub const READ: u32 = Main::STORAGE_READ_RESPONSE;
    pub const SUM: u32 = Main::STORAGE_MD5SUM_RESPONSE;
    pub const STAT: u32 = Main::STORAGE_STAT_RESPONSE;
    pub const SPACE: u32 = Main::STORAGE_INFO_RESPONSE;
    pub const DEVICE_INFO: u32 = Main::SYSTEM_DEVICE_INFO_RESPONSE;
    pub const CLOCK: u32 = Main::SYSTEM_GET_DATETIME_RESPONSE;
    pub const POWER_INFO: u32 = Main::SYSTEM_POWER_INFO_RESPONSE;
    pub const TIME: u32 = Main::STORAGE_TIMESTAMP_RESPONSE;
    pub const PROPERTY: u32 = Main::PROPERTY_GET_RESPONSE;
}

/// Carries out the old messages about files, about what the device is and about its keys, for as many programs as the
/// link has.
///
/// ```text
/// Todo::Do if Messages::takes(link.heard().number())  ->  leave it there
/// then, until it is false                             ->  messages.work(..)
/// ```
///
/// The work borrows the link only for as long as it reads what was asked and says an answer, never while it waits for the
/// card. So whoever shares the link goes on with orders, keys and jobs meanwhile. The work can be dropped where it waits:
/// what it did not finish goes on with the next call, except for what cannot be done twice. That is answered as an error,
/// because nobody knows how far it came.
pub struct Messages<const SESSIONS: usize> {
    slots: [Slot; SESSIONS],
    spare: Spare,
}

/// What a step has only until it is over. None needs both.
#[allow(clippy::large_enum_variant, reason = "they share the place, and nothing of either is moved")]
enum Spare {
    // The first, so an empty one is all zeros and takes no room in the flash.
    Room([u8; NAMES]),
    /// The second path that was asked for: where the first one goes.
    Target(Path),
}

impl Spare {
    const EMPTY: Self = Self::Room([0; NAMES]);

    fn target(&self) -> Result<&Path, Failure> {
        if let Self::Target(path) = self { Ok(path) } else { Err(Failure::Internal) }
    }

    fn set_target(&mut self, text: &str) -> Result<(), Failure> {
        if let Self::Room(_) = self {
            *self = Self::Target(Path::EMPTY);
        }
        if let Self::Target(path) = self { path.set(text) } else { Ok(()) }
    }

    fn room(&mut self) -> &mut [u8] {
        if let Self::Target(_) = self {
            *self = Self::EMPTY;
        }
        match self {
            Self::Room(room) => room,
            Self::Target(path) => path.lend(),
        }
    }
}

/// What the program in this place of the link waits for. Its next request comes after the answer to the one before.
struct Slot {
    does: Does,
    /// Who waits for it.
    ticket: Ticket,
    status: CommandStatus,
    /// Another part of what was asked comes.
    has_more: bool,
    /// It waits for something that cannot be done twice. Nobody finds this unless the call was dropped.
    is_begun: bool,
    /// The first step is done.
    is_open: bool,
    /// There was no room to say what is next.
    is_full: bool,
    has_moved: bool,
    /// An archive can be open for it.
    unpacks: bool,
    /// There can be a hidden file with the number of this slot.
    has_hidden: bool,
    /// The sum is of the whole file.
    is_summed: bool,
    /// What it is about.
    path: Path,
    /// A file that is not whole yet, for as long as its program sends the rest of it. Between two parts of it the program can
    /// ask for anything that is not about files, and the path is still the one of the file then.
    upload: Option<(Ticket, Part)>,
    file: Option<File>,
    sum: Md5,
    info: Option<Info>,
    /// Where a list goes on. None at its end.
    from: Option<Place>,
    /// Files that are larger are left out, if it is not 0.
    largest: u32,
    /// How long the path of the folder is that is listed.
    folder: usize,
    remove: Option<Remove>,
    /// Which fact comes next, or how much of a file was said, or how much room the card has.
    at: u64,
    total: u64,
    about: About,
    /// The number of the message with a fact. In the answer to a property only those come that start with this.
    fact: u32,
    start: [u8; LONGEST_NAME],
    start_length: usize,
}

/// What is next for a program. Those from `Space` on need its path, and all but the first of these the card.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd)]
enum Does {
    Nothing,
    /// Only the answer is left, and it can have to wait for room.
    Says,
    SaysClock,
    /// The places that a path can start with.
    SaysPlaces,
    SaysSpace,
    SaysInfo,
    SaysEnd,
    Facts,
    AsksPower,
    AsksPowerDebug,
    Opens,
    Unpacks,
    /// When something on the card changed last.
    Time,
    Space,
    Stat,
    List,
    /// The same, with the sum of each file, and so one by one.
    Sums,
    Read,
    Sum,
    Delete,
    Rename,
    MakeFolder,
    Write,
    Unpack,
}

enum About {
    Device,
    Power(Power),
    PowerDebug(PowerDebug),
}

/// How one call of [`Messages::work`] went.
#[derive(Clone, Copy, Default)]
pub struct Round {
    /// There is more to do at once.
    pub goes_on: bool,
    /// Something was taken out of the link or said into it, so the others who have the link can go on.
    pub has_moved: bool,
}

impl<const SESSIONS: usize> Default for Messages<SESSIONS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const SESSIONS: usize> Messages<SESSIONS> {
    /// Build it where it stays, as with `StaticCell::init_with`.
    pub const fn new() -> Self {
        Self { slots: [const { Slot::EMPTY }; SESSIONS], spare: Spare::EMPTY }
    }

    /// Whether the message with this number is about any of this. Another area has to answer the others.
    pub fn takes(number: u32) -> bool {
        matches!(
            number,
            say::LIST..=say::SUM
                | say::KEY
                | say::STAT
                | say::SPACE..=say::SET_CLOCK
                | say::ALERT
                | say::POWER_INFO
                | say::TIME
                | say::PROPERTY
                | say::UNLOCK
                | say::UNPACK
                | say::LETTER
        )
    }

    /// Does a short piece for each program, and answers. Call it again while it goes on, and then after the next thing that
    /// goes into the link or out of it.
    pub async fn work<D: Device, C: Card>(
        &mut self,
        link: &RefCell<Link<'_, SESSIONS>>,
        device: &mut D,
        card: &mut C,
    ) -> Round {
        for slot in &mut self.slots {
            slot.look(&link.borrow());
            if slot.unpacks && slot.does != Does::Unpacks {
                card.stop_unpacking().await;
                card.changed();
                slot.unpacks = false;
            }
        }
        let mut round = Round::default();
        for index in 0..SESSIONS {
            // The card can only have one archive open.
            let is_unpacking = self.slots.iter().any(|slot| slot.unpacks);
            let Self { slots, spare } = self;
            let slot = &mut slots[index];
            slot.hear(index, spare, &mut link.borrow_mut(), device);
            let does = slot.does;
            match does {
                Does::AsksPower => {
                    slot.about = About::Power(device.power().await);
                    slot.does = Does::Facts;
                }
                Does::AsksPowerDebug => {
                    slot.about = About::PowerDebug(device.power_debug().await);
                    slot.does = Does::Facts;
                }
                Does::Unpack if is_unpacking => slot.ends(CommandStatus::ErrorStorageAlreadyOpen),
                Does::Unpacks => {
                    let room = spare.room();
                    let status = match card.go_on_unpacking(room).await {
                        Unpacked::More => None,
                        // It is not on the card yet. Programs that speak this know no other names.
                        Unpacked::File(length) | Unpacked::Folder(length) if room[..length].is_ascii() => None,
                        Unpacked::File(_) | Unpacked::Folder(_) => Some(CommandStatus::ErrorStorageInvalidName),
                        Unpacked::Done => Some(CommandStatus::Ok),
                        Unpacked::Failed => Some(CommandStatus::ErrorStorageInternal),
                    };
                    if let Some(status) = status {
                        card.changed();
                        slot.ends(status);
                    }
                }
                _ => {}
            }
            // The one that is left goes with the next thing that this program asks for, if it cannot go now.
            let forgets = slot.has_hidden && slot.upload.is_none() && does != Does::Write;
            let needs_card = slot.needs_card();
            if forgets || needs_card {
                let was_open = slot.is_open;
                slot.is_begun = slot.does >= Does::Rename;
                let mut act = |files: &mut Volume<_>| {
                    if forgets {
                        part::forget(files, hidden(index));
                    }
                    slot.act(files, index, spare, link)
                };
                let result = with_files(card, &mut act).await;
                slot.is_begun = false;
                slot.has_hidden &= !(forgets && result.is_ok());
                let is_deleting = does == Does::Delete && was_open;
                if result.is_ok() && matches!(does, Does::Delete | Does::Rename | Does::MakeFolder)
                    || slot.does == Does::Says && does == Does::Write
                    || is_deleting
                {
                    card.changed();
                }
                if let Err(failure) = result
                    && needs_card
                {
                    // Which one of the files it was, nobody would know.
                    slot.ends(if is_deleting { CommandStatus::Error } else { failure.status() });
                }
                if does == Does::Write {
                    let mut link = link.borrow_mut();
                    link.let_go(slot.ticket);
                    if slot.does == Does::Says {
                        slot.upload = None;
                    } else {
                        link.go_on(slot.ticket);
                    }
                }
            }
            if slot.does == Does::Opens {
                (slot.unpacks, slot.is_begun) = (true, true);
                let result = match spare.target() {
                    Ok(target) => card.unpack(slot.path.on_card(), target.on_card()).await,
                    Err(_) => Err(NotOpen::NoArchive),
                };
                slot.is_begun = false;
                match result {
                    Ok(()) => slot.does = Does::Unpacks,
                    Err(NotOpen::NoArchive) => slot.ends(CommandStatus::ErrorStorageInvalidParameter),
                    Err(NotOpen::NoCode(_)) => slot.ends(CommandStatus::ErrorStorageInternal),
                }
            }
            slot.say(link, device, card.changed_at());
            round.has_moved |= slot.has_moved;
            round.goes_on |= slot.does != Does::Nothing && !slot.is_full;
        }
        round
    }
}

/// The number of the hidden file of a slot. The one of the commands comes before these.
fn hidden(slot: usize) -> u8 {
    crate::files::COPY + 1 + slot as u8
}

impl Slot {
    const EMPTY: Self = Self {
        does: Does::Nothing,
        ticket: Ticket::NONE,
        status: CommandStatus::Ok,
        has_more: false,
        is_begun: false,
        is_open: false,
        is_full: false,
        has_moved: false,
        unpacks: false,
        has_hidden: false,
        is_summed: false,
        path: Path::EMPTY,
        upload: None,
        file: None,
        sum: Md5::new(),
        info: None,
        from: None,
        largest: 0,
        folder: 0,
        remove: None,
        at: 0,
        total: 0,
        about: About::Device,
        fact: 0,
        start: [0; LONGEST_NAME],
        start_length: 0,
    };

    fn ends(&mut self, status: CommandStatus) {
        (self.does, self.status) = (Does::Says, status);
    }

    /// Ends what nobody waits for any more, and what was dropped halfway.
    fn look<const LINKED: usize>(&mut self, link: &Link<'_, LINKED>) {
        (self.is_full, self.has_moved) = (false, false);
        if mem::take(&mut self.is_begun) {
            self.upload = None;
            self.ends(CommandStatus::Error);
        }
        if !link.waits_for(self.ticket) {
            self.does = Does::Nothing;
        }
        self.upload.take_if(|(ticket, _)| !link.waits_for(*ticket));
    }

    /// Reads what was asked, and does what needs no waiting.
    #[inline(never)]
    fn hear<const LINKED: usize, D: Device>(
        &mut self,
        index: usize,
        spare: &mut Spare,
        link: &mut Link<'_, LINKED>,
        device: &mut D,
    ) {
        let Some((ticket, heard, has_more)) = link.kept(index) else { return };
        if heard.operation().is_some() {
            return;
        }
        self.has_moved = true;
        // The program can have left it while something else waited for the card.
        self.upload.take_if(|(ticket, _)| !link.waits_for(*ticket));
        if self.does != Does::Nothing {
            // This was dropped before it could let go of its message.
            return link.let_go(ticket);
        }
        (self.ticket, self.has_more, self.status) = (ticket, has_more, CommandStatus::Ok);
        (self.is_open, self.at, self.file, self.info) = (false, 0, None, None);
        // What each of them is about, for those that say it.
        let text = heard.text(StatRequest::PATH);
        let mut does = match heard.number() {
            say::SPACE => Does::Space,
            say::TIME => Does::Time,
            say::STAT => Does::Stat,
            say::LIST if text == "/" => Does::SaysPlaces,
            say::LIST => {
                self.largest = heard.value(ListRequest::FILTER_MAX_SIZE);
                if heard.value(ListRequest::INCLUDE_MD5) != 0 { Does::Sums } else { Does::List }
            }
            say::READ => Does::Read,
            say::WRITE => Does::Write,
            say::DELETE => {
                self.total = heard.value(DeleteRequest::RECURSIVE).into();
                Does::Delete
            }
            say::MAKE_FOLDER => Does::MakeFolder,
            say::SUM => Does::Sum,
            say::RENAME => Does::Rename,
            say::UNPACK => Does::Unpack,
            say::DEVICE_INFO => {
                (self.about, self.fact) = (About::Device, answer::DEVICE_INFO);
                Does::Facts
            }
            say::POWER_INFO => {
                self.fact = answer::POWER_INFO;
                Does::AsksPower
            }
            say::PROPERTY => {
                (self.about, self.fact) = (About::Device, answer::PROPERTY);
                let (about, start) = text.split_once('.').unwrap_or((text, ""));
                self.start_length = start.len();
                if let Some(room) = self.start.get_mut(..start.len()) {
                    room.copy_from_slice(start.as_bytes());
                }
                match about {
                    "devinfo" => Does::Facts,
                    "pwrinfo" => Does::AsksPower,
                    "pwrdebug" => Does::AsksPowerDebug,
                    _ => self.no(CommandStatus::ErrorInvalidParameters),
                }
            }
            say::CLOCK => Does::SaysClock,
            say::SET_CLOCK => match moment_of(CLOCK.map(|field| heard.value(INSIDE + field))) {
                Some(now) if heard.has(SetDateTimeRequest::DATETIME) => {
                    device.set_clock(now);
                    Does::Says
                }
                _ => self.no(CommandStatus::ErrorInvalidParameters),
            },
            number @ (say::REBOOT | say::RESET) => {
                let end = match heard.value(RebootRequest::MODE) {
                    _ if number == say::RESET => End::FactoryReset,
                    0 => End::Restart,
                    1 => End::Dfu,
                    _ => End::Update,
                };
                // Nobody waits for an answer when it starts again.
                if device.end(end) { Does::Nothing } else { self.no(CommandStatus::ErrorNotImplemented) }
            }
            say::ALERT => {
                device.alert();
                Does::Says
            }
            say::KEY => {
                let (key, touch) = (
                    heard.value(SendInputEventRequest::KEY) as usize,
                    heard.value(SendInputEventRequest::TYPE) as usize,
                );
                device.press(KEYS[key % KEYS.len()], TOUCHES[touch % TOUCHES.len()]);
                Does::Says
            }
            say::LETTER => match u8::try_from(heard.value(SendAsciiEventRequest::VALUE)) {
                Ok(letter) => {
                    device.letter(letter);
                    Does::Says
                }
                Err(_) => self.no(CommandStatus::ErrorInvalidParameters),
            },
            say::UNLOCK => {
                device.unlock();
                Does::Says
            }
            _ => self.no(CommandStatus::ErrorNotImplemented),
        };
        // The path of a file came with its first part.
        let is_part = self.upload.as_ref().is_some_and(|(own, _)| *own == ticket);
        if does >= Does::Time && !is_part {
            let status = if text.is_empty() && matches!(does, Does::Delete | Does::MakeFolder | Does::Sum) {
                CommandStatus::ErrorInvalidParameters
            } else if does == Does::Unpack && !heard.text(TarExtractRequest::OUT_PATH).is_ascii() {
                CommandStatus::ErrorStorageInvalidName
            } else if let Err(failure) = self.path.set(text) {
                if does == Does::Unpack { CommandStatus::ErrorStorageInvalidParameter } else { failure.status() }
            } else if matches!(does, Does::Rename | Does::Unpack)
                && let Err(failure) = spare.set_target(heard.text(RenameRequest::NEW_PATH))
            {
                failure.status()
            } else {
                CommandStatus::Ok
            };
            if status != CommandStatus::Ok {
                does = self.no(status);
            }
        }
        self.does = does;
        if does != Does::Write {
            link.let_go(ticket);
        }
    }

    fn no(&mut self, status: CommandStatus) -> Does {
        self.status = status;
        Does::Says
    }

    fn needs_card(&self) -> bool {
        match self.does {
            Does::Sum => !self.is_summed || self.file.is_none(),
            Does::Sums => self.info.is_none() || self.file.is_some() && !self.is_summed,
            does => does >= Does::Space,
        }
    }

    /// The next piece of what is about files. Nothing in the slot changes before what it waits for is done, so a piece that
    /// was dropped is only done again.
    #[inline(never)]
    fn act<const LINKED: usize, B: Blocks>(
        &mut self,
        files: &mut Volume<B>,
        index: usize,
        spare: &mut Spare,
        link: &RefCell<Link<'_, LINKED>>,
    ) -> Result<(), Failure> {
        let does = self.does;
        match does {
            Does::Space => {
                if let Some(space) = part::space(files)? {
                    (self.total, self.at, self.does) = (space.total, space.free, Does::SaysSpace);
                }
            }
            Does::Stat => {
                // Upstream does not know the root of a card as a folder here.
                if self.path.on_card().is_empty() {
                    return Err(Failure::BadName);
                }
                self.info = Some(self.path.stat(files)?);
                self.does = Does::SaysInfo;
            }
            Does::List | Does::Sums if !self.is_open => {
                if !self.path.stat(files)?.is_folder {
                    return Err(Failure::NotFound);
                }
                (self.is_open, self.from, self.folder) = (true, Some(Place::START), self.path.len());
            }
            Does::List => return self.list(files, spare.room(), link),
            Does::Sums if self.info.is_none() => {
                self.path.cut(self.folder);
                let entry = match self.from {
                    Some(from) => self.path.enter(files, from)?,
                    None => None,
                };
                let Some((info, next)) = entry else {
                    self.does = Does::SaysEnd;
                    return Ok(());
                };
                if !self.is_too_large(&info) {
                    // One that cannot be read has no sum.
                    let file = match files.open(self.path.on_card()) {
                        _ if info.is_folder => None,
                        Err(Error::Unfinished) => return Err(Failure::NotReady),
                        file => file.ok(),
                    };
                    (self.info, self.file) = (Some(info), file);
                    (self.sum, self.is_summed) = (Md5::new(), false);
                }
                self.from = next;
            }
            Does::Read | Does::Sum if self.file.is_none() => {
                self.file = Some(files.open(self.path.on_card())?);
                (self.sum, self.is_summed) = (Md5::new(), false);
            }
            Does::Read | Does::Sum | Does::Sums => {
                let Some(file) = &mut self.file else { return Ok(()) };
                let room = &mut spare.room()[..PART];
                let from = if does == Does::Read { self.at } else { self.sum.count() };
                let count = match files.read(file, from, room) {
                    Err(error) if does == Does::Sums && error != Error::Unfinished => {
                        self.file = None;
                        return Ok(());
                    }
                    count => count?,
                };
                if does != Does::Read {
                    self.sum.add(&room[..count]);
                    self.is_summed = count == 0;
                    return Ok(());
                }
                let end = from + count as u64;
                let has_more = end < file.size();
                if count < PART && has_more {
                    return Err(Failure::Internal);
                }
                let part = Entries { data: &room[..count], ..Entries::ONE };
                if self.tell(link, answer::READ, &part, has_more) {
                    self.at = end;
                    self.does = if has_more { Does::Read } else { Does::Nothing };
                }
            }
            Does::Delete => {
                let remove = match &mut self.remove {
                    Some(remove) if self.is_open => remove,
                    remove => remove.insert(Remove::new(&self.path, self.total != 0)?),
                };
                let is_over = remove.step(files, &mut self.path)?;
                self.is_open = true;
                if is_over {
                    self.does = Does::Says;
                }
            }
            Does::Rename => {
                rename(files, &self.path, spare.target()?)?;
                self.does = Does::Says;
            }
            Does::MakeFolder => {
                self.path.prepare(files)?;
                files.make_folder(self.path.on_card())?;
                self.does = Does::Says;
            }
            Does::Write => return self.write(files, index, spare.room(), link),
            Does::Unpack => {
                spare.target()?.prepare(files)?;
                self.does = Does::Opens;
            }
            _ => {}
        }
        Ok(())
    }

    fn is_too_large(&self, info: &Info) -> bool {
        self.largest > 0 && info.size > self.largest.into()
    }

    /// Says the next files of a folder.
    fn list<const LINKED: usize, B: Blocks>(
        &mut self,
        files: &mut Volume<B>,
        room: &mut [u8],
        link: &RefCell<Link<'_, LINKED>>,
    ) -> Result<(), Failure> {
        let mut found = [None; FILES];
        let (mut count, mut used) = (0, 0);
        let next = self.path.list(files, self.from.unwrap_or(Place::START), &mut |entry| {
            if self.is_too_large(&entry.info) {
                return ControlFlow::Continue(());
            }
            let end = NAMES - AROUND_NAME * (count + 1);
            let name = room.get_mut(used..end).and_then(|rest| entry.name.text(rest));
            let (Some(slot), Some(name)) = (found.get_mut(count), name) else { return ControlFlow::Break(()) };
            *slot = Some((entry.info.is_folder, entry.info.size, name.len()));
            (count, used) = (count + 1, used + name.len());
            ControlFlow::Continue(())
        })?;
        let entries = Entries { found: &found, names: &room[..used], ..Entries::ONE };
        if self.tell(link, answer::LIST, &entries, next.is_some()) {
            self.from = next;
            self.does = if next.is_some() { Does::List } else { Does::Nothing };
        }
        Ok(())
    }

    /// Puts a part of a file on the card, in the hidden file of this slot until the last one is there.
    fn write<const LINKED: usize, B: Blocks>(
        &mut self,
        files: &mut Volume<B>,
        index: usize,
        room: &mut [u8],
        link: &RefCell<Link<'_, LINKED>>,
    ) -> Result<(), Failure> {
        let (_, part) = match &mut self.upload {
            Some(upload) => upload,
            upload => {
                self.has_hidden = true;
                upload.insert((self.ticket, Part::create(files, hidden(index), &self.path)?))
            }
        };
        let mut from = 0;
        loop {
            // Others have the link while the card works. Its program can be gone then.
            let count = {
                let link = link.borrow();
                let (_, heard, _) = link.kept(index).ok_or(Failure::Internal)?;
                let left = heard.bytes(INSIDE + ProtocolFile::DATA).get(from..).unwrap_or_default();
                let count = left.len().min(PART);
                room[..count].copy_from_slice(&left[..count]);
                count
            };
            if count == 0 {
                break;
            }
            part.add(files, &room[..count])?;
            from += count;
        }
        if self.has_more {
            self.does = Does::Nothing;
            return Ok(());
        }
        part.finish(files, &self.path, true)?;
        (self.does, self.has_hidden) = (Does::Says, false);
        Ok(())
    }

    /// Says what there is to say by now.
    #[inline(never)]
    fn say<const LINKED: usize, D: Device>(&mut self, link: &RefCell<Link<'_, LINKED>>, device: &D, changed_at: u32) {
        const PLACES: Entries<'_> = Entries { found: &[Some((true, 0, 3)); 3], names: b"anyintext", ..Entries::ONE };
        if self.does == Does::Facts && !self.say_facts(link, device) {
            return;
        }
        let (mut numbers, mut text) = ([0; 7], [0; 32]);
        let found = [self.info.map(|info| (info.is_folder, info.size, usize::MAX))];
        let mut entries = Entries { found: &found, ..Entries::ONE };
        let mut is_inside = false;
        let is_sum = matches!(self.does, Does::Sum | Does::Sums);
        if self.needs_card() && is_sum {
            return;
        }
        if is_sum && self.file.is_some() {
            text = self.sum.clone().letters();
            entries.sum = &text;
        }
        let number = match self.does {
            Does::Says => answer::EMPTY,
            Does::SaysClock => {
                let Moment { year, month, day, weekday, hour, minute, second } = device.clock();
                let [hour, minute, second, day, month, weekday] =
                    [hour, minute, second, day, month, weekday].map(u64::from);
                (numbers, is_inside) = ([hour, minute, second, day, month, year.into(), weekday], true);
                answer::CLOCK
            }
            Does::SaysSpace => {
                (numbers[0], numbers[1]) = (self.total, self.at);
                answer::SPACE
            }
            Does::Time => {
                numbers[0] = changed_at.into();
                answer::TIME
            }
            Does::SaysPlaces => {
                entries = PLACES;
                answer::LIST
            }
            Does::SaysEnd => {
                entries.found = &[];
                answer::LIST
            }
            Does::SaysInfo => answer::STAT,
            Does::Sum => answer::SUM,
            Does::Sums => {
                let path = self.path.on_card().as_bytes();
                let from = path.iter().rposition(|letter| *letter == b'/').map_or(0, |at| at + 1);
                entries.names = &path[from..];
                answer::LIST
            }
            _ => return,
        };
        let message: &dyn Write = match number {
            answer::EMPTY => &Empty,
            answer::LIST | answer::STAT => &entries,
            answer::SUM => &Texts(&text, &[]),
            _ => &Numbers(&numbers, is_inside),
        };
        let has_more = self.does == Does::Sums;
        // What the entries have of this is not in them any more.
        if tell(link, self.ticket, self.status, number, message, has_more) {
            self.has_moved = true;
            self.info = None;
            if !has_more {
                self.does = Does::Nothing;
            }
        } else {
            self.is_full = true;
        }
    }

    /// Says facts for as long as there is room. True when only the answer that ends them is left.
    fn say_facts<const LINKED: usize, D: Device>(&mut self, link: &RefCell<Link<'_, LINKED>>, device: &D) -> bool {
        let is_property = self.fact == answer::PROPERTY;
        let form = if is_property { Form::Dots } else { Form::Old };
        loop {
            let source = match &self.about {
                About::Device => Source::Device(&device.facts()),
                About::Power(power) => Source::Power(power),
                About::PowerDebug(power) => Source::PowerDebug(power),
            };
            let mut paper = Paper::new();
            let fact = paper.write(&source, self.at as usize, form);
            let next = fact.as_ref().and_then(|fact| fact.next);
            let start = self.start.get(..self.start_length);
            if let Some(fact) = fact
                && (!is_property || start.is_some_and(|start| fact.name.as_bytes().starts_with(start)))
            {
                let message = Texts(fact.name.as_bytes(), fact.value.as_bytes());
                if !self.tell(link, self.fact, &message, is_property || next.is_some()) {
                    return false;
                }
            }
            let Some(next) = next else { break };
            self.at = next as u64;
        }
        self.does = if is_property { Does::Says } else { Does::Nothing };
        is_property
    }

    /// False when there is no room now, and the same has to be said again.
    fn tell<const LINKED: usize>(
        &mut self,
        link: &RefCell<Link<'_, LINKED>>,
        number: u32,
        message: &dyn Write,
        has_more: bool,
    ) -> bool {
        let is_said = tell(link, self.ticket, CommandStatus::Ok, number, message, has_more);
        self.has_moved |= is_said;
        self.is_full = !is_said;
        is_said
    }
}

/// When nobody is there any more it goes nowhere, and the link says so soon.
fn tell<const LINKED: usize>(
    link: &RefCell<Link<'_, LINKED>>,
    ticket: Ticket,
    status: CommandStatus,
    number: u32,
    message: &dyn Write,
    has_more: bool,
) -> bool {
    link.borrow_mut().say(ticket, status, number, message, has_more) != Err(NotSaid::Full)
}

/// Numbers in the fields from 1 on, or the same in a message that is the first field.
struct Numbers<'a>(&'a [u64], bool);

impl Write for Numbers<'_> {
    fn write(&self, to: &mut Writer<'_>) {
        let start = self.1.then(|| to.open(1));
        for (field, number) in (1..).zip(self.0) {
            to.number(field, *number);
        }
        if let Some(start) = start {
            to.close(start);
        }
    }
}

struct Texts<'a>(&'a [u8], &'a [u8]);

impl Write for Texts<'_> {
    fn write(&self, to: &mut Writer<'_>) {
        to.bytes(1, self.0).bytes(2, self.1);
    }
}

/// Files in the first field: whether each is a folder, its size, and how long its name is. The names are one after the
/// other.
#[derive(Clone, Copy)]
struct Entries<'a> {
    found: &'a [Option<(bool, u64, usize)>],
    names: &'a [u8],
    data: &'a [u8],
    sum: &'a [u8],
}

impl Entries<'_> {
    /// A file with nothing in it.
    const ONE: Self = Self { found: &[Some((false, 0, 0))], names: &[], data: &[], sum: &[] };
}

impl Write for Entries<'_> {
    fn write(&self, to: &mut Writer<'_>) {
        let mut names = self.names;
        for (is_folder, size, length) in self.found.iter().flatten() {
            let (name, rest) = names.split_at((*length).min(names.len()));
            names = rest;
            let start = to.open(ListResponse::FILE);
            // There is no more room for a size in the message.
            to.number(ProtocolFile::TYPE, u64::from(*is_folder)).bytes(ProtocolFile::NAME, name);
            to.number(ProtocolFile::SIZE, (*size).min(u32::MAX.into()));
            to.bytes(ProtocolFile::DATA, self.data).bytes(ProtocolFile::MD5SUM, self.sum);
            to.close(start);
        }
    }
}

/// A file takes the place of another one, and a folder does not.
fn rename<B: Blocks>(files: &mut Volume<B>, from: &Path, to: &Path) -> Result<(), Failure> {
    let is_folder = files.stat(from.on_card())?.is_folder;
    to.prepare(files)?;
    if !is_folder {
        return match files.replace(from.on_card(), to.on_card()) {
            Err(Error::IsAFolder) => Err(Failure::Exists),
            result => Ok(result?),
        };
    }
    if from.on_card() == to.on_card() {
        return Err(Failure::BadName);
    }
    match files.rename(from.on_card(), to.on_card()) {
        Err(Error::Exists) if !files.stat(to.on_card())?.is_folder => Err(Failure::BadName),
        result => Ok(result?),
    }
}

/// None when the clock cannot hold it. Upstream writes it all the same.
fn moment_of([hour, minute, second, day, month, year, weekday]: [u32; 7]) -> Option<Moment> {
    let small = |part: u32| part.min(u8::MAX.into()) as u8;
    let mut moment = Moment {
        year: u16::try_from(year).ok()?,
        month: small(month),
        day: small(day),
        weekday: small(weekday),
        hour: small(hour),
        minute: small(minute),
        second: small(second),
    };
    if moment.weekday == 0 {
        // Not every program says it.
        moment.weekday = moment.weekday_of_date();
    }
    moment.is_valid().then_some(moment)
}
