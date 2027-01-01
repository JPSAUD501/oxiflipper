// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, ops::ControlFlow};

use oxiflipper_hash::Md5;
use oxiflipper_link::{Asked as What, Link, NotSaid, Ticket};
use oxiflipper_protocol::{
    pb::{CommandStatus, HeardMainContent, SaidMainContent},
    property, storage as messages,
    system::{self, RebootRequestRebootMode},
};
use oxiflipper_storage::{Blocks, Error, File, Info, Place, Space, Storage};

use crate::{
    Card, Device, End, Failure, Moment, NotOpen, Path, Power, PowerDebug, Unpacked,
    facts::{self, Fact, Form, LONGEST_NAME, Paper},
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

/// Carries out the old messages about files, about what the device is and about its keys, for as many programs as the
/// link has.
///
/// ```text
/// Order::Do { ticket, asked: Asked::Old(asked), has_more, .. } if Messages::takes(&asked)  ->  link.keep(ticket, has_more)
/// then, until it is false  ->  messages.work(..)
/// ```
///
/// The work borrows the link only for as long as it reads what was asked and says an answer, never while it waits for the
/// card. So whoever shares the link goes on with orders, keys and jobs meanwhile. The work can be dropped where it waits:
/// what it did not finish goes on with the next call, except for a request that it had only begun. That one is answered as
/// an error, because nobody knows how far it came.
pub struct Messages<const SESSIONS: usize> {
    slots: [Slot; SESSIONS],
    other: Path,
    room: [u8; NAMES],
}

/// What the program in this place of the link waits for. Its next request comes after the answer to the one before.
struct Slot {
    /// What it is about.
    path: Path,
    job: Option<(Ticket, Job)>,
    /// A file that is not whole yet. Between two parts of it the program can ask for anything that is not about files, so
    /// this is no job, and the path is still the one of the file then.
    upload: Option<Upload>,
    /// There can be a hidden file with the number of this slot.
    has_hidden: bool,
    /// An archive can be open for it.
    unpacks: bool,
}

/// A file that is not whole yet, for as long as its program sends the rest of it.
struct Upload {
    ticket: Ticket,
    part: Part,
    /// A part goes to the card. As with [`Job::Begins`], nobody finds this unless the call was dropped.
    is_adding: bool,
}

impl Slot {
    /// Stops it when its job is over, or when nobody waits for it any more.
    async fn stop_unpacking<C: Card>(&mut self, card: &mut C) {
        if self.unpacks && !matches!(self.job, Some((_, Job::Unpack))) {
            card.stop_unpacking().await;
            card.changed();
            self.unpacks = false;
        }
    }
}

#[allow(clippy::large_enum_variant, reason = "each program has room for the largest one, and there is no heap")]
enum Job {
    Say(Answer),
    /// It is not begun to its end. Whoever finds this at the next call knows that it was dropped.
    Begins,
    Facts {
        about: About,
        at: Option<usize>,
        asked: Asked,
    },
    List {
        from: Option<Place>,
        largest: u32,
    },
    /// The same, with the sum of each file, and so one by one.
    Sums {
        from: Option<Place>,
        largest: u32,
        now: Option<(Info, Option<Sum>)>,
        folder: usize,
    },
    Read {
        file: File,
        at: u64,
    },
    Delete(Remove),
    /// It takes a while to count.
    Space,
    Sum(Sum),
    Unpack,
}

struct Sum {
    file: File,
    sum: Md5,
    is_done: bool,
}

/// All there is to say about something that was done.
#[derive(Clone, Copy)]
enum Answer {
    Status(CommandStatus),
    Space(Space),
    /// When something on the card changed last.
    Time,
    Stat(Info),
    Clock(Moment),
    /// The places that a path can start with.
    Places,
}

enum About {
    Device,
    Power(Power),
    PowerDebug(PowerDebug),
}

/// Which message asked for the facts.
#[derive(Clone, Copy)]
enum Asked {
    Info,
    Power,
    /// Only those that start with this.
    Property {
        start: [u8; LONGEST_NAME],
        length: usize,
    },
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
        Self {
            slots: [const { Slot { path: Path::EMPTY, job: None, upload: None, has_hidden: false, unpacks: false } };
                SESSIONS],
            other: Path::EMPTY,
            room: [0; NAMES],
        }
    }

    /// Whether it is about any of this. Another area has to answer the others.
    pub fn takes(asked: &HeardMainContent<'_>) -> bool {
        matches!(
            asked,
            HeardMainContent::StorageInfoRequest(_)
                | HeardMainContent::StorageTimestampRequest(_)
                | HeardMainContent::StorageStatRequest(_)
                | HeardMainContent::StorageListRequest(_)
                | HeardMainContent::StorageReadRequest(_)
                | HeardMainContent::StorageWriteRequest(_)
                | HeardMainContent::StorageDeleteRequest(_)
                | HeardMainContent::StorageMkdirRequest(_)
                | HeardMainContent::StorageMd5sumRequest(_)
                | HeardMainContent::StorageRenameRequest(_)
                | HeardMainContent::StorageTarExtractRequest(_)
                | HeardMainContent::SystemDeviceInfoRequest
                | HeardMainContent::SystemPowerInfoRequest
                | HeardMainContent::PropertyGetRequest(_)
                | HeardMainContent::SystemGetDatetimeRequest
                | HeardMainContent::SystemSetDatetimeRequest(_)
                | HeardMainContent::SystemRebootRequest(_)
                | HeardMainContent::SystemFactoryResetRequest
                | HeardMainContent::SystemPlayAudiovisualAlertRequest
                | HeardMainContent::GuiSendInputEventRequest(_)
                | HeardMainContent::GuiSendAsciiEventRequest(_)
                | HeardMainContent::DesktopUnlockRequest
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
        let mut round = Round::default();
        for slot in &mut self.slots {
            slot.job.take_if(|(ticket, _)| !link.borrow().waits_for(*ticket));
            slot.upload.take_if(|upload| !link.borrow().waits_for(upload.ticket));
            slot.stop_unpacking(card).await;
        }
        let mut is_unpacking = self.slots.iter().any(|slot| slot.unpacks);
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if slot.has_hidden && slot.upload.is_none() {
                // Otherwise it goes with the next thing that this program asks for.
                if let Ok(mut storage) = card.storage().await {
                    part::forget(&mut *storage, hidden(index)).await;
                    slot.has_hidden = false;
                }
            }
            round.has_moved |= link.borrow().kept(index).is_some();
            hear(index, slot, &mut self.other, &mut self.room, link, device, card, is_unpacking).await;
            is_unpacking |= slot.unpacks;
            let Some((ticket, job)) = &mut slot.job else { continue };
            let mut way = Way { link, ticket: *ticket, is_full: false, has_moved: false };
            let is_over = match step(job, &mut slot.path, &mut self.room, &mut way, device, card).await {
                Ok(is_over) => is_over,
                Err(failure) => {
                    *job = Job::Say(Answer::Status(failure.status()));
                    false
                }
            };
            round.has_moved |= way.has_moved;
            round.goes_on |= !is_over && !way.is_full;
            if is_over {
                slot.job = None;
            }
        }
        round
    }
}

/// Takes over what the program in this place asked for, or the next part of it. `is_unpacking` is whether the card has an
/// archive open already, and it can only have one.
#[allow(clippy::too_many_arguments, reason = "the parts of `Messages` that this place may use, and the ways out")]
async fn hear<const LINKED: usize, D: Device, C: Card>(
    index: usize,
    slot: &mut Slot,
    other: &mut Path,
    room: &mut [u8; NAMES],
    link: &RefCell<Link<'_, LINKED>>,
    device: &mut D,
    card: &mut C,
    is_unpacking: bool,
) {
    let Some((ticket, later, has_more)) = begin(index, slot, other, link, device) else { return };
    let result = match later {
        Later::Write => {
            let result = write(card, ticket, slot, index, room, link, has_more).await;
            if result.is_ok() && has_more {
                let mut link = link.borrow_mut();
                link.let_go(ticket);
                link.go_on(ticket);
                return;
            }
            slot.upload = None;
            result.map(|()| Job::Say(Answer::Status(CommandStatus::Ok)))
        }
        Later::File(what) => carry_out(card, &mut slot.path, other, what).await,
        Later::Unpack if is_unpacking => Ok(Job::Say(Answer::Status(CommandStatus::ErrorStorageAlreadyOpen))),
        Later::Unpack => {
            slot.unpacks = true;
            unpack(card, &slot.path, other).await
        }
        Later::Power(asked) => Ok(Job::Facts { about: About::Power(device.power().await), at: Some(0), asked }),
        Later::PowerDebug(asked) => {
            Ok(Job::Facts { about: About::PowerDebug(device.power_debug().await), at: Some(0), asked })
        }
    };
    link.borrow_mut().let_go(ticket);
    slot.job = Some((ticket, result.unwrap_or_else(failed)));
}

const fn failed(failure: Failure) -> Job {
    Job::Say(Answer::Status(failure.status()))
}

/// What is left to do of a request once it was read.
#[derive(Clone, Copy)]
enum Later {
    Write,
    File(Does),
    Unpack,
    Power(Asked),
    PowerDebug(Asked),
}

#[allow(clippy::large_enum_variant, reason = "it goes from here to its place, and there is no heap to put it in")]
enum Heard {
    Later(Later),
    /// Only its answer is left.
    Now(Job),
    /// The device is about to start again, and nobody waits for an answer.
    Ends,
}

/// What to do with a file, whose path was taken.
#[derive(Clone, Copy)]
enum Does {
    Space,
    Stat,
    List { largest: u32, has_sums: bool },
    Read,
    Sum,
    Delete { is_recursive: bool },
    Rename,
    MakeFolder,
}

/// Reads what was asked, and does what needs no waiting.
#[inline(never)]
fn begin<const LINKED: usize, D: Device>(
    index: usize,
    slot: &mut Slot,
    other: &mut Path,
    link: &RefCell<Link<'_, LINKED>>,
    device: &mut D,
) -> Option<(Ticket, Later, bool)> {
    let mut own = link.borrow_mut();
    let (ticket, What::Old(asked), has_more) = own.kept(index)? else { return None };
    let Slot { path, job, upload, .. } = slot;
    // The program can have left it while something else waited for the card.
    upload.take_if(|upload| !own.waits_for(upload.ticket));
    if let Some(upload) = upload.as_mut().filter(|upload| upload.ticket == ticket && !upload.is_adding) {
        // The path came with the first part.
        upload.is_adding = true;
        return Some((ticket, Later::Write, has_more));
    }
    let was_dropped =
        job.as_ref().is_some_and(|job| job.0 == ticket) || upload.take_if(|upload| upload.ticket == ticket).is_some();
    // Where that was dropped, what is left of it says that it went wrong.
    *job = Some((ticket, Job::Begins));
    if was_dropped {
        own.let_go(ticket);
        return None;
    }
    let result = match read_file_request(path, other, &asked) {
        Some(Ok(Ok(later))) => Heard::Later(later),
        Some(Ok(Err(answer))) => Heard::Now(Job::Say(answer)),
        Some(Err(failure)) => Heard::Now(failed(failure)),
        None => hear_about_device(device, &asked),
    };
    let now = match result {
        Heard::Later(later) => return Some((ticket, later, has_more)),
        Heard::Now(now) => Some(now),
        Heard::Ends => None,
    };
    *job = now.map(|now| (ticket, now));
    own.let_go(ticket);
    None
}

/// The number of the hidden file of a slot. The one of the commands comes before these.
fn hidden(slot: usize) -> u8 {
    crate::files::COPY + 1 + slot as u8
}

/// The way back to who asked.
struct Way<'l, 'r, const LINKED: usize> {
    link: &'l RefCell<Link<'r, LINKED>>,
    ticket: Ticket,
    is_full: bool,
    has_moved: bool,
}

impl<const LINKED: usize> Way<'_, '_, LINKED> {
    /// False when there is no room now, and the same has to be said again. When nobody is there any more it goes nowhere,
    /// and the link says so soon.
    fn say(&mut self, status: CommandStatus, content: SaidMainContent<'_>, has_more: bool) -> bool {
        self.is_full = self.link.borrow_mut().say(self.ticket, status, content, has_more) == Err(NotSaid::Full);
        self.has_moved |= !self.is_full;
        !self.is_full
    }
}

/// Does the next piece. True when that was the last one.
///
/// Nothing in the job changes before what it waits for is done, so a piece that was dropped is only done again.
async fn step<const LINKED: usize, D: Device, C: Card>(
    job: &mut Job,
    path: &mut Path,
    room: &mut [u8; NAMES],
    way: &mut Way<'_, '_, LINKED>,
    device: &mut D,
    card: &mut C,
) -> Result<bool, Failure> {
    use CommandStatus::Ok as Fine;
    match job {
        Job::Say(answer) => return Ok(say_answer(way, *answer, card.changed_at())),
        Job::Begins => {
            card.changed();
            *job = Job::Say(Answer::Status(CommandStatus::Error));
        }
        Job::Facts { about, at, asked } => {
            while at.is_some() {
                if !say_next_fact(way, about, at, asked, device) {
                    return Ok(false);
                }
            }
            return Ok(!matches!(asked, Asked::Property { .. }) || way.say(Fine, SaidMainContent::Empty, false));
        }
        Job::List { from, largest } => {
            let next = list(&mut *card.storage().await?, path, *from, *largest, room, way).await?;
            if let Some(next) = next {
                *from = next;
                return Ok(next.is_none());
            }
        }
        Job::Sums { from, largest, now, folder } => {
            if let Some((info, sum)) = now {
                if let Some(going) = sum
                    && !going.is_done
                {
                    if going.step(&mut *card.storage().await?, room).await.is_err() {
                        *sum = None;
                    }
                    return Ok(false);
                }
                let text = sum.as_ref().map(Sum::text);
                let md5sum = text.as_ref().and_then(|text| str::from_utf8(text).ok()).unwrap_or_default();
                let name = path.on_card().rsplit('/').next().unwrap_or_default();
                let file = messages::File { md5sum, ..file_of(info, name) };
                if way.say(Fine, SaidMainContent::StorageListResponse(messages::ListResponse { file: &[file] }), true) {
                    *now = None;
                }
                return Ok(false);
            }
            path.cut(*folder);
            let mut guard = card.storage().await?;
            let entry = match *from {
                Some(from) => path.enter(&mut *guard, from).await?,
                None => None,
            };
            let Some((info, next)) = entry else {
                *from = None;
                let end = SaidMainContent::StorageListResponse(messages::ListResponse { file: &[] });
                return Ok(way.say(Fine, end, false));
            };
            if !is_too_large(&info, *largest) {
                // One that cannot be read has no sum.
                let file = if info.is_folder { None } else { guard.open(path.on_card()).await.ok() };
                *now = Some((info, file.map(Sum::new)));
            }
            *from = next;
        }
        Job::Read { file, at } => {
            let count = card.storage().await?.read(file, *at, &mut room[..PART]).await?;
            let end = *at + count as u64;
            if count < PART && end < file.size() {
                return Err(Failure::Internal);
            }
            let part = messages::File { data: &room[..count], ..messages::File::default() };
            let has_more = end < file.size();
            let part = SaidMainContent::StorageReadResponse(messages::ReadResponse { file: Some(part) });
            if way.say(Fine, part, has_more) {
                *at = end;
                return Ok(!has_more);
            }
        }
        Job::Space => {
            if let Some(space) = part::space(&mut *card.storage().await?).await? {
                *job = Job::Say(Answer::Space(space));
            }
        }
        Job::Delete(remove) => {
            let result = remove.step(&mut *card.storage().await?, path).await;
            card.changed();
            *job = match result {
                Ok(true) => Job::Say(Answer::Status(CommandStatus::Ok)),
                Ok(false) => return Ok(false),
                // Which one of the files it was, nobody would know.
                Err(_) => Job::Say(Answer::Status(CommandStatus::Error)),
            };
        }
        Job::Sum(sum) if sum.is_done => {
            let text = sum.text();
            let md5sum = str::from_utf8(&text).unwrap_or_default();
            let content = SaidMainContent::StorageMd5sumResponse(messages::Md5sumResponse { md5sum });
            return Ok(way.say(Fine, content, false));
        }
        Job::Sum(sum) => sum.step(&mut *card.storage().await?, room).await?,
        Job::Unpack => {
            let status = match card.go_on_unpacking(room).await {
                Unpacked::More => return Ok(false),
                // It is not on the card yet. Programs that speak this know no other names.
                Unpacked::File(length) | Unpacked::Folder(length) if room[..length].is_ascii() => return Ok(false),
                Unpacked::File(_) | Unpacked::Folder(_) => CommandStatus::ErrorStorageInvalidName,
                Unpacked::Done => CommandStatus::Ok,
                Unpacked::Failed => CommandStatus::ErrorStorageInternal,
            };
            card.changed();
            *job = Job::Say(Answer::Status(status));
        }
    }
    Ok(false)
}

impl Sum {
    const fn new(file: File) -> Self {
        Self { file, sum: Md5::new(), is_done: false }
    }

    async fn step<B: Blocks>(&mut self, storage: &mut Storage<B>, room: &mut [u8]) -> Result<(), Failure> {
        let room = &mut room[..PART];
        let count = storage.read(&mut self.file, self.sum.count(), room).await?;
        self.sum.add(&room[..count]);
        self.is_done = count == 0;
        Ok(())
    }

    fn text(&self) -> [u8; 32] {
        self.sum.clone().letters()
    }
}

// What is `inline(never)` here puts something together on the stack, and is off it again when a file waits for the card.

#[inline(never)]
fn say_answer<const LINKED: usize>(way: &mut Way<'_, '_, LINKED>, answer: Answer, timestamp: u32) -> bool {
    const PLACES: [messages::File<'_>; 3] = [place("any"), place("int"), place("ext")];
    let mut status = CommandStatus::Ok;
    let content = match answer {
        Answer::Status(new) => {
            status = new;
            SaidMainContent::Empty
        }
        Answer::Space(space) => SaidMainContent::StorageInfoResponse(messages::InfoResponse {
            total_space: space.total,
            free_space: space.free,
        }),
        Answer::Time => SaidMainContent::StorageTimestampResponse(messages::TimestampResponse { timestamp }),
        Answer::Stat(info) => {
            SaidMainContent::StorageStatResponse(messages::StatResponse { file: Some(file_of(&info, "")) })
        }
        Answer::Clock(now) => {
            let datetime = system::DateTime {
                hour: now.hour.into(),
                minute: now.minute.into(),
                second: now.second.into(),
                day: now.day.into(),
                month: now.month.into(),
                year: now.year.into(),
                weekday: now.weekday.into(),
            };
            SaidMainContent::SystemGetDatetimeResponse(system::GetDateTimeResponse { datetime: Some(datetime) })
        }
        Answer::Places => SaidMainContent::StorageListResponse(messages::ListResponse { file: &PLACES }),
    };
    way.say(status, content, false)
}

const fn place(name: &'static str) -> messages::File<'static> {
    messages::File { r#type: messages::FileType::Dir, name, size: 0, data: &[], md5sum: "" }
}

/// Says the first fact from `at` on, and where the next one is. False when there was no room to say it.
#[inline(never)]
fn say_next_fact<const LINKED: usize, D: Device>(
    way: &mut Way<'_, '_, LINKED>,
    about: &About,
    at: &mut Option<usize>,
    asked: &Asked,
    device: &D,
) -> bool {
    let Some(from) = *at else { return true };
    let mut paper = Paper::new();
    let form = if let Asked::Property { .. } = asked { Form::Dots } else { Form::Old };
    let fact = match about {
        About::Device => paper.write(facts::DEVICE, from, &device.facts(), form),
        About::Power(power) => paper.write(facts::POWER, from, power, form),
        About::PowerDebug(power) => paper.write(facts::POWER_DEBUG, from, power, form),
    };
    let next = match fact {
        Some(fact) if !say_fact(way, &fact, asked) => return false,
        Some(fact) => fact.next,
        None => None,
    };
    *at = next;
    true
}

fn say_fact<const LINKED: usize>(way: &mut Way<'_, '_, LINKED>, fact: &Fact<'_>, asked: &Asked) -> bool {
    let (key, value) = (fact.name, fact.value);
    let has_more = fact.next.is_some();
    match asked {
        Asked::Info => {
            let content = SaidMainContent::SystemDeviceInfoResponse(system::DeviceInfoResponse { key, value });
            way.say(CommandStatus::Ok, content, has_more)
        }
        Asked::Power => {
            let content = SaidMainContent::SystemPowerInfoResponse(system::PowerInfoResponse { key, value });
            way.say(CommandStatus::Ok, content, has_more)
        }
        Asked::Property { start, length } if key.as_bytes().starts_with(&start[..*length]) => {
            let content = SaidMainContent::PropertyGetResponse(property::GetResponse { key, value });
            way.say(CommandStatus::Ok, content, true)
        }
        Asked::Property { .. } => true,
    }
}

fn file_of<'a>(info: &Info, name: &'a str) -> messages::File<'a> {
    messages::File {
        r#type: if info.is_folder { messages::FileType::Dir } else { messages::FileType::File },
        name,
        // There is no more room for it in the message.
        size: u32::try_from(info.size).unwrap_or(u32::MAX),
        ..messages::File::default()
    }
}

fn is_too_large(info: &Info, largest: u32) -> bool {
    largest > 0 && info.size > largest.into()
}

/// Says the next files of a folder, and gives where it goes on. None when there was no room to say it.
async fn list<const LINKED: usize, B: Blocks>(
    storage: &mut Storage<B>,
    path: &Path,
    from: Option<Place>,
    largest: u32,
    room: &mut [u8; NAMES],
    way: &mut Way<'_, '_, LINKED>,
) -> Result<Option<Option<Place>>, Failure> {
    let mut found = [None; FILES];
    let (mut count, mut used) = (0, 0);
    let next = path
        .list(storage, from.unwrap_or(Place::START), &mut |entry| {
            if is_too_large(&entry.info, largest) {
                return ControlFlow::Continue(());
            }
            let end = NAMES - AROUND_NAME * (count + 1);
            let name = room.get_mut(used..end).and_then(|rest| entry.name.text(rest));
            let (Some(slot), Some(name)) = (found.get_mut(count), name) else { return ControlFlow::Break(()) };
            *slot = Some((entry.info, name.len()));
            (count, used) = (count + 1, used + name.len());
            ControlFlow::Continue(())
        })
        .await?;
    Ok(say_files(way, &found[..count], &room[..used], next.is_some()).then_some(next))
}

/// What is known of a file, and how long its name is.
type Seen = Option<(Info, usize)>;

/// The names are one after the other.
#[inline(never)]
fn say_files<const LINKED: usize>(way: &mut Way<'_, '_, LINKED>, found: &[Seen], names: &[u8], has_more: bool) -> bool {
    let mut files = [messages::File::default(); FILES];
    let mut names = names;
    for (file, (info, length)) in files.iter_mut().zip(found.iter().flatten()) {
        let (name, rest) = names.split_at(*length);
        names = rest;
        *file = file_of(info, str::from_utf8(name).unwrap_or_default());
    }
    let file = &files[..found.len()];
    way.say(CommandStatus::Ok, SaidMainContent::StorageListResponse(messages::ListResponse { file }), has_more)
}

/// Puts a part of a file on the card, in the hidden file of this slot until the last one is there. The file stays in the
/// slot meanwhile, or it would be in the future too, and that is the largest one that a session has.
async fn write<const LINKED: usize, C: Card>(
    card: &mut C,
    ticket: Ticket,
    slot: &mut Slot,
    index: usize,
    room: &mut [u8; NAMES],
    link: &RefCell<Link<'_, LINKED>>,
    has_more: bool,
) -> Result<(), Failure> {
    let Slot { path, job, upload, has_hidden, .. } = slot;
    let mut guard = card.storage().await?;
    let storage = &mut *guard;
    let Upload { part, is_adding, .. } = match upload {
        Some(upload) => upload,
        None => {
            *has_hidden = true;
            let part = Part::create(storage, hidden(index), path).await?;
            *job = None;
            upload.insert(Upload { ticket, part, is_adding: true })
        }
    };
    let mut from = 0;
    loop {
        let count = copy(&link.borrow(), index, from, &mut room[..PART]).ok_or(Failure::Internal)?;
        if count == 0 {
            break;
        }
        part.add(storage, &room[..count]).await?;
        from += count;
    }
    if has_more {
        *is_adding = false;
        return Ok(());
    }
    part.finish(storage, path, true).await?;
    *has_hidden = false;
    drop(guard);
    card.changed();
    Ok(())
}

async fn unpack<C: Card>(card: &mut C, archive: &Path, folder: &Path) -> Result<Job, Failure> {
    folder.prepare(&mut *card.storage().await?).await?;
    Ok(match card.unpack(archive.on_card(), folder.on_card()).await {
        Ok(()) => Job::Unpack,
        Err(NotOpen::NoArchive) => Job::Say(Answer::Status(CommandStatus::ErrorStorageInvalidParameter)),
        Err(NotOpen::NoCode(_)) => Job::Say(Answer::Status(CommandStatus::ErrorStorageInternal)),
    })
}

/// Takes the paths of an archive, whose files come out with [`Job::Unpack`] once it is open.
fn read_archive(
    path: &mut Path,
    other: &mut Path,
    asked: &messages::TarExtractRequest<'_>,
) -> Result<Result<Later, Answer>, Failure> {
    let refused = |status| Ok(Err(Answer::Status(status)));
    if !asked.out_path.is_ascii() {
        return refused(CommandStatus::ErrorStorageInvalidName);
    }
    if path.set(asked.tar_path).is_err() {
        return refused(CommandStatus::ErrorStorageInvalidParameter);
    }
    other.set(asked.out_path)?;
    Ok(Ok(Later::Unpack))
}

/// Copies what came of a file from there on. None when its program is gone.
fn copy<const LINKED: usize>(link: &Link<'_, LINKED>, index: usize, from: usize, into: &mut [u8]) -> Option<usize> {
    let (_, What::Old(HeardMainContent::StorageWriteRequest(asked)), _) = link.kept(index)? else { return None };
    let left = asked.file.map_or(&[][..], |file| file.data).get(from..).unwrap_or_default();
    let count = left.len().min(into.len());
    into[..count].copy_from_slice(&left[..count]);
    Some(count)
}

/// None when it is not about files. Takes the paths, and says what is left to do, or the answer when that is all.
fn read_file_request(
    path: &mut Path,
    other: &mut Path,
    asked: &HeardMainContent<'_>,
) -> Option<Result<Result<Later, Answer>, Failure>> {
    let (text, what) = match asked {
        HeardMainContent::StorageWriteRequest(asked) => return Some(path.set(asked.path).map(|()| Ok(Later::Write))),
        HeardMainContent::StorageTarExtractRequest(asked) => return Some(read_archive(path, other, asked)),
        HeardMainContent::StorageInfoRequest(asked) => (asked.path, Some(Does::Space)),
        HeardMainContent::StorageTimestampRequest(asked) => (asked.path, None),
        HeardMainContent::StorageStatRequest(asked) => (asked.path, Some(Does::Stat)),
        HeardMainContent::StorageListRequest(asked) if asked.path == "/" => return Some(Ok(Err(Answer::Places))),
        HeardMainContent::StorageListRequest(asked) => {
            (asked.path, Some(Does::List { largest: asked.filter_max_size, has_sums: asked.include_md5 }))
        }
        HeardMainContent::StorageReadRequest(asked) => (asked.path, Some(Does::Read)),
        HeardMainContent::StorageDeleteRequest(asked) => {
            (asked.path, Some(Does::Delete { is_recursive: asked.recursive }))
        }
        HeardMainContent::StorageMkdirRequest(asked) => (asked.path, Some(Does::MakeFolder)),
        HeardMainContent::StorageMd5sumRequest(asked) => (asked.path, Some(Does::Sum)),
        HeardMainContent::StorageRenameRequest(asked) => (asked.old_path, Some(Does::Rename)),
        _ => return None,
    };
    if text.is_empty() && matches!(what, Some(Does::Delete { .. } | Does::MakeFolder | Does::Sum)) {
        return Some(Ok(Err(Answer::Status(CommandStatus::ErrorInvalidParameters))));
    }
    let taken = path.set(text).and_then(|()| match asked {
        HeardMainContent::StorageRenameRequest(asked) => other.set(asked.new_path),
        _ => Ok(()),
    });
    Some(taken.map(|()| what.map(Later::File).ok_or(Answer::Time)))
}

async fn carry_out<C: Card>(card: &mut C, path: &mut Path, other: &Path, what: Does) -> Result<Job, Failure> {
    let say = |answer| Ok(Job::Say(answer));
    let mut guard = card.storage().await?;
    let storage = &mut *guard;
    let on_card = path.on_card();
    match what {
        Does::Space => {
            return Ok(part::space(storage).await?.map_or(Job::Space, |space| Job::Say(Answer::Space(space))));
        }
        // Upstream does not know the root of a card as a folder here.
        Does::Stat if on_card.is_empty() => return Err(Failure::BadName),
        Does::Stat => return say(Answer::Stat(path.stat(storage).await?)),
        Does::List { largest, has_sums } => {
            if !path.stat(storage).await?.is_folder {
                return Err(Failure::NotFound);
            }
            let from = Some(Place::START);
            return Ok(if has_sums {
                Job::Sums { from, largest, now: None, folder: path.len() }
            } else {
                Job::List { from, largest }
            });
        }
        Does::Read => return Ok(Job::Read { file: storage.open(on_card).await?, at: 0 }),
        Does::Sum => return Ok(Job::Sum(Sum::new(storage.open(on_card).await?))),
        Does::Delete { is_recursive } => {
            let remove = Remove::new(path, is_recursive)?;
            match part::delete(storage, path).await {
                Ok(true) | Err(Error::NotFound) => {}
                Ok(false) => return Ok(Job::Delete(remove)),
                Err(Error::NotEmpty) if is_recursive => return Ok(Job::Delete(remove)),
                Err(error) => return Err(error.into()),
            }
        }
        Does::Rename => rename(storage, path, other).await?,
        Does::MakeFolder => {
            path.prepare(storage).await?;
            storage.make_folder(on_card).await?;
        }
    }
    drop(guard);
    card.changed();
    say(Answer::Status(CommandStatus::Ok))
}

/// A file takes the place of another one, and a folder does not.
async fn rename<B: Blocks>(storage: &mut Storage<B>, from: &Path, to: &Path) -> Result<(), Failure> {
    let is_folder = storage.stat(from.on_card()).await?.is_folder;
    to.prepare(storage).await?;
    if !is_folder {
        return match storage.replace(from.on_card(), to.on_card()).await {
            Err(Error::IsAFolder) => Err(Failure::Exists),
            result => Ok(result?),
        };
    }
    if from.on_card() == to.on_card() {
        return Err(Failure::BadName);
    }
    match storage.rename(from.on_card(), to.on_card()).await {
        Err(Error::Exists) if !storage.stat(to.on_card()).await?.is_folder => Err(Failure::BadName),
        result => Ok(result?),
    }
}

fn hear_about_device<D: Device>(device: &mut D, asked: &HeardMainContent<'_>) -> Heard {
    let facts = |asked, at| Heard::Now(Job::Facts { about: About::Device, at, asked });
    let mut status = CommandStatus::Ok;
    match asked {
        HeardMainContent::SystemDeviceInfoRequest => return facts(Asked::Info, Some(0)),
        HeardMainContent::SystemPowerInfoRequest => return Heard::Later(Later::Power(Asked::Power)),
        HeardMainContent::PropertyGetRequest(asked) => {
            let (about, rest) = asked.key.split_once('.').unwrap_or((asked.key, ""));
            let mut start = [0; LONGEST_NAME];
            let length = rest.len().min(LONGEST_NAME);
            start[..length].copy_from_slice(&rest.as_bytes()[..length]);
            let property = Asked::Property { start, length };
            match about {
                // No name is that long.
                "devinfo" | "pwrinfo" | "pwrdebug" if rest.len() > LONGEST_NAME => return facts(property, None),
                "devinfo" => return facts(property, Some(0)),
                "pwrinfo" => return Heard::Later(Later::Power(property)),
                "pwrdebug" => return Heard::Later(Later::PowerDebug(property)),
                _ => status = CommandStatus::ErrorInvalidParameters,
            }
        }
        HeardMainContent::SystemGetDatetimeRequest => return Heard::Now(Job::Say(Answer::Clock(device.clock()))),
        HeardMainContent::SystemSetDatetimeRequest(asked) => match asked.datetime.and_then(moment_of) {
            Some(now) => device.set_clock(now),
            None => status = CommandStatus::ErrorInvalidParameters,
        },
        HeardMainContent::SystemRebootRequest(asked) => {
            let end = match asked.mode {
                RebootRequestRebootMode::Os => End::Restart,
                RebootRequestRebootMode::Dfu => End::Dfu,
                RebootRequestRebootMode::Update => End::Update,
            };
            if device.end(end) {
                return Heard::Ends;
            }
            status = CommandStatus::ErrorNotImplemented;
        }
        HeardMainContent::SystemFactoryResetRequest => {
            if device.end(End::FactoryReset) {
                return Heard::Ends;
            }
            status = CommandStatus::ErrorNotImplemented;
        }
        HeardMainContent::SystemPlayAudiovisualAlertRequest => device.alert(),
        HeardMainContent::GuiSendInputEventRequest(event) => device.press(event.key, event.r#type),
        HeardMainContent::GuiSendAsciiEventRequest(event) => match u8::try_from(event.value) {
            Ok(letter) => device.letter(letter),
            Err(_) => status = CommandStatus::ErrorInvalidParameters,
        },
        HeardMainContent::DesktopUnlockRequest => device.unlock(),
        _ => status = CommandStatus::ErrorNotImplemented,
    }
    Heard::Now(Job::Say(Answer::Status(status)))
}

/// None when the clock cannot hold it. Upstream writes it all the same.
fn moment_of(date: system::DateTime) -> Option<Moment> {
    let small = |part: u32| u8::try_from(part).unwrap_or(u8::MAX);
    let mut moment = Moment {
        year: u16::try_from(date.year).ok()?,
        month: small(date.month),
        day: small(date.day),
        weekday: small(date.weekday),
        hour: small(date.hour),
        minute: small(date.minute),
        second: small(date.second),
    };
    if moment.weekday == 0 {
        // Not every program says it.
        moment.weekday = moment.weekday_of_date();
    }
    moment.is_valid().then_some(moment)
}
