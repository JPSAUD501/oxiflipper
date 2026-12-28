// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_hash::Md5;
use oxiflipper_link::{Link, NotSaid, Ticket};
use oxiflipper_protocol::{
    pb::{CommandStatus, HeardMainContent, SaidMainContent},
    property, storage as messages,
    system::{self, RebootRequestRebootMode},
};
use oxiflipper_storage::{Blocks, Error, File, Info, Place, Space, Storage};

use crate::{
    Card, Device, End, Failure, Moment, Path, Power, PowerDebug, Unpacked,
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
/// Order::Do { ticket, asked: Asked::Old(asked), has_more, .. }  ->  messages.hear(..)
/// Order::Abandon(ticket)  ->  messages.abandon(..)
/// then, until it is false  ->  messages.work(..)
/// ```
///
/// Each of these can be dropped where it waits. What [`Messages::work`] did not finish goes on with the next call, and
/// what [`Messages::hear`] did not finish is answered as an error, because nobody knows how far it came.
pub struct Messages<const SESSIONS: usize> {
    slots: [Slot; SESSIONS],
    other: Path,
    room: [u8; NAMES],
}

/// What one program waits for. The link gives the next request of a program after the answer to the one before.
struct Slot {
    /// What it is about.
    path: Path,
    job: Option<(Ticket, Job)>,
    /// There can be a hidden file with the number of this slot.
    has_hidden: bool,
    /// The card unpacks an archive for this one, until it is told to stop.
    is_unpacking: bool,
}

impl Slot {
    /// Stops it when its job is over, or when nobody waits for it any more.
    async fn stop_unpacking<C: Card>(&mut self, card: &mut C) {
        if self.is_unpacking && !matches!(self.job, Some((_, Job::Unpack))) {
            card.stop_unpacking().await;
            card.changed();
            self.is_unpacking = false;
        }
    }
}

#[allow(clippy::large_enum_variant, reason = "each program has room for the largest one, and there is no heap")]
enum Job {
    Say(Answer),
    /// It is not heard to its end. Whoever finds this after the call knows that it was dropped.
    Broken,
    Write {
        part: Part,
        now: Writing,
    },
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

/// How far the last part is that came of a file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Writing {
    /// It goes to the card. As with [`Job::Broken`], nobody finds this unless the call was dropped.
    Adds,
    /// It is on the card, and the link does not know it yet.
    Added,
    /// The next part has to come first.
    Waits,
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
    Time(u32),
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

impl<const SESSIONS: usize> Default for Messages<SESSIONS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const SESSIONS: usize> Messages<SESSIONS> {
    /// Build it where it stays, as with `StaticCell::init_with`.
    pub const fn new() -> Self {
        Self {
            slots: [const { Slot { path: Path::EMPTY, job: None, has_hidden: false, is_unpacking: false } }; SESSIONS],
            other: Path::EMPTY,
            room: [0; NAMES],
        }
    }

    /// Takes a request over, or the next part of one. False when it is not about any of this, and another area has to
    /// answer.
    pub fn hear<D: Device, C: Card>(
        &mut self,
        ticket: Ticket,
        asked: &HeardMainContent<'_>,
        has_more: bool,
        device: &mut D,
        card: &mut C,
    ) -> impl Future<Output = bool> {
        let is_this = |slot: &Slot| slot.job.as_ref().is_some_and(|(own, _)| *own == ticket);
        let index =
            self.slots.iter().position(is_this).or_else(|| self.slots.iter().position(|slot| slot.job.is_none()));
        // It stays broken when the future is dropped, also before anything polled it.
        if let Some(index) = index {
            match &mut self.slots[index].job {
                Some((own, Job::Write { now, .. })) if *own == ticket => *now = Writing::Adds,
                job => *job = Some((ticket, Job::Broken)),
            }
        }
        async move {
            let Some(index) = index else { return false };
            if let HeardMainContent::StorageTarExtractRequest(_) = asked {
                for slot in &mut self.slots {
                    slot.stop_unpacking(card).await;
                }
            }
            let is_one_unpacked = self.slots.iter().any(|slot| slot.is_unpacking);
            let Slot { path, job: place, has_hidden, is_unpacking } = &mut self.slots[index];
            let Some((_, job)) = place else { return false };
            let failed = |failure: Failure| Job::Say(Answer::Status(failure.status()));
            if let HeardMainContent::StorageWriteRequest(asked) = asked {
                let hidden = (hidden(index), has_hidden);
                if let Err(failure) = write(card, path, job, hidden, asked, has_more).await {
                    *job = failed(failure);
                }
                return true;
            }
            if let HeardMainContent::StorageTarExtractRequest(asked) = asked {
                *job = if is_one_unpacked {
                    Job::Say(Answer::Status(CommandStatus::ErrorStorageAlreadyOpen))
                } else {
                    unpack(card, path, &mut self.other, asked).await.unwrap_or_else(failed)
                };
                *is_unpacking |= matches!(job, Job::Unpack);
                return true;
            }
            let result = match hear_about_files(card, path, &mut self.other, asked).await {
                Some(result) => Some(result),
                None => hear_about_device(device, asked).await.map(Ok),
            };
            let is_this = result.is_some();
            // Nothing is left of it when the device is about to start again.
            match result.and_then(|result| result.unwrap_or_else(|failure| Some(failed(failure)))) {
                Some(new) => *job = new,
                None => *place = None,
            }
            is_this
        }
    }

    /// Nobody waits for this any more.
    pub fn abandon(&mut self, ticket: Ticket) {
        for slot in &mut self.slots {
            slot.job.take_if(|(own, _)| *own == ticket);
        }
    }

    /// Does a short piece for each program, and answers. Call it again while it is true, and then after the next thing
    /// that goes into the link or out of it.
    pub async fn work<const LINKED: usize, D: Device, C: Card>(
        &mut self,
        link: &mut Link<'_, LINKED>,
        device: &mut D,
        card: &mut C,
    ) -> bool {
        let mut goes_on = false;
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if slot.has_hidden && !matches!(slot.job, Some((_, Job::Write { .. }))) {
                // Otherwise it goes with the next thing that this program asks for.
                if let Ok(mut storage) = card.storage().await {
                    part::forget(&mut *storage, hidden(index)).await;
                    slot.has_hidden = false;
                }
            }
            slot.stop_unpacking(card).await;
            let Some((ticket, job)) = &mut slot.job else { continue };
            let mut way = Way { link, ticket: *ticket, is_full: false };
            let is_over = match step(job, &mut slot.path, &mut self.room, &mut way, device, card).await {
                Ok(is_over) => is_over,
                Err(failure) => {
                    *job = Job::Say(Answer::Status(failure.status()));
                    false
                }
            };
            goes_on |= !is_over && !way.is_full && !matches!(job, Job::Write { .. });
            if is_over {
                slot.job = None;
            }
        }
        goes_on
    }
}

/// The number of the hidden file of a slot. The one of the commands comes before these.
fn hidden(slot: usize) -> u8 {
    crate::files::COPY + 1 + slot as u8
}

/// The way back to who asked.
struct Way<'l, 'r, const LINKED: usize> {
    link: &'l mut Link<'r, LINKED>,
    ticket: Ticket,
    is_full: bool,
}

impl<const LINKED: usize> Way<'_, '_, LINKED> {
    /// False when there is no room now, and the same has to be said again. When nobody is there any more it goes nowhere,
    /// and the link says so soon.
    fn say(&mut self, status: CommandStatus, content: SaidMainContent<'_>, has_more: bool) -> bool {
        self.is_full = self.link.say(self.ticket, status, content, has_more) == Err(NotSaid::Full);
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
        Job::Say(answer) => return Ok(say_answer(way, *answer)),
        Job::Broken | Job::Write { now: Writing::Adds, .. } => {
            card.changed();
            *job = Job::Say(Answer::Status(CommandStatus::Error));
        }
        Job::Write { now, .. } => {
            if core::mem::replace(now, Writing::Waits) == Writing::Added {
                way.link.go_on(way.ticket);
            }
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
                Unpacked::More | Unpacked::File(_) | Unpacked::Folder(_) => return Ok(false),
                Unpacked::Done => CommandStatus::Ok,
                Unpacked::Failed => CommandStatus::ErrorStorageInternal,
            };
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
fn say_answer<const LINKED: usize>(way: &mut Way<'_, '_, LINKED>, answer: Answer) -> bool {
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
        Answer::Time(timestamp) => SaidMainContent::StorageTimestampResponse(messages::TimestampResponse { timestamp }),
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

/// Puts a part of a file on the card, in the hidden file with this number until the last one is there. The file stays in
/// the job meanwhile, or it would be in the future too, and that is the largest one that a session has.
async fn write<C: Card>(
    card: &mut C,
    path: &mut Path,
    job: &mut Job,
    (number, has_hidden): (u8, &mut bool),
    asked: &messages::WriteRequest<'_>,
    has_more: bool,
) -> Result<(), Failure> {
    let mut guard = card.storage().await?;
    let storage = &mut *guard;
    if !matches!(job, Job::Write { .. }) {
        path.set(asked.path)?;
        *has_hidden = true;
        *job = Job::Write { part: Part::create(storage, number, path).await?, now: Writing::Adds };
    }
    let Job::Write { part, now } = job else { return Err(Failure::Internal) };
    part.add(storage, asked.file.map_or(&[], |file| file.data)).await?;
    if has_more {
        *now = Writing::Added;
        return Ok(());
    }
    part.finish(storage, path, true).await?;
    *has_hidden = false;
    drop(guard);
    card.changed();
    *job = Job::Say(Answer::Status(CommandStatus::Ok));
    Ok(())
}

/// What the archive has is checked name by name as it comes out. Upstream checks only the folder.
async fn unpack<C: Card>(
    card: &mut C,
    path: &mut Path,
    other: &mut Path,
    asked: &messages::TarExtractRequest<'_>,
) -> Result<Job, Failure> {
    if !asked.out_path.is_ascii() {
        return Err(Failure::BadName);
    }
    path.set(asked.tar_path)?;
    other.set(asked.out_path)?;
    other.prepare(&mut *card.storage().await?).await?;
    Ok(if card.unpack(path.on_card(), other.on_card()).await {
        Job::Unpack
    } else {
        Job::Say(Answer::Status(CommandStatus::ErrorStorageInvalidParameter))
    })
}

type Heard = Result<Option<Job>, Failure>;

fn say(answer: Answer) -> Heard {
    Ok(Some(Job::Say(answer)))
}

fn status(status: CommandStatus) -> Heard {
    say(Answer::Status(status))
}

/// None when it is not about files.
async fn hear_about_files<C: Card>(
    card: &mut C,
    path: &mut Path,
    other: &mut Path,
    asked: &HeardMainContent<'_>,
) -> Option<Heard> {
    let text = match asked {
        HeardMainContent::StorageInfoRequest(asked) => asked.path,
        HeardMainContent::StorageTimestampRequest(asked) => asked.path,
        HeardMainContent::StorageStatRequest(asked) => asked.path,
        HeardMainContent::StorageListRequest(asked) => asked.path,
        HeardMainContent::StorageReadRequest(asked) => asked.path,
        HeardMainContent::StorageDeleteRequest(asked) => asked.path,
        HeardMainContent::StorageMkdirRequest(asked) => asked.path,
        HeardMainContent::StorageMd5sumRequest(asked) => asked.path,
        HeardMainContent::StorageRenameRequest(asked) => asked.old_path,
        _ => return None,
    };
    let needs_path = matches!(
        asked,
        HeardMainContent::StorageDeleteRequest(_)
            | HeardMainContent::StorageMkdirRequest(_)
            | HeardMainContent::StorageMd5sumRequest(_)
    );
    Some(if text.is_empty() && needs_path {
        status(CommandStatus::ErrorInvalidParameters)
    } else if text == "/" && matches!(asked, HeardMainContent::StorageListRequest(_)) {
        say(Answer::Places)
    } else {
        carry_out(card, path, other, text, asked).await
    })
}

async fn carry_out<C: Card>(
    card: &mut C,
    path: &mut Path,
    other: &mut Path,
    text: &str,
    asked: &HeardMainContent<'_>,
) -> Heard {
    path.set(text)?;
    if let HeardMainContent::StorageTimestampRequest(_) = asked {
        return say(Answer::Time(card.changed_at()));
    }
    let mut guard = card.storage().await?;
    let storage = &mut *guard;
    let on_card = path.on_card();
    match asked {
        HeardMainContent::StorageInfoRequest(_) => {
            return Ok(Some(part::space(storage).await?.map_or(Job::Space, |space| Job::Say(Answer::Space(space)))));
        }
        // Upstream does not know the root of a card as a folder here.
        HeardMainContent::StorageStatRequest(_) if on_card.is_empty() => return Err(Failure::BadName),
        HeardMainContent::StorageStatRequest(_) => return say(Answer::Stat(path.stat(storage).await?)),
        HeardMainContent::StorageListRequest(asked) => {
            if !path.stat(storage).await?.is_folder {
                return Err(Failure::NotFound);
            }
            let (from, largest) = (Some(Place::START), asked.filter_max_size);
            return Ok(Some(if asked.include_md5 {
                Job::Sums { from, largest, now: None, folder: path.len() }
            } else {
                Job::List { from, largest }
            }));
        }
        HeardMainContent::StorageReadRequest(_) => {
            return Ok(Some(Job::Read { file: storage.open(on_card).await?, at: 0 }));
        }
        HeardMainContent::StorageMd5sumRequest(_) => {
            return Ok(Some(Job::Sum(Sum::new(storage.open(on_card).await?))));
        }
        HeardMainContent::StorageDeleteRequest(asked) => {
            let remove = Remove::new(path, asked.recursive)?;
            match part::delete(storage, path).await {
                Ok(true) | Err(Error::NotFound) => {}
                Ok(false) => return Ok(Some(Job::Delete(remove))),
                Err(Error::NotEmpty) if asked.recursive => return Ok(Some(Job::Delete(remove))),
                Err(error) => return Err(error.into()),
            }
        }
        HeardMainContent::StorageRenameRequest(asked) => {
            other.set(asked.new_path)?;
            rename(storage, path, other).await?;
        }
        _ => {
            path.prepare(storage).await?;
            storage.make_folder(on_card).await?;
        }
    }
    drop(guard);
    card.changed();
    status(CommandStatus::Ok)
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

/// None when it is not about the device, and nothing in it when nobody waits for an answer.
async fn hear_about_device<D: Device>(device: &mut D, asked: &HeardMainContent<'_>) -> Option<Option<Job>> {
    let mut status = CommandStatus::Ok;
    match asked {
        HeardMainContent::SystemDeviceInfoRequest => {
            return Some(Some(Job::Facts { about: About::Device, at: Some(0), asked: Asked::Info }));
        }
        HeardMainContent::SystemPowerInfoRequest => {
            let about = About::Power(device.power().await);
            return Some(Some(Job::Facts { about, at: Some(0), asked: Asked::Power }));
        }
        HeardMainContent::PropertyGetRequest(asked) => {
            let (about, rest) = asked.key.split_once('.').unwrap_or((asked.key, ""));
            let about = match about {
                "devinfo" => Some(About::Device),
                "pwrinfo" => Some(About::Power(device.power().await)),
                "pwrdebug" => Some(About::PowerDebug(device.power_debug().await)),
                _ => None,
            };
            if let Some(about) = about {
                let mut start = [0; LONGEST_NAME];
                let length = rest.len().min(LONGEST_NAME);
                start[..length].copy_from_slice(&rest.as_bytes()[..length]);
                // No name is that long.
                let at = (rest.len() <= LONGEST_NAME).then_some(0);
                return Some(Some(Job::Facts { about, at, asked: Asked::Property { start, length } }));
            }
            status = CommandStatus::ErrorInvalidParameters;
        }
        HeardMainContent::SystemGetDatetimeRequest => return Some(Some(Job::Say(Answer::Clock(device.clock())))),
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
                return Some(None);
            }
            status = CommandStatus::ErrorNotImplemented;
        }
        HeardMainContent::SystemFactoryResetRequest => {
            if device.end(End::FactoryReset) {
                return Some(None);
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
        _ => return None,
    }
    Some(Some(Job::Say(Answer::Status(status))))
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
