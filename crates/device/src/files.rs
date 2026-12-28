// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Ends, Heard, Hears, List, Next, Operation, Page, Wrong,
};
use oxiflipper_hash::Md5;
use oxiflipper_storage::{BLOCK, Blocks, Entry, File, Info, Place, Storage, System};

use crate::{
    Card, Failure, NotOpen, Path, Unpacked, part,
    path::LONGEST_PATH,
    tree::{Copy, Join, Walk},
};

const CTRL_C: u8 = 0x03;
/// What a line of a list takes besides the name.
const LINE: usize = 32;
/// The hidden file that a copy uses. The messages have the others.
pub(crate) const COPY: u8 = 0;

// What is typed waits in the room of a path until it is a block, which the card takes in one go.
const _: () = assert!(LONGEST_PATH == BLOCK);

const LIST: List = List::These(&[Command::new(
    "storage",
    "<cmd> <path> <args>",
    "Files and folders. Run it alone to see what it can do",
)
.words(&[
    "copy",
    "extract",
    "format",
    "info",
    "list",
    "md5",
    "migrate",
    "mkdir",
    "read",
    "read_chunks",
    "remove",
    "rename",
    "stat",
    "timestamp",
    "tree",
    "write",
    "write_chunk",
])]);

const USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    storage <cmd> <path> <args>\r\n\
    The path must start with /int or /ext\r\n\
    Cmd list:\r\n\
    \twrite_chunk\t - read data from cli and append it to file, <args> should contain how many bytes you want to write\r\n\
    \tread_chunks\t - read data from file and print file size and content to cli, <args> should contain how many bytes you want to read in block\r\n\
    \tlist\t\t - list files and dirs\r\n\
    \tmd5\t\t - md5 hash of the file\r\n\
    \tstat\t\t - info about file or dir\r\n\
    \tinfo\t\t - get FS info\r\n\
    \ttree\t\t - list files and dirs, recursive\r\n\
    \tread\t\t - read text from file and print file size and content to cli\r\n\
    \twrite\t\t - read text from cli and append it to file, stops by ctrl+c\r\n\
    \tcopy\t\t - copy file to new file, <args> must contain new path\r\n\
    \tremove\t\t - delete the file or directory\r\n\
    \trename\t\t - move file to new file, <args> must contain new path\r\n\
    \tmigrate\t\t - move folder to new path, renaming duplicates by adding numbers to the end\r\n\
    \tmkdir\t\t - creates a new directory\r\n\
    \ttimestamp\t - last modification timestamp\r\n\
    \textract\t\t - extract tar archive to destination\r\n\
    \tformat\t\t - format filesystem\r\n",
);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verb {
    WriteChunk,
    ReadChunks,
    List,
    Md5,
    Stat,
    Info,
    Tree,
    Read,
    Write,
    Copy,
    Remove,
    Rename,
    Migrate,
    Mkdir,
    Timestamp,
    Extract,
    Format,
}

const VERBS: [(&str, Verb); 17] = [
    ("write_chunk", Verb::WriteChunk),
    ("read_chunks", Verb::ReadChunks),
    ("list", Verb::List),
    ("md5", Verb::Md5),
    ("stat", Verb::Stat),
    ("info", Verb::Info),
    ("tree", Verb::Tree),
    ("read", Verb::Read),
    ("write", Verb::Write),
    ("copy", Verb::Copy),
    ("remove", Verb::Remove),
    ("rename", Verb::Rename),
    ("migrate", Verb::Migrate),
    ("mkdir", Verb::Mkdir),
    ("timestamp", Verb::Timestamp),
    ("extract", Verb::Extract),
    ("format", Verb::Format),
];

/// `storage`, with all that it does.
pub struct FileCommands<C> {
    card: C,
    /// What the command that runs is about.
    path: Path,
    /// Where it goes. A command that takes what is typed has no such path, and what is not on the card yet waits in its
    /// room.
    other: Path,
}

/// A command about files, and how far it is.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run<F> {
    Say(&'static str),
    Failed(Failure),
    List {
        from: Option<Place>,
        is_empty: bool,
    },
    Tree {
        walk: Walk,
        is_empty: bool,
        then_card: bool,
    },
    Stat,
    Info,
    Timestamp,
    Read {
        file: Option<File>,
        at: u64,
    },
    ReadChunks {
        size: u32,
        file: Option<File>,
        at: u64,
        now: Reading,
    },
    Write {
        text: Option<Text>,
        waiting: usize,
    },
    WriteChunk {
        left: u32,
        file: Option<File>,
        waiting: usize,
        failed: Option<Failure>,
    },
    Copy(Copy),
    Remove,
    Rename,
    Migrate(Join),
    Mkdir,
    Md5 {
        file: Option<File>,
        sum: Md5,
    },
    /// Since when.
    Extract(Option<u64>),
    Format(Formatting<F>),
}

/// Where a file is that is read in chunks.
#[derive(Clone, Copy)]
pub enum Reading {
    /// The program has to say that it is ready.
    Asks,
    Waits,
    /// Up to here.
    Sends(u64),
}

/// A file that a person writes to.
pub struct Text {
    file: File,
    /// How long it is without what waits.
    length: u64,
}

impl Text {
    /// Puts what waits at its end, once, also when a call before this one did it and was dropped.
    async fn add<B: Blocks>(&mut self, storage: &mut Storage<B>, waiting: &[u8]) -> Result<(), Failure> {
        if self.file.size() == self.length {
            part::add(storage, &mut self.file, waiting).await?;
        }
        self.length = self.file.size();
        Ok(())
    }
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Formatting<F> {
    Asks,
    Waits,
    Begins,
    GoesOn(F),
}

impl<C: Card> FileCommands<C> {
    pub const fn new(card: C) -> Self {
        Self { card, path: Path::EMPTY, other: Path::EMPTY }
    }

    /// Whether the files can be others after what it does now.
    fn changes(run: &Run<C::Format>) -> bool {
        let is_asked = matches!(run, Run::Format(Formatting::Asks | Formatting::Waits | Formatting::Begins));
        Self::effect(run) >= Effect::Changes && !is_asked
    }

    /// What there is of the copy goes. When somebody else has the card, the next copy takes its place.
    async fn give_up(&mut self, copy: &mut Copy) {
        if let Ok(mut storage) = self.card.storage().await {
            copy.give_up(&mut *storage).await;
        }
    }

    /// What it does with `/`, where all the places are.
    fn all(&mut self, verb: Verb) -> Result<Run<C::Format>, Wrong> {
        Ok(match verb {
            Verb::List => Run::Say("\t[D] int\r\n\t[D] ext\r\n\t[D] any\r\n"),
            Verb::Stat => Run::Say("Storage\r\n"),
            Verb::Tree if self.path.set("/int").is_ok() => {
                Run::Tree { walk: Walk::new(), is_empty: true, then_card: true }
            }
            Verb::Info | Verb::Format => return Err(USAGE),
            Verb::Timestamp => Run::Say("Invalid arguments\r\n"),
            _ => Run::Failed(Failure::BadName),
        })
    }

    async fn step(&mut self, run: &mut Run<C::Format>, around: Around<'_, '_>) -> Result<Next, Failure> {
        let Around { now, heard, page } = around;
        let (path, other) = (&mut self.path, &mut self.other);
        match run {
            Run::Say(text) => {
                page.text(text);
                return Ok(Next::Done);
            }
            Run::Failed(failure) => return Err(*failure),
            Run::Timestamp => {
                page.text("Timestamp ").number(self.card.changed_at().into()).text("\r\n");
                return Ok(Next::Done);
            }
            Run::Info => return self.info(page).await,
            Run::Extract(since) => return Ok(self.extract(since, now, page).await),
            Run::Format(formatting) => return self.format(formatting, heard, page).await,
            _ => {}
        }
        let mut guard = self.card.storage().await?;
        let storage = &mut *guard;
        match run {
            Run::Say(_) | Run::Failed(_) | Run::Timestamp | Run::Info | Run::Format(_) | Run::Extract(_) => {}
            Run::List { from, is_empty } => {
                if let Some(place) = *from {
                    *from = list(storage, path, place, page).await?;
                    *is_empty &= page.is_empty();
                }
                if from.is_some() {
                    return Ok(Next::More);
                }
                if *is_empty {
                    page.text("\tEmpty\r\n");
                }
            }
            Run::Tree { walk, is_empty, then_card } => {
                while page.room() > LONGEST_PATH + LINE {
                    if let Some(info) = walk.next(storage, path).await? {
                        *is_empty = false;
                        let [root, rest] = path.shown();
                        say_entry(page, &info, &mut |page| {
                            page.text(root).text(rest);
                        });
                        continue;
                    }
                    if *is_empty {
                        page.text("\tEmpty\r\n");
                    }
                    if !*then_card {
                        return Ok(Next::Done);
                    }
                    path.set("/ext")?;
                    (*walk, *is_empty, *then_card) = (Walk::new(), true, false);
                }
                return Ok(Next::More);
            }
            Run::Stat if path.is_root() => {
                let Some(space) = part::space(storage).await? else { return Ok(Next::More) };
                page.text("Storage, ").number(space.total / 1_024).text("KiB total, ");
                page.number(space.free / 1_024).text("KiB free\r\n");
            }
            Run::Stat => {
                let info = path.stat(storage).await?;
                if info.is_folder {
                    page.text("Directory\r\n");
                } else {
                    page.text("File, size: ").number(info.size).text("b\r\n");
                }
            }
            Run::Read { file, at } => {
                let file = open(storage, path, file, page).await?;
                let count = storage.read(file, *at, page.spare()).await?;
                page.keep(count);
                *at += count as u64;
                if count > 0 {
                    return Ok(Next::More);
                }
                page.text("\r\n");
            }
            Run::ReadChunks { size, file, at, now } => {
                let file = open(storage, path, file, page).await?;
                match *now {
                    Reading::Asks if *size > 0 && *at < file.size() => {
                        page.text("\r\nReady?\r\n");
                        *now = Reading::Waits;
                        return Ok(Next::Listen);
                    }
                    Reading::Asks => {
                        page.text("\r\n");
                    }
                    Reading::Waits => match heard.byte() {
                        Some(CTRL_C) => {}
                        Some(_) => {
                            *now = Reading::Sends((*at + u64::from(*size)).min(file.size()));
                            return Ok(Next::More);
                        }
                        None => return Ok(Next::Listen),
                    },
                    Reading::Sends(end) => {
                        let room = page.room().min(usize::try_from(end - *at).unwrap_or(usize::MAX));
                        let count = storage.read(file, *at, &mut page.spare()[..room]).await?;
                        page.keep(count);
                        *at += count as u64;
                        if *at == end {
                            *now = Reading::Asks;
                        } else if count == 0 {
                            // Someone made it shorter meanwhile.
                            return Err(Failure::Internal);
                        }
                        return Ok(Next::More);
                    }
                }
            }
            Run::Write { text, waiting } => {
                let text = match text {
                    Some(text) => text,
                    None => {
                        let file = part::open_or_create(storage, path).await?;
                        page.text("Just write your text data. New line by Ctrl+Enter, exit by Ctrl+C.\r\n");
                        let length = file.size();
                        text.insert(Text { file, length })
                    }
                };
                let typed = other.lend();
                while let Some(byte) = heard.byte() {
                    if byte == CTRL_C {
                        page.text("\r\n");
                        text.add(storage, &typed[..*waiting]).await?;
                        return Ok(Next::Done);
                    }
                    page.raw(&[byte]);
                    typed[*waiting] = byte;
                    *waiting += 1;
                    if *waiting == typed.len() {
                        text.add(storage, typed).await?;
                        *waiting = 0;
                    }
                }
                return Ok(Next::Listen);
            }
            Run::WriteChunk { left, file, waiting, failed } => {
                let file = match file {
                    Some(file) => file,
                    None => {
                        let opened = part::open_or_create(storage, path).await?;
                        page.text("Ready\r\n");
                        file.insert(opened)
                    }
                };
                let typed = other.lend();
                while *left > 0 {
                    let wanted = (typed.len() - *waiting).min(usize::try_from(*left).unwrap_or(usize::MAX));
                    let count = heard.take(&mut typed[*waiting..][..wanted]);
                    if count == 0 {
                        return Ok(Next::Listen);
                    }
                    *waiting += count;
                    *left -= count as u32;
                    if *waiting == typed.len() || *left == 0 {
                        // After an error the program still sends the rest, and none of that is a command.
                        if failed.is_none() {
                            *failed = part::add(storage, file, &typed[..*waiting]).await.err();
                        }
                        *waiting = 0;
                    }
                }
                if let Some(failure) = *failed {
                    return Err(failure);
                }
            }
            Run::Copy(copy) => {
                return Ok(if copy.step(storage, path, other, page.spare()).await? { Next::Done } else { Next::More });
            }
            Run::Migrate(join) => {
                return Ok(if join.step(storage, path, other).await? { Next::Done } else { Next::More });
            }
            Run::Remove if path.is_root() => return Err(Failure::BadName),
            Run::Remove => {
                if !part::delete(storage, path).await? {
                    return Ok(Next::More);
                }
            }
            Run::Rename => {
                // When there is nothing to move, nothing is made for it.
                storage.stat(path.on_card()).await?;
                other.prepare(storage).await?;
                storage.rename(path.on_card(), other.on_card()).await?;
            }
            Run::Mkdir => {
                path.prepare(storage).await?;
                storage.make_folder(path.on_card()).await?;
            }
            Run::Md5 { file, sum } => {
                let file = match file {
                    Some(file) => file,
                    None => file.insert(storage.open(path.on_card()).await?),
                };
                let count = storage.read(file, sum.count(), page.spare()).await?;
                if count > 0 {
                    sum.add(&page.spare()[..count]);
                    return Ok(Next::More);
                }
                page.raw(&sum.clone().letters()).text("\r\n");
            }
        }
        Ok(Next::Done)
    }

    async fn extract(&mut self, since: &mut Option<u64>, now: u64, page: &mut Page<'_>) -> Next {
        let Some(since) = *since else {
            if let Err(why) = self.card.unpack(self.path.on_card(), self.other.on_card()).await {
                page.text(match why {
                    NotOpen::NoArchive => "Failed to open archive",
                    NotOpen::NoCode(sentence) => sentence,
                });
                page.text("\r\n");
                return Next::Done;
            }
            *since = Some(now);
            let [root, inside] = self.other.shown();
            page.text("Unpacking to ").text(root).text(inside).text("\r\n");
            return Next::More;
        };
        // The name comes right to where it is shown.
        const BEFORE: usize = 3;
        let unpacked = self.card.go_on_unpacking(&mut page.spare()[BEFORE..]).await;
        let is_good = match unpacked {
            Unpacked::File(length) | Unpacked::Folder(length) => {
                page.text(if let Unpacked::File(_) = unpacked { "\tF " } else { "\tD " }).keep(length);
                page.text("\r\n");
                return Next::More;
            }
            Unpacked::More => return Next::More,
            Unpacked::Done => true,
            Unpacked::Failed => false,
        };
        self.card.stop_unpacking().await;
        page.text("Decompression ").text(if is_good { "success" } else { "failed" }).text(" in ");
        page.number(now - since).text(" ticks \r\n");
        Next::Done
    }

    async fn info(&mut self, page: &mut Page<'_>) -> Result<Next, Failure> {
        let is_card = self.path.shown()[0] == "/ext";
        let space = match self.card.storage().await {
            Ok(mut storage) => part::space(&mut *storage).await,
            Err(error) => Err(error),
        };
        let space = match space {
            Ok(None) => return Ok(Next::More),
            Ok(Some(space)) => Ok(space),
            Err(error) => Err(error),
        };
        page.text("Label: ");
        if !is_card {
            page.text(self.card.device_name().as_ref().map_or("Unknown", oxiflipper_design::Text::as_str));
        }
        let space = space?;
        let mut guard = self.card.storage().await?;
        let storage = &mut *guard;
        if is_card {
            for letter in storage.label().await?.letters() {
                page.letter(letter);
            }
        }
        page.text("\r\nType: ").text(match storage.system() {
            _ if !is_card => "Virtual",
            Some(System::Fat12) => "FAT12",
            Some(System::Fat16) => "FAT16",
            Some(System::Fat32) => "FAT32",
            Some(System::ExFat) => "EXFAT",
            None => "UNKNOWN",
        });
        page.text("\r\n").number(space.total / 1_024).text("KiB total\r\n");
        page.number(space.free / 1_024).text("KiB free\r\n");
        drop(guard);
        if is_card && let Some(card) = self.card.identity().await {
            let (year, month) = card.made();
            let (major, minor) = card.revision();
            page.digits(card.maker().into(), 16, 2).raw(&card.brand()).raw(b" ").raw(&card.product());
            page.text(" v").number(major.into()).text(".").number(minor.into());
            page.text("\r\nSN:").digits(card.serial().into(), 16, 4).text(" ");
            page.digits(month.into(), 10, 2).text("/").number(year.into()).text("\r\n");
        }
        Ok(Next::Done)
    }

    async fn format(
        &mut self,
        formatting: &mut Formatting<C::Format>,
        heard: &mut Heard,
        page: &mut Page<'_>,
    ) -> Result<Next, Failure> {
        match formatting {
            Formatting::Asks => {
                page.text("Formatting SD card, All data will be lost! Are you sure (y/n)?\r\n");
                *formatting = Formatting::Waits;
                Ok(Next::Listen)
            }
            Formatting::Waits => Ok(match heard.byte() {
                Some(b'y' | b'Y') => {
                    page.text("Formatting, please wait...\r\n");
                    *formatting = Formatting::Begins;
                    Next::More
                }
                Some(_) => {
                    page.text("Cancelled.\r\n");
                    Next::Done
                }
                None => Next::Listen,
            }),
            Formatting::Begins => {
                *formatting = Formatting::GoesOn(self.card.start_format().await?);
                Ok(Next::More)
            }
            // Of how much is done nothing is said, because programs take the next line for the end.
            Formatting::GoesOn(format) => {
                if !self.card.go_on_formatting(format).await? {
                    return Ok(Next::More);
                }
                page.text("SD card was successfully formatted.\r\n");
                Ok(Next::Done)
            }
        }
    }
}

/// The file that is read, with its size on the page when it was not open yet.
async fn open<'f, B: Blocks>(
    storage: &mut Storage<B>,
    path: &Path,
    file: &'f mut Option<File>,
    page: &mut Page<'_>,
) -> Result<&'f mut File, Failure> {
    if file.is_none() {
        let opened = storage.open(path.on_card()).await?;
        page.text("Size: ").number(opened.size()).text("\r\n");
        *file = Some(opened);
    }
    file.as_mut().ok_or(Failure::Internal)
}

async fn list<B: Blocks>(
    storage: &mut Storage<B>,
    path: &Path,
    from: Place,
    page: &mut Page<'_>,
) -> Result<Option<Place>, Failure> {
    let mut each = |entry: Entry<'_>| {
        let length: usize = entry.name.letters().map(char::len_utf8).sum();
        if page.room() < length + LINE {
            return ControlFlow::Break(());
        }
        say_entry(page, &entry.info, &mut |page| {
            for letter in entry.name.letters() {
                page.letter(letter);
            }
        });
        ControlFlow::Continue(())
    };
    Ok(path.list(storage, from, &mut each).await?)
}

fn say_entry(page: &mut Page<'_>, info: &Info, name: &mut dyn FnMut(&mut Page<'_>)) {
    page.text(if info.is_folder { "\t[D] " } else { "\t[F] " });
    name(page);
    if !info.is_folder {
        page.text(" ").number(info.size).text("b");
    }
    page.text("\r\n");
}

impl<C: Card> Commands for FileCommands<C> {
    type Run = Run<C::Format>;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, _: &Command, arguments: &mut Arguments<'_>) -> Result<Run<C::Format>, Wrong> {
        let verb = arguments.one_of(&VERBS).ok_or(USAGE)?;
        let path = arguments.quoted().ok_or(USAGE)?;
        self.other = Path::EMPTY;
        if path == "/" {
            return self.all(verb);
        }
        let result = self.path.set(path);
        if let Verb::Copy | Verb::Rename | Verb::Migrate | Verb::Extract = verb {
            let other = arguments.quoted().ok_or(USAGE)?;
            if let Err(failure) = result.and_then(|()| self.other.set(other)) {
                return Ok(Run::Failed(failure));
            }
        }
        let size = match verb {
            Verb::ReadChunks | Verb::WriteChunk => arguments.number().ok_or(USAGE)?,
            _ => 0,
        };
        if let Err(failure) = result {
            return match verb {
                Verb::Timestamp => Ok(Run::Say("Invalid arguments\r\n")),
                Verb::Info | Verb::Format => Err(USAGE),
                _ => Ok(Run::Failed(failure)),
            };
        }
        let [root, inside] = self.path.shown();
        Ok(match verb {
            Verb::List => Run::List { from: Some(Place::START), is_empty: true },
            Verb::Tree => Run::Tree { walk: Walk::new(), is_empty: true, then_card: false },
            Verb::Stat => Run::Stat,
            Verb::Info | Verb::Format if !inside.is_empty() || root == "/any" => return Err(USAGE),
            Verb::Info => Run::Info,
            Verb::Format if root == "/int" => Run::Failed(Failure::Unsupported),
            Verb::Format => Run::Format(Formatting::Asks),
            Verb::Timestamp => Run::Timestamp,
            Verb::Read => Run::Read { file: None, at: 0 },
            Verb::ReadChunks => Run::ReadChunks { size, file: None, at: 0, now: Reading::Asks },
            Verb::Write => Run::Write { text: None, waiting: 0 },
            Verb::WriteChunk => Run::WriteChunk { left: size, file: None, waiting: 0, failed: None },
            Verb::Copy => Run::Copy(Copy::new(COPY, &self.path, &self.other)),
            Verb::Remove => Run::Remove,
            Verb::Rename => Run::Rename,
            Verb::Migrate => Run::Migrate(Join::new(&self.path, &self.other)),
            Verb::Mkdir => Run::Mkdir,
            Verb::Md5 => Run::Md5 { file: None, sum: Md5::new() },
            Verb::Extract => Run::Extract(None),
        })
    }

    fn effect(run: &Run<C::Format>) -> Effect {
        match run {
            Run::Say(_) | Run::Failed(_) => Effect::Open,
            Run::List { .. }
            | Run::Tree { .. }
            | Run::Stat
            | Run::Info
            | Run::Timestamp
            | Run::Read { .. }
            | Run::ReadChunks { .. }
            | Run::Md5 { .. } => Effect::Reads,
            Run::Write { .. } | Run::WriteChunk { .. } | Run::Copy(_) | Run::Mkdir => Effect::Changes,
            Run::Remove | Run::Rename | Run::Migrate(_) | Run::Extract(_) => Effect::Replaces,
            Run::Format(_) => Effect::Critical,
        }
    }

    fn needs_yes(run: &Run<C::Format>) -> Option<Operation> {
        matches!(run, Run::Format(_)).then_some(Operation::CardFormat)
    }

    fn hears(run: &Run<C::Format>) -> Hears {
        match run {
            Run::Write { .. } | Run::WriteChunk { .. } | Run::ReadChunks { .. } => Hears::All,
            Run::Format(Formatting::Asks | Formatting::Waits) => Hears::All,
            _ => Hears::Stop,
        }
    }

    fn ends(run: &Run<C::Format>) -> Ends {
        match run {
            // Before the yes there is nothing to break.
            Run::Format(Formatting::Asks | Formatting::Waits) => Ends::WithPort,
            _ => Ends::of(Self::effect(run), Self::hears(run)),
        }
    }

    async fn next(&mut self, run: &mut Run<C::Format>, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        let result = self.step(run, Around { now, heard, page: &mut *page }).await;
        if Self::changes(run) {
            self.card.changed();
        }
        match result {
            Ok(next) => next,
            Err(failure) => {
                if let Run::Copy(copy) = run {
                    self.give_up(copy).await;
                }
                page.text("Storage error: ").text(failure.text()).text("\r\n");
                Next::Done
            }
        }
    }

    async fn stop(&mut self, run: &mut Run<C::Format>) {
        if Self::changes(run) {
            // The piece that was dropped may have come this far.
            self.card.changed();
        }
        match run {
            // What was typed until now counts.
            Run::Write { text: Some(text), waiting } => {
                if let Ok(mut storage) = self.card.storage().await {
                    let _ = text.add(&mut *storage, &self.other.lend()[..*waiting]).await;
                }
            }
            Run::Copy(copy) => self.give_up(copy).await,
            Run::Extract(_) => self.card.stop_unpacking().await,
            _ => {}
        }
    }
}
