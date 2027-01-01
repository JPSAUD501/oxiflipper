// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want, with the ports of the device.

use core::future::{Future, poll_fn};
use core::marker::PhantomData;
use core::pin::pin;
use core::task::Poll;

use oxiflipper_app::Tell;
use oxiflipper_design::Line as Path;
use oxiflipper_files::Error as FileError;
use oxiflipper_nfc::{Heard, Reader, Step};
use oxiflipper_ports::{Clock, Files, Near, NearFault, NoneLeft, Random, Stop, Stopped, Ticks};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_tags::{Broken, Wanted, Wrong};
use oxiflipper_ui::{Ending, Language, Permit, Work as _, card_code};

use crate::{
    DRAFT,
    card::{InHand, New, Numbers, Uid, common_maker},
    facts::Style,
    held::{Dump, Held, Log},
    job::line::Line,
    known::About,
    part::Cards,
    said,
    screen::Rows,
    work::{
        As, Data, Edit, Entry, Exchange, Found, Level, Method, Part, Risk, Secret, Source, Unlocked, Wants, Work,
        Written,
    },
};

mod act;
mod copy;
mod extra;
mod file;
mod given;
pub(crate) mod line;
mod names;
pub mod parts;
mod places;
pub(crate) mod raw;
mod read;
mod signature;
mod unlock;

pub(crate) use parts::does;

/// What the works are done with.
pub struct Ports<'a, N> {
    pub files: Files<'a>,
    pub near: N,
    pub clock: &'a dyn Clock,
    /// The time of that clock, for the card that the device is.
    pub ticks: &'a dyn Ticks,
    pub random: &'a dyn Random,
}

/// Why a work ends before it is done.
#[derive(Debug)]
enum Trouble {
    Stopped,
    Card(Error),
    File(FileError),
    Near(NearFault),
    Code(ProblemCode),
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        Self::Card(error)
    }
}

impl From<FileError> for Trouble {
    fn from(error: FileError) -> Self {
        Self::File(error)
    }
}

impl From<NoneLeft> for Trouble {
    fn from(NoneLeft: NoneLeft) -> Self {
        Self::Code(ProblemCode::Busy)
    }
}

impl From<Stopped> for Trouble {
    fn from(_: Stopped) -> Self {
        Self::Stopped
    }
}

/// The card, or the reader, on the other side of the back.
struct Air<'a, N> {
    near: &'a mut N,
    clock: &'a dyn Clock,
    ticks: &'a dyn Ticks,
    stop: &'a Stop,
    tell: &'a Tell<'a, Found>,
}

impl<'a, N: Near> Air<'a, N> {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), Trouble> {
        self.stop.race(|| self.near.talk(reader)).await?.map_err(Trouble::Near)
    }

    async fn sleep(&self, milliseconds: u64) -> Result<(), Trouble> {
        Ok(self.stop.race(|| self.clock.sleep(milliseconds)).await?)
    }

    fn say(&self, found: Found) -> impl Future<Output = ()> {
        self.tell.fact(found)
    }

    /// The same reader, which tells how far it is from this moment on.
    fn telling<'r, R, F>(&self, reader: &'r mut R, from: u64, count: F) -> Telling<'r, 'a, R, F>
    where
        F: Fn(&R) -> Option<(u32, u32)>,
    {
        Telling { reader, count, tell: self.tell, clock: self.clock, next: from, last: None }
    }
}

struct Telling<'r, 'a, R, F> {
    reader: &'r mut R,
    count: F,
    tell: &'a Tell<'a, Found>,
    clock: &'a dyn Clock,
    next: u64,
    last: Option<(u32, u32)>,
}

impl<R: Reader, F: Fn(&R) -> Option<(u32, u32)>> Reader for Telling<'_, '_, R, F> {
    fn next(&mut self) -> Step<'_> {
        /// More often than this nobody sees a difference.
        const TICK: u64 = 200;
        let now = self.clock.now();
        if now >= self.next
            && let Some((done, total)) = (self.count)(self.reader)
            && self.last != Some((done, total))
        {
            self.tell.progress(done, total);
            (self.next, self.last) = (now + TICK, Some((done, total)));
        }
        self.reader.next()
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.reader.heard(heard);
    }
}

/// Writes the card in hand to this file. When the draft has all of it already, that one gets the name.
async fn keep<C: Cards>(files: &mut Files<'_>, path: &str, held: &mut Held) -> Result<(), Trouble> {
    if file::is_drafted::<C>(files, &mut held.dump).await {
        files.rename(file::place(DRAFT)?, file::place(path)?).await?;
    } else {
        file::write::<C>(files, path, &mut held.dump).await?;
    }
    held.is_unkept = false;
    Ok(())
}

enum Either<A, B> {
    First(A),
    Second(B),
}

/// Waits for two things, and drops the one that is later. It takes what makes them, as [`Stop::race`] does, so that none
/// of them is kept twice.
async fn either<A: Future, B: Future>(
    first: impl FnOnce() -> A,
    second: impl FnOnce() -> B,
) -> Either<A::Output, B::Output> {
    let (mut first, mut second) = (pin!(first()), pin!(second()));
    poll_fn(|cx| {
        if let Poll::Ready(value) = first.as_mut().poll(cx) {
            return Poll::Ready(Either::First(value));
        }
        second.as_mut().poll(cx).map(Either::Second)
    })
    .await
}

/// What a work is done with.
struct Doing<'a, N, C> {
    files: Files<'a>,
    near: N,
    clock: &'a dyn Clock,
    ticks: &'a dyn Ticks,
    random: &'a dyn Random,
    permit: Option<&'a Permit>,
    held: &'a mut Held,
    stop: &'a Stop,
    tell: &'a Tell<'a, Found>,
    /// The cards that the part knows.
    cards: PhantomData<C>,
}

/// Does one work of a part, and says how it ended. What does more than to listen goes on only with the permit of that
/// work. Before the card of the screens was lent to a command of the cable, it was in a file, and the area is told that it
/// has to be opened again.
pub async fn work<N: Near>(
    part: u8,
    work: &Work,
    permit: Option<&Permit>,
    ports: Ports<'_, N>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    match parts::work(part, work, permit, ports, held, stop, tell).await {
        Ok(()) if stop.is_stopped() => Ending::Stopped,
        Ok(()) => Ending::Done,
        Err(code) => Ending::Failed(code),
    }
}

/// The same with the code of all parts as one: see [`Area::whole_code`](oxiflipper_ui::Area::whole_code).
pub async fn work_whole<N: Near>(
    work: &Work,
    permit: Option<&Permit>,
    ports: Ports<'_, N>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    match parts::whole(work, permit, ports, held, stop, tell).await {
        Ending::Done if stop.is_stopped() => Ending::Stopped,
        ending => ending,
    }
}

/// The same for a command of the cable that reads and writes the pages of an Ultralight. Such a command can take more than
/// one work, and has a permit for all of them. The memory is lent to it, and nothing of the card that the screens have goes
/// to it.
pub async fn typed_pages<N: Near>(
    work: &Work,
    permit: Option<&Permit>,
    ports: Ports<'_, N>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let permit = match permit_for(work, permit) {
        Ok(permit) => permit,
        Err(code) => return Ending::Failed(code),
    };
    held.lend();
    ending(parts::typed_pages(work, Doing::new(ports, permit, held, stop, tell)).await, tell).await
}

/// The same for one that puts a card in a file, or acts as the one in a file. It opens the file that the work is about.
pub async fn typed_with_file<N: Near>(
    work: &Work,
    permit: Option<&Permit>,
    ports: Ports<'_, N>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let permit = match permit_for(work, permit) {
        Ok(permit) => permit,
        Err(code) => return Ending::Failed(code),
    };
    held.lend();
    ending(parts::typed_with_file(work, Doing::new(ports, permit, held, stop, tell)).await, tell).await
}

/// The permit of a command, which is for the most that one of its works does.
fn permit_for<'p>(work: &Work, permit: Option<&'p Permit>) -> Result<Option<&'p Permit>, ProblemCode> {
    let permit = permit.filter(|permit| permit.effect() >= work.effect());
    if work.effect() > Effect::Listens && permit.is_none() { Err(ProblemCode::Refused) } else { Ok(permit) }
}

/// Talks with a card for a command that asks one question after the other, until it is stopped. What the bytes do to the
/// card nobody knows, so the permit is one to write to it.
pub async fn converse<N: Near>(
    line: &Line,
    permit: Option<&Permit>,
    mut ports: Ports<'_, N>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    if permit.is_none_or(|permit| permit.effect() < Effect::WritesTag) {
        return Ending::Failed(ProblemCode::Refused);
    }
    let mut air = Air { near: &mut ports.near, clock: ports.clock, ticks: ports.ticks, stop, tell };
    ending(line::converse(&mut air, line).await.map(|never| match never {}), tell).await
}

/// Asks a card for all that it is, for a command. What it reads for that is only here.
pub async fn typed_scan<N: Near>(seconds: u32, mut ports: Ports<'_, N>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let mut air = Air { near: &mut ports.near, clock: ports.clock, ticks: ports.ticks, stop, tell };
    ending(scan(&mut air, seconds, &mut Dump::Nothing).await, tell).await
}

async fn scan<N: Near>(air: &mut Air<'_, N>, seconds: u32, dump: &mut Dump) -> Result<(), Trouble> {
    let found = match raw::scan(air, seconds, dump).await? {
        Some((text, lines, scan)) => Found::Speaks(lines, text, scan),
        None => Found::NoCard,
    };
    air.tell.fact(found).await;
    Ok(())
}

/// Only the field, for a command, until it is stopped.
pub async fn typed_field<N: Near>(mut ports: Ports<'_, N>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    let mut air = Air { near: &mut ports.near, clock: ports.clock, ticks: ports.ticks, stop, tell };
    ending(raw::field(&mut air).await, tell).await
}

async fn ending(result: Result<(), Trouble>, tell: &Tell<'_, Found>) -> Ending {
    match result {
        Ok(()) => Ending::Done,
        Err(Trouble::Stopped) => Ending::Stopped,
        Err(Trouble::Card(error)) => Ending::Failed(card_code(error)),
        Err(Trouble::Code(code)) => Ending::Failed(code),
        Err(Trouble::File(error)) => {
            let broken = Wrong::from(error);
            tell.fact(Found::Broken(broken.clone())).await;
            Ending::Failed(Broken::Inside(broken).code())
        }
        Err(Trouble::Near(fault)) => {
            tell.fact(Found::Fault(fault)).await;
            Ending::Failed(ProblemCode::Failed)
        }
    }
}

impl<'a, N: Near, C: Cards> Doing<'a, N, C> {
    fn new(
        ports: Ports<'a, N>,
        permit: Option<&'a Permit>,
        held: &'a mut Held,
        stop: &'a Stop,
        tell: &'a Tell<'a, Found>,
    ) -> Self {
        let Ports { files, near, clock, ticks, random } = ports;
        Self { files, near, clock, ticks, random, permit, held, stop, tell, cards: PhantomData }
    }

    fn apart(&mut self) -> (Air<'_, N>, &mut Files<'a>, &mut Held) {
        let Self { files, near, clock, ticks, held, stop, tell, .. } = self;
        (Air { near, clock: *clock, ticks: *ticks, stop, tell }, files, held)
    }

    fn permit(&self) -> Result<&'a Permit, Trouble> {
        self.permit.ok_or(Trouble::Code(ProblemCode::Refused))
    }

    fn say(&self, found: Found) -> impl Future<Output = ()> {
        self.tell.fact(found)
    }

    /// Says which card is in hand. What somebody knows of it comes with [`Doing::know`], for which the lists are read.
    fn show(&self, card: InHand) -> impl Future<Output = ()> {
        self.say(Found::Card(InHand { is_unkept: self.held.is_unkept, ..card }))
    }

    async fn show_hand(&mut self) {
        if let Some(card) = said::sum::<C>(&mut self.held.dump) {
            self.show(card).await;
        }
    }

    /// What is in hand, or what a program said itself, which is made as it says.
    async fn bring(&mut self, of: &Source) -> Result<(), Trouble> {
        if let Some(card) = given::bring::<C>(of, self.held)? {
            self.show(card).await;
        }
        Ok(())
    }

    async fn open(&mut self, path: &Path) -> Result<(), Trouble> {
        let card = file::open(&mut self.files, path, self.held).await?;
        self.show(card).await;
        Ok(())
    }

    async fn know(&mut self, style: Style) -> Result<(), Trouble> {
        let maker = said::sum::<C>(&mut self.held.dump).and_then(|card| card.maker_code());
        let maker = maker.filter(|code| common_maker(*code).is_none());
        let known = names::known::<C>(&mut self.files, &mut self.held.dump, self.clock, maker, style).await;
        self.say(Found::Known(known)).await;
        Ok(())
    }

    /// Until a card comes, or for so many seconds. A card that another part reads is only told of.
    async fn read(&mut self, ways: As, goes_on: bool, seconds: u32) -> Result<(), Trouble> {
        let until = (seconds > 0).then(|| self.clock.now() + u64::from(seconds) * 1000);
        self.held.log = Log::default();
        self.held.is_unkept &= goes_on;
        if !goes_on {
            self.held.is_in(None);
        }
        let (mut air, _, held) = self.apart();
        let classic = match air.read::<C>(ways, goes_on, until, &mut held.dump).await? {
            read::Read::Card(kind) => kind,
            read::Read::Near(family) => {
                self.say(Found::Near(family)).await;
                return Ok(());
            }
            read::Read::Nobody => {
                self.say(Found::NoCard).await;
                return Ok(());
            }
        };
        if let Some(mut card) = said::sum::<C>(&mut self.held.dump) {
            if let Some(classic) = classic {
                card.kind = classic;
            }
            self.show(card).await;
        }
        Ok(())
    }

    async fn sum(&mut self) -> Result<(), Trouble> {
        match said::sum::<C>(&mut self.held.dump) {
            Some(card) => self.show(InHand { was_stopped: !card.is_whole(), ..card }).await,
            None => self.say(Found::NoCard).await,
        }
        Ok(())
    }

    async fn be_it(&mut self, of: &Source, language: Language, seconds: u32) -> Result<(), Trouble> {
        let permit = self.permit()?;
        self.bring(of).await?;
        let path = if let Source::File(path) = of { Some(path) } else { None };
        let until = (seconds > 0).then(|| self.clock.now() + u64::from(seconds) * 1000);
        let (mut air, files, held) = self.apart();
        act::be_it::<C, N>(&mut air, permit, files, path, held, (language, until)).await
    }

    async fn listen(&mut self, of: &Source, seconds: u32) -> Result<(), Trouble> {
        let permit = self.permit()?;
        self.bring(of).await?;
        let (mut air, _, held) = self.apart();
        let password = act::listen(&mut air, permit, &mut held.dump, seconds).await?;
        self.say(Found::Said(password)).await;
        Ok(())
    }

    async fn names(&mut self, wanted: &Wanted) -> Result<(), Trouble> {
        let first = wanted.first(self.clock);
        self.say(Found::Free(first.clone())).await;
        let files = &mut self.files;
        let free = wanted.free(first.clone(), async |name| file::is_taken(files, file::path_of(name).as_str()).await);
        let free = free.await?;
        if free != first {
            self.say(Found::Free(free)).await;
        }
        Ok(())
    }

    async fn save(&mut self, name: &str) -> Result<(), Trouble> {
        self.permit()?;
        let path = file::path_of(name);
        if file::is_taken(&mut self.files, path.as_str()).await? {
            let free = file::free_name(&mut self.files, name).await?;
            self.say(Found::Taken(free)).await;
            return Ok(());
        }
        self.save_to(path).await
    }

    async fn save_to(&mut self, path: Path) -> Result<(), Trouble> {
        keep::<C>(&mut self.files, path.as_str(), self.held).await?;
        self.held.is_in(Some(&path));
        self.is_saved(path).await
    }

    async fn is_saved(&mut self, path: Path) -> Result<(), Trouble> {
        let revision = file::revision(&mut self.files, &path).await?;
        self.say(Found::Saved { path, revision }).await;
        Ok(())
    }

    async fn keep(&mut self, path: &Path) -> Result<(), Trouble> {
        self.permit()?;
        file::keep::<C>(&mut self.files, path, self.held).await?;
        self.is_saved(path.clone()).await
    }

    /// This and the next one go on to their end when the person is on another screen by then. A stop would only bring them
    /// here again.
    async fn draft(&mut self) -> Result<(), Trouble> {
        let is_there = file::is_drafted::<C>(&mut self.files, &mut self.held.dump).await
            || file::write::<C>(&mut self.files, DRAFT, &mut self.held.dump).await.is_ok();
        if is_there {
            self.held.is_in(Some(&Path::of(DRAFT)));
        }
        self.say(Found::Drafted(is_there)).await;
        Ok(())
    }

    async fn throw(&mut self) -> Result<(), Trouble> {
        // Another one may have taken its place, and one that stays does no harm.
        if self.held.leaves(DRAFT) {
            let _ = self.files.delete(file::place(DRAFT)?).await;
        }
        Ok(())
    }

    async fn store(&mut self, path: &Path, new: Option<(New, Uid)>, is_numbered: bool) -> Result<(), Trouble> {
        self.permit()?;
        if let Some((new, uid)) = new
            && let Some(card) = given::store::<C>(new, uid, self.held)
        {
            self.show(card).await;
        }
        if matches!(self.held.dump, Dump::Nothing) {
            return Err(Error::NotFound.into());
        }
        let path = given::plan(&mut self.files, path, is_numbered).await?;
        self.save_to(path).await
    }

    async fn facts(&mut self, from: u32) -> Result<(), Trouble> {
        let told = names::told::<C>(&mut self.files, &mut self.held.dump, self.clock, from).await;
        self.say(Found::Facts(told)).await;
        Ok(())
    }

    async fn contents(&mut self, part: &str, from: u32) -> Result<(), Trouble> {
        let found = places::look::<C>(&mut self.held.dump, part, from).ok_or(Error::NotFound)?;
        self.say(found).await;
        Ok(())
    }

    /// The numbers of the file changed with it, so the card is told again.
    async fn is_changed(&mut self, path: Option<&Path>) -> Result<(), Trouble> {
        self.held.is_unkept &= path.is_none();
        let revision = if let Some(path) = path { file::revision(&mut self.files, path).await? } else { 0 };
        if let Some(card) = said::sum::<C>(&mut self.held.dump) {
            self.show(InHand { is_changed: path.is_some(), revision, ..card }).await;
        }
        Ok(())
    }

    async fn edit(&mut self, path: &Path, edit: &Edit) -> Result<(), Trouble> {
        self.permit()?;
        let card = said::sum::<C>(&mut self.held.dump).ok_or(Error::NotFound)?;
        given::edit(edit, &card, &mut self.held.dump).map_err(Trouble::Code)?;
        file::write_change::<C>(&mut self.files, path, &mut self.held.dump).await?;
        self.is_changed(Some(path)).await
    }

    async fn make(&mut self, new: New) -> Result<(), Trouble> {
        make(new, chance(self.random)?, self.held);
        self.show_hand().await;
        Ok(())
    }

    async fn change(&mut self, numbers: &Numbers, path: Option<&Path>) -> Result<(), Trouble> {
        if path.is_some() {
            self.permit()?;
        }
        let before = said::sum::<C>(&mut self.held.dump).map(|card| Numbers::of(&card));
        renumber(numbers, &mut self.held.dump);
        if let Some(path) = path
            && let Err(trouble) = file::write_change::<C>(&mut self.files, path, &mut self.held.dump).await
        {
            // The file has the old ones, and what is in hand says the same.
            if let Some(before) = before {
                renumber(&before, &mut self.held.dump);
            }
            return Err(trouble);
        }
        self.is_changed(path).await
    }

    async fn take_any(&mut self, takes: bool, path: Option<&Path>) -> Result<(), Trouble> {
        if path.is_some() {
            self.permit()?;
        }
        take_any(takes, &mut self.held.dump);
        if let Some(path) = path
            && let Err(trouble) = file::write_change::<C>(&mut self.files, path, &mut self.held.dump).await
        {
            take_any(!takes, &mut self.held.dump);
            return Err(trouble);
        }
        self.held.is_unkept &= path.is_none();
        Ok(())
    }

    /// What is in the memory is not the card of the file any more, and whoever wants that opens it.
    async fn undo(&mut self, path: &Path) -> Result<(), Trouble> {
        self.permit()?;
        file::undo(&mut self.files, path).await?;
        Ok(())
    }

    async fn tell(&mut self, about: About, style: Style) -> Result<(), Trouble> {
        let lines = names::lines::<C>(&mut self.files, &mut self.held.dump, self.clock, about, style).await;
        self.say(Found::Lines(lines)).await;
        Ok(())
    }

    async fn uses(&mut self, level: Level, first: u16, style: Style) -> Result<(), Trouble> {
        let mut rows = Listed::from(first);
        said::uses::<C>(&mut self.held.dump, names::now(self.clock), level, style, &mut |entry| rows.push(entry));
        self.say_rows(rows).await
    }

    async fn show_part(&mut self, part: Part, style: Style) -> Result<(), Trouble> {
        let signed = if part == Part::Technical { signature::check::<C>(&self.held.dump).await } else { None };
        let lines = said::tell::<C>(self.held, part, signed, style.language);
        self.say(Found::Lines(lines)).await;
        Ok(())
    }

    async fn list(&mut self, level: Level, first: u16, style: Style) -> Result<(), Trouble> {
        let mut rows = Listed::from(first);
        said::list::<C>(&mut self.held.dump, level, style, &mut |entry| rows.push(entry));
        self.say_rows(rows).await
    }

    async fn say_rows(&self, rows: Listed) -> Result<(), Trouble> {
        let Listed { first, count, rows } = rows;
        for (at, entry) in (first..).zip(rows.into_iter().flatten()) {
            self.say(Found::Row { at, entry }).await;
        }
        self.say(Found::Count(count)).await;
        Ok(())
    }

    async fn bytes(&mut self, data: Data, from: u32) -> Result<(), Trouble> {
        let window = said::bytes::<C>(&mut self.held.dump, data, from);
        self.say(Found::Bytes(window)).await;
        Ok(())
    }

    async fn log(&mut self, from: u32, language: Language) -> Result<(), Trouble> {
        self.say(Found::Log(self.held.log.window(from, language))).await;
        Ok(())
    }

    async fn save_log(&mut self, name: &str) -> Result<(), Trouble> {
        self.permit()?;
        file::write_log(&mut self.files, name, &self.held.log).await
    }

    async fn look(&mut self) -> Result<(), Trouble> {
        let (mut air, _, held) = self.apart();
        copy::look(&mut air, &held.dump).await
    }

    async fn copy(&mut self, to: Uid, password: Option<[u8; 4]>, prepares: bool) -> Result<(), Trouble> {
        self.permit()?;
        let (mut air, _, held) = self.apart();
        let copied = copy::copy(&mut air, to, password, prepares, held).await?;
        self.say(Found::Copied(copied)).await;
        Ok(())
    }

    async fn copy_to(&mut self, of: &Source, over: Option<Uid>, password: Option<[u8; 4]>) -> Result<(), Trouble> {
        self.permit()?;
        self.bring(of).await?;
        let (mut air, _, held) = self.apart();
        let copied = copy::copy_to(&mut air, over, password, held).await?;
        self.say(Found::Copied(copied)).await;
        Ok(())
    }

    async fn prepare(&mut self, method: Method, of: Wants) -> Result<(), Trouble> {
        if of == Wants::Ntag {
            (self.held.log, self.held.is_unkept) = (Log::default(), false);
            self.held.is_in(None);
            let (mut air, _, held) = self.apart();
            air.read::<C>(As::Ultralight, false, None, &mut held.dump).await?;
            self.show_hand().await;
        }
        let found = unlock::prepare::<C>(method, of, &mut self.held.dump)?;
        self.say(found).await;
        Ok(())
    }

    /// Opens a tag, and puts what was closed into the file of the card in hand.
    async fn unlock(&mut self, (secret, risk, of): (Secret, Risk, Wants), path: Option<&Path>) -> Result<(), Trouble> {
        self.permit()?;
        let chance = chance(self.random)?;
        self.held.is_unkept &= path.is_some();
        let before = file::sum::<C>(&mut self.held.dump);
        let (mut air, _, held) = self.apart();
        let unlocked = unlock::unlock::<C, _>(&mut air, secret, risk, of, chance, &mut held.dump).await?;
        let is_changed = path.is_some() && file::sum::<C>(&mut self.held.dump) != before;
        if let Some(path) = path
            && is_changed
        {
            // It is open all the same. The screens say what is not saved, and offer to do it again.
            let _ = file::keep::<C>(&mut self.files, path, self.held).await;
        }
        let revision = if let Some(path) = path { file::revision(&mut self.files, path).await.unwrap_or(0) } else { 0 };
        if let Some(card) = said::sum::<C>(&mut self.held.dump) {
            self.show(InHand { is_changed, revision, path: path.cloned(), ..card }).await;
        }
        self.say(Found::Unlocked(unlocked)).await;
        Ok(())
    }

    /// It ends by itself when no tag comes.
    async fn open_it(&mut self, of: &Source, method: Method, may_lock: bool) -> Result<(), Trouble> {
        self.permit()?;
        let path = if let Source::File(path) = of { Some(path) } else { None };
        let is_any = self.held.is_empty() && method == Method::Toniebox;
        let wants = if is_any { Wants::SlixL } else { Wants::Hand };
        let found = unlock::prepare::<C>(method, wants, &mut self.held.dump)?;
        let ready = if let Found::Prepared { secret, risk } = found { Some((secret, risk)) } else { None };
        self.say(found).await;
        match ready {
            None => {}
            Some((_, risk)) if risk != Risk::NoLimit && !may_lock => {
                self.say(Found::Unlocked(Unlocked::Risky)).await;
            }
            Some((secret, risk)) => {
                let clock = self.clock;
                let patience = || clock.sleep(u64::from(raw::PATIENCE) * 2000);
                if let Either::First(opened) = either(|| self.unlock((secret, risk, wants), path), patience).await {
                    return opened;
                }
                self.say(Found::Unlocked(Unlocked::Nobody)).await;
            }
        }
        Ok(())
    }

    async fn scan(&mut self, seconds: u32) -> Result<(), Trouble> {
        let (mut air, _, held) = self.apart();
        scan(&mut air, seconds, &mut held.dump).await
    }

    async fn talk(&mut self, exchange: &Exchange) -> Result<(), Trouble> {
        self.permit()?;
        let (uid, answers, talked) = raw::talk(&mut self.apart().0, exchange).await?;
        self.say(Found::Talked(uid, answers, talked)).await;
        Ok(())
    }

    async fn page(&mut self, page: u16, write: Option<Written>, seconds: u32) -> Result<(), Trouble> {
        if write.is_some() {
            self.permit()?;
        }
        let (uid, paged) = raw::page(&mut self.apart().0, page, write, seconds).await?;
        self.say(Found::Paged(uid, paged)).await;
        Ok(())
    }

    async fn field(&mut self) -> Result<(), Trouble> {
        self.permit()?;
        raw::field(&mut self.apart().0).await
    }

    async fn chip(&mut self) -> Result<(), Trouble> {
        let chip = said::chip(&self.held.dump).ok_or(Error::NotFound)?;
        self.say(Found::Chip(chip)).await;
        Ok(())
    }

    async fn room(&mut self, path: &str) -> Result<(), Trouble> {
        let room = file::room(&mut self.files, path).await?;
        self.say(Found::Room(room)).await;
        Ok(())
    }

    async fn maker(&mut self, code: u8) -> Result<(), Trouble> {
        let maker = names::maker::<C>(&mut self.files, &mut self.held.dump, self.clock, code).await;
        self.say(Found::Maker(maker)).await;
        Ok(())
    }

    async fn nothing(&mut self) -> Result<(), Trouble> {
        Ok(())
    }
}

/// The rows of a list from one on, as many as a screen keeps, and how many there are.
struct Listed {
    first: u16,
    count: u16,
    rows: [Option<Entry>; Rows::ROWS],
}

impl Listed {
    const fn from(first: u16) -> Self {
        Self { first, count: 0, rows: [const { None }; Rows::ROWS] }
    }

    fn push(&mut self, entry: Entry) {
        if let Some(place) = self.count.checked_sub(self.first).and_then(|at| self.rows.get_mut(usize::from(at))) {
            *place = Some(entry);
        }
        self.count += 1;
    }
}

/// Bytes that nobody can guess. There can be none for a moment, and more come by themselves.
fn chance<const COUNT: usize>(random: &dyn Random) -> Result<[u8; COUNT], Trouble> {
    let mut bytes = [0; COUNT];
    random.fill(&mut bytes)?;
    Ok(bytes)
}

fn make(new: New, chance: [u8; 6], held: &mut Held) {
    use oxiflipper_nfc::a::{Identity, Uid};
    (held.log, held.is_unkept) = (Log::default(), false);
    held.is_in(None);
    held.dump = match new {
        New::Ultralight(model, is_large) => {
            let mut card = oxiflipper_ultralight::Card::new();
            card.renew(model, is_large, chance);
            Dump::Ultralight(card)
        }
        New::A { is_long } => {
            let [a, b, c, d, e, f] = chance;
            // 04 is NXP, the most common maker. A short number that begins with it is a fixed one.
            let (uid, atqa) =
                if is_long { (Uid::Seven([4, a, b, c, d, e, f]), 0x44) } else { (Uid::Four([4, a, b, c]), 0x04) };
            Dump::A(Identity { uid, atqa: [0, atqa], sak: 0 })
        }
    };
}

fn take_any(takes: bool, dump: &mut Dump) {
    if let Dump::V { slix: Some(slix), .. } = dump {
        slix.takes_any_password = takes;
    }
}

/// Gives the card the numbers that the person typed, as far as it has such.
fn renumber(numbers: &Numbers, dump: &mut Dump) {
    let bytes = numbers.uid.bytes();
    let uid = oxiflipper_nfc::a::Uid::new(bytes);
    let identity = match dump {
        Dump::A(identity) => identity,
        Dump::Blocks(card) | Dump::TMoney { card, .. } | Dump::Desfire { card, .. } | Dump::Bank { card, .. } => {
            &mut card.identity
        }
        Dump::Type4 { rest, .. } => &mut rest.identity,
        Dump::Ultralight(card) => {
            if let Some(uid) = uid {
                card.set_uid(uid);
            }
            &mut card.identity
        }
        Dump::Felica(card) => {
            if let Ok(idm) = bytes.try_into() {
                card.identity.idm = idm;
            }
            return;
        }
        Dump::V { card, .. } => {
            if let Ok(uid) = bytes.try_into() {
                card.uid = uid;
            }
            return;
        }
        Dump::Nothing | Dump::B(_) | Dump::BlocksB(_) | Dump::Calypso { .. } | Dump::St25tb(_) => return,
    };
    if let Some(uid) = uid {
        identity.uid = uid;
    }
    if let Some((atqa, sak)) = numbers.answers {
        (identity.atqa, identity.sak) = (atqa, sak);
    }
}
