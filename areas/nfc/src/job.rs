// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want, with the ports of the device.

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;

use oxiflipper_app::Tell;
use oxiflipper_design::Line as Path;
use oxiflipper_files::Error as FileError;
use oxiflipper_nfc::{Heard, Reader, Step};
use oxiflipper_ports::{Clock, Files, Near, NearFault, NoneLeft, Random, Stop, Stopped, Ticks};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_tags::{Broken, Wrong};
use oxiflipper_ui::{Ending, Permit, Work as _, card_code};

use crate::{
    DRAFT,
    card::{InHand, New, Numbers, common_maker},
    facts::Style,
    held::{Dump, Held, Log},
    job::line::Line,
    known::About,
    said,
    work::{As, Found, Level, Method, Part, Risk, Secret, Source, Unlocked, Wants, Work},
};

mod act;
mod copy;
mod extra;
mod file;
mod given;
pub(crate) mod line;
mod names;
mod places;
pub(crate) mod raw;
mod read;
mod signature;
mod unlock;

/// What the works are done with.
pub struct Ports<'a, N> {
    pub files: Files<'a>,
    pub near: &'a mut N,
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

    async fn say(&self, found: Found) {
        self.tell.fact(found).await;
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
async fn keep(files: &mut Files<'_>, path: &str, held: &mut Held) -> Result<(), Trouble> {
    if file::is_drafted(files, &mut held.dump).await {
        files.rename(file::place(DRAFT)?, file::place(path)?).await?;
    } else {
        file::write(files, path, &mut held.dump).await?;
    }
    held.is_unkept = false;
    Ok(())
}

enum Either<A, B> {
    First(A),
    Second(B),
}

/// Waits for two things, and drops the one that is later.
async fn either<A, B>(first: impl Future<Output = A>, second: impl Future<Output = B>) -> Either<A, B> {
    let (mut first, mut second) = (pin!(first), pin!(second));
    poll_fn(|cx| {
        if let Poll::Ready(value) = first.as_mut().poll(cx) {
            return Poll::Ready(Either::First(value));
        }
        second.as_mut().poll(cx).map(Either::Second)
    })
    .await
}

/// Does one work, and says how it ended. What does more than to listen goes on only with the permit of that work.
pub async fn work<N: Near>(
    work: &Work,
    permit: Option<&Permit>,
    mut ports: Ports<'_, N>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let permit = permit.filter(|permit| permit.effect() == work.effect());
    if work.effect() > Effect::Listens && permit.is_none() {
        return Ending::Failed(ProblemCode::Refused);
    }
    if let Some(path) = held.give_back() {
        // When the file is gone, the work finds no card in hand and says that.
        let _ = file::open(&mut ports.files, &path, held).await;
    }
    ending(go(work, permit, ports, held, stop, tell).await, tell).await
}

/// The same for a command of the cable, which can take more than one work and has a permit for all of them. The memory is
/// lent to it, and nothing of the card that the screens have goes to the command.
pub async fn typed<N: Near>(
    work: &Work,
    permit: Option<&Permit>,
    ports: Ports<'_, N>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let permit = permit.filter(|permit| permit.effect() >= work.effect());
    if work.effect() > Effect::Listens && permit.is_none() {
        return Ending::Failed(ProblemCode::Refused);
    }
    held.lend();
    ending(go(work, permit, ports, held, stop, tell).await, tell).await
}

/// Talks with a card for a command that asks one question after the other, until it is stopped. What the bytes do to the
/// card nobody knows, so the permit is one to write to it.
pub async fn converse<N: Near>(
    line: &Line,
    permit: Option<&Permit>,
    ports: Ports<'_, N>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    if permit.is_none_or(|permit| permit.effect() < Effect::WritesTag) {
        return Ending::Failed(ProblemCode::Refused);
    }
    let mut air = Air { near: ports.near, clock: ports.clock, ticks: ports.ticks, stop, tell };
    ending(line::converse(&mut air, line).await.map(|never| match never {}), tell).await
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

async fn go<N: Near>(
    work: &Work,
    permit: Option<&Permit>,
    ports: Ports<'_, N>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let Ports { mut files, near, clock, ticks, random } = ports;
    let mut air = Air { near, clock, ticks, stop, tell };
    let permit = permit.ok_or(Trouble::Code(ProblemCode::Refused));
    match work {
        Work::Open { path, facts } => {
            let card = file::open(&mut files, path, held).await?;
            if let Some(from) = facts {
                let told = names::told(&mut files, &mut held.dump, clock, *from).await;
                air.say(Found::Facts(told)).await;
            }
            show(&air, &mut files, held, card).await;
        }
        Work::Read { ways, goes_on, .. } => {
            held.log = Log::default();
            held.is_unkept &= *goes_on;
            if !goes_on {
                held.is_in(None);
            }
            let classic = air.read(*ways, *goes_on, &mut held.dump).await?;
            if let Some(mut card) = said::sum(&mut held.dump) {
                if let Some(classic) = classic {
                    card.kind = classic;
                }
                show(&air, &mut files, held, card).await;
            }
        }
        Work::Sum => match said::sum(&mut held.dump) {
            Some(card) => {
                let card = InHand { was_stopped: !card.is_whole(), ..card };
                show(&air, &mut files, held, card).await;
            }
            None => air.say(Found::NoCard).await,
        },
        Work::Use { of, language, seconds } => {
            let permit = permit?;
            if let Some(card) = given::bring(&mut files, of, held).await? {
                show(&air, &mut files, held, card).await;
            }
            let path = if let Source::File(path) = of { Some(path) } else { None };
            let until = (*seconds > 0).then(|| clock.now() + u64::from(*seconds) * 1000);
            act::be_it(&mut air, permit, &mut files, path, held, (*language, until)).await?;
        }
        Work::Names { wanted } => {
            let first = wanted.first(clock);
            air.say(Found::Free(first.clone())).await;
            let free =
                wanted.free(first.clone(), async |name| file::is_there(&mut files, file::path_of(name).as_str()).await);
            let free = free.await?;
            if free != first {
                air.say(Found::Free(free)).await;
            }
        }
        Work::Save { name } => {
            let path = file::path_of(name.as_str());
            if file::is_there(&mut files, path.as_str()).await? {
                let free = file::free_name(&mut files, name.as_str()).await?;
                air.say(Found::Taken(free)).await;
                return Ok(());
            }
            keep(&mut files, path.as_str(), held).await?;
            held.is_in(Some(&path));
            let revision = file::revision(&mut files, &path).await?;
            air.say(Found::Saved { path, revision }).await;
        }
        Work::Keep { path } => {
            permit?;
            file::keep(&mut files, path, held).await?;
            let path = path.clone();
            let revision = file::revision(&mut files, &path).await?;
            air.say(Found::Saved { path, revision }).await;
        }
        // Both go on to their end when the person is on another screen by then. A stop would only bring them here again.
        Work::Draft => {
            let is_there = file::is_drafted(&mut files, &mut held.dump).await
                || file::write(&mut files, DRAFT, &mut held.dump).await.is_ok();
            if is_there {
                held.is_in(Some(&Path::of(DRAFT)));
            }
            air.say(Found::Drafted(is_there)).await;
        }
        Work::Throw => {
            // Another one may have taken its place.
            if file::is_drafted(&mut files, &mut held.dump).await {
                // One that stays does no harm.
                let _ = files.delete(file::place(DRAFT)?).await;
                held.leaves(DRAFT);
            }
        }
        Work::Store { path, new, is_numbered } => {
            match new {
                Some((new, uid)) => {
                    if let Some(card) = given::store(*new, *uid, held) {
                        show(&air, &mut files, held, card).await;
                    }
                }
                // The last one that was read, from before the area was closed.
                None if !held.is_unsaved() => {
                    let card = file::open(&mut files, &Path::of(DRAFT), held).await?;
                    show(&air, &mut files, held, card).await;
                }
                None => {}
            }
            let path = given::plan(&mut files, path, *is_numbered).await?;
            keep(&mut files, path.as_str(), held).await?;
            held.is_in(Some(&path));
            let revision = file::revision(&mut files, &path).await?;
            air.say(Found::Saved { path, revision }).await;
        }
        Work::Facts { from } => {
            let told = names::told(&mut files, &mut held.dump, clock, *from).await;
            air.say(Found::Facts(told)).await;
        }
        Work::Contents { of, part, from } => {
            if let Some(card) = given::bring(&mut files, of, held).await? {
                show(&air, &mut files, held, card).await;
            }
            let found = places::look(&mut held.dump, part.as_str(), *from).ok_or(Error::NotFound)?;
            air.say(found).await;
        }
        Work::Edit { path, edit, revision } => {
            let card = given::open(&mut files, path, *revision, held).await?;
            given::edit(edit, &card, &mut held.dump).map_err(Trouble::Code)?;
            file::write_change(&mut files, path, &mut held.dump).await?;
            let card = file::open(&mut files, path, held).await?;
            show(&air, &mut files, held, card).await;
        }
        Work::Kinds => {}
        Work::Make { new } => {
            make(*new, chance(random)?, held);
            if let Some(card) = said::sum(&mut held.dump) {
                show(&air, &mut files, held, card).await;
            }
        }
        Work::Change { numbers, path } => {
            let before = said::sum(&mut held.dump).map(|card| Numbers::of(&card));
            renumber(numbers, &mut held.dump);
            if let Some(path) = path
                && let Err(trouble) = file::write_change(&mut files, path, &mut held.dump).await
            {
                // The file has the old ones, and what is in hand says the same.
                if let Some(before) = before {
                    renumber(&before, &mut held.dump);
                }
                return Err(trouble);
            }
            held.is_unkept &= path.is_none();
            if let Some(card) = said::sum(&mut held.dump) {
                let revision = if let Some(path) = path { file::revision(&mut files, path).await? } else { 0 };
                let card = InHand { is_changed: path.is_some(), revision, ..card };
                show(&air, &mut files, held, card).await;
            }
        }
        Work::TakeAny { takes, path } => {
            take_any(*takes, &mut held.dump);
            if let Some(path) = path
                && let Err(trouble) = file::write_change(&mut files, path, &mut held.dump).await
            {
                take_any(!*takes, &mut held.dump);
                return Err(trouble);
            }
            held.is_unkept &= path.is_none();
        }
        Work::Undo { path, revision } => {
            if *revision != 0 {
                given::open(&mut files, path, *revision, held).await?;
            }
            file::undo(&mut files, path).await?;
            let card = file::open(&mut files, path, held).await?;
            show(&air, &mut files, held, card).await;
        }
        Work::Tell { part, style } => {
            let about = match part {
                Part::Known => Some(About::Card),
                Part::Ticket(at) => Some(About::Ticket(*at)),
                Part::Use(at) => Some(About::Use(*at)),
                _ => None,
            };
            let lines = match about {
                Some(about) => names::lines(&mut files, &mut held.dump, clock, about, *style).await,
                None => {
                    let signed = if *part == Part::Technical { signature::check(&held.dump).await } else { None };
                    said::tell(held, *part, signed, style.language)
                }
            };
            air.say(Found::Lines(lines)).await;
        }
        Work::List { level, first, style } => list(&air, held, *level, *first, *style).await,
        Work::Bytes { of, data, from } => {
            if let Some(card) = given::bring(&mut files, of, held).await? {
                show(&air, &mut files, held, card).await;
            }
            air.say(Found::Bytes(said::bytes(&mut held.dump, *data, *from))).await;
        }
        Work::Log { from, language } => air.say(Found::Log(held.log.window(*from, *language))).await,
        Work::SaveLog { name } => file::write_log(&mut files, name.as_str(), &held.log).await?,
        Work::Look => copy::look(&mut air, &held.dump).await?,
        Work::Copy { to, password, prepares } => {
            permit?;
            let copied = copy::copy(&mut air, *to, *password, *prepares, held).await?;
            air.say(Found::Copied(copied)).await;
        }
        Work::CopyTo { of, over, password } => {
            permit?;
            if let Some(card) = given::bring(&mut files, of, held).await? {
                show(&air, &mut files, held, card).await;
            }
            let copied = copy::copy_to(&mut air, *over, *password, held).await?;
            air.say(Found::Copied(copied)).await;
        }
        Work::Prepare { method, of } => {
            if *of == Wants::Ntag {
                (held.log, held.is_unkept) = (Log::default(), false);
                held.is_in(None);
                let _ = air.read(As::Ultralight, false, &mut held.dump).await?;
                if let Some(card) = said::sum(&mut held.dump) {
                    show(&air, &mut files, held, card).await;
                }
            }
            let found = unlock::prepare(*method, *of, &mut held.dump)?;
            air.say(found).await;
        }
        Work::Unlock { secret, risk, of, path } => {
            permit?;
            open_up(&mut air, &mut files, held, (*secret, *risk, *of), path.as_ref(), chance(random)?).await?;
        }
        Work::OpenIt { of, method, may_lock } => {
            permit?;
            let path = if let Source::File(path) = of { Some(path) } else { None };
            let wants = if path.is_none() && *method == Method::Toniebox { Wants::SlixL } else { Wants::Hand };
            if path.is_some() {
                let card = given::bring(&mut files, of, held).await?;
                if let Some(card) = card {
                    show(&air, &mut files, held, card).await;
                }
            } else if wants == Wants::Hand {
                held.is_in(None);
                let patience = clock.sleep(u64::from(raw::PATIENCE) * 1000);
                match either(air.read(As::Best, false, &mut held.dump), patience).await {
                    Either::First(read) => read.map(drop)?,
                    Either::Second(()) => {
                        air.say(Found::Unlocked(Unlocked::Nobody)).await;
                        return Ok(());
                    }
                }
                if let Some(card) = said::sum(&mut held.dump) {
                    show(&air, &mut files, held, card).await;
                }
            }
            let found = unlock::prepare(*method, wants, &mut held.dump)?;
            let ready = if let Found::Prepared { secret, risk } = found { Some((secret, risk)) } else { None };
            air.say(found).await;
            match ready {
                None => {}
                Some((_, risk)) if risk != Risk::NoLimit && !may_lock => {
                    air.say(Found::Unlocked(Unlocked::Risky)).await;
                }
                Some((secret, risk)) => {
                    let opening = open_up(&mut air, &mut files, held, (secret, risk, wants), path, chance(random)?);
                    if let Either::First(opened) = either(opening, clock.sleep(u64::from(raw::PATIENCE) * 2000)).await {
                        return opened;
                    }
                    air.say(Found::Unlocked(Unlocked::Nobody)).await;
                }
            }
        }
        Work::Scan { seconds } => {
            let found = match raw::scan(&mut air, *seconds, &mut held.dump).await? {
                Some((text, lines, scan)) => Found::Speaks(lines, text, scan),
                None => Found::NoCard,
            };
            air.say(found).await;
        }
        Work::Talk(exchange) => {
            permit?;
            let (uid, answers, talked) = raw::talk(&mut air, exchange).await?;
            air.say(Found::Talked(uid, answers, talked)).await;
        }
        Work::Page { page, write, seconds } => {
            if write.is_some() {
                permit?;
            }
            let (uid, paged) = raw::page(&mut air, *page, *write, *seconds).await?;
            air.say(Found::Paged(uid, paged)).await;
        }
        Work::Field => {
            permit?;
            raw::field(&mut air).await?;
        }
        Work::Chip => {
            let chip = said::chip(&held.dump).ok_or(Error::NotFound)?;
            air.say(Found::Chip(chip)).await;
        }
        Work::Room { path } => {
            let room = file::room(&mut files, path.as_str()).await?;
            air.say(Found::Room(room)).await;
        }
        Work::Maker { code } => {
            let maker = names::maker(&mut files, &mut held.dump, clock, *code).await;
            air.say(Found::Maker(maker)).await;
        }
        Work::Listen { of, seconds } => {
            let permit = permit?;
            if let Some(card) = given::bring(&mut files, of, held).await? {
                show(&air, &mut files, held, card).await;
            }
            let password = act::listen(&mut air, permit, &mut held.dump, *seconds).await?;
            air.say(Found::Said(password)).await;
        }
    }
    Ok(())
}

/// Bytes that nobody can guess. There can be none for a moment, and more come by themselves.
fn chance<const COUNT: usize>(random: &dyn Random) -> Result<[u8; COUNT], Trouble> {
    let mut bytes = [0; COUNT];
    random.fill(&mut bytes)?;
    Ok(bytes)
}

/// Opens a tag, and puts what was closed into the file of the card in hand.
async fn open_up<N: Near>(
    air: &mut Air<'_, N>,
    files: &mut Files<'_>,
    held: &mut Held,
    (secret, risk, of): (Secret, Risk, Wants),
    path: Option<&Path>,
    chance: [u8; 16],
) -> Result<(), Trouble> {
    held.is_unkept &= path.is_some();
    let before = file::sum(&mut held.dump);
    let unlocked = unlock::unlock(air, secret, risk, of, chance, &mut held.dump).await?;
    let is_changed = path.is_some() && file::sum(&mut held.dump) != before;
    if let Some(path) = path
        && is_changed
    {
        // It is open all the same. The screens say what is not saved, and offer to do it again.
        let _ = file::keep(files, path, held).await;
    }
    if let Some(card) = said::sum(&mut held.dump) {
        let revision = if let Some(path) = path { file::revision(files, path).await.unwrap_or(0) } else { 0 };
        show(air, files, held, InHand { is_changed, revision, path: path.cloned(), ..card }).await;
    }
    air.say(Found::Unlocked(unlocked)).await;
    Ok(())
}

/// Says which card is in hand, with what somebody knows of it.
async fn show<N: Near>(air: &Air<'_, N>, files: &mut Files<'_>, held: &mut Held, card: InHand) {
    let maker = card.maker_code().filter(|code| common_maker(*code).is_none());
    let known = names::known(files, &mut held.dump, air.clock, maker).await;
    air.say(Found::Card(InHand { known, is_unkept: held.is_unkept, ..card })).await;
}

/// The rows from this one on, as many as a screen keeps, and how many there are.
async fn list<N: Near>(air: &Air<'_, N>, held: &mut Held, level: Level, first: u16, style: Style) {
    let mut rows = [const { None }; crate::screen::Rows::ROWS];
    let mut count = 0;
    said::list(&mut held.dump, names::now(air.clock), level, style, &mut |entry| {
        if let Some(place) = usize::from(count).checked_sub(first.into()).and_then(|at| rows.get_mut(at)) {
            *place = Some(entry);
        }
        count += 1;
    });
    for (at, entry) in (first..).zip(rows.into_iter().flatten()) {
        air.say(Found::Row { at, entry }).await;
    }
    air.say(Found::Count(count)).await;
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
