// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want, with the ports of the device.

use core::future::poll_fn;
use core::ops::ControlFlow;
use core::task::Poll;

use oxiflipper_app::Tell;
use oxiflipper_badusb::{self as language, BuiltIn, Check, Doubt, Fault, Layout, Problem, Run, Step, Trouble};
use oxiflipper_hid::Lamps;
use oxiflipper_ports::{
    Clock, Files, Folder, Keyboard, Me, NoneLeft, NotReady, Path, Permit, Random, Stop, Stopped, Typing,
};
use oxiflipper_protocol::oxi::{BadusbTrouble, ProblemCode};
use oxiflipper_storage::{Error, File, Place, Stamp};
use oxiflipper_ui::{Stays, card_code};

use crate::{
    folders,
    keyboards::LayoutName,
    text,
    work::{
        Begins, Checked, Doing, End, Found, Gone, Keys, Letters, Order, PIECE, State, TROUBLES, What, Without, Work,
        duration, is_fault, told,
    },
};

pub const SCRIPTS: Folder = Folder::new("badusb");
pub const LAYOUTS: &str = "assets/layouts";

/// Whoever asked for it and forgot it has nothing typed into what is plugged in an hour later.
const LONGEST_WAIT: u64 = 120_000;

/// How often the screen hears where a script is, at most.
const TICK: u64 = 250;

/// A wait that is over before this is not worth a word.
const SHORT: u64 = 2000;

/// What a script is read and typed with.
pub struct Ports<'a> {
    pub files: Files<'a>,
    pub keyboard: &'a mut dyn Keyboard,
    pub clock: &'a dyn Clock,
}

/// A script that is paused, for the work that goes on with it.
#[derive(Default, Stays)]
pub struct Held(Option<Kept>);

#[derive(Stays)]
struct Kept {
    run: Run,
    me: Me,
    /// By how much the bar goes, in milliseconds.
    length: u64,
    size: u32,
    modified: Option<Stamp>,
    /// The computer that it knows, by the time since when that is there.
    since: Option<u64>,
    /// It rests, and no key is down.
    is_whole: bool,
}

/// What the first part of the code wants: the folders, and the options.
pub async fn work(
    work: &Work,
    files: Files<'_>,
    random: &dyn Random,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let done = match work {
        Work::Look => stop.race(|| folders::look(files, tell)).await,
        Work::Move => stop.race(|| folders::bring(files, tell)).await,
        Work::Assign { path, layout } => stop.race(|| folders::assign(files, path.as_str(), layout, tell)).await,
        Work::Layouts => stop.race(|| list(files, tell)).await,
        Work::Shuffle => {
            let mut bytes = [0; 6];
            Ok(match random.fill(&mut bytes) {
                Ok(()) => {
                    tell.fact(Found::Random(bytes)).await;
                    Ok(())
                }
                Err(NoneLeft) => Err(ProblemCode::Busy),
            })
        }
        Work::Open { .. } | Work::Read { .. } | Work::Type(_) => return Err(ProblemCode::Unsupported),
    };
    // Nobody wants to know any more.
    done.unwrap_or(Ok(()))
}

/// What is done with one script, for the part that has it. What a script types goes out only with the permit of that
/// work. `changes` gives what the work is by now, once, when the shell wants another value of it while it goes on.
pub async fn work_script(
    work: &Work,
    permit: Option<&impl Permit>,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    changes: &mut dyn FnMut() -> Option<Work>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Ports { files, keyboard, clock } = ports;
    let done = match work {
        Work::Open { what, keys } => stop.race(|| open(files, what, keys, tell)).await,
        Work::Read { what, from } => stop.race(|| read(files, what, *from, tell)).await,
        Work::Type(order) => {
            let Some(permit) = permit else { return Err(ProblemCode::Refused) };
            type_it(order, permit, files, keyboard, clock, held, stop, changes, tell).await
        }
        Work::Look | Work::Move | Work::Assign { .. } | Work::Layouts | Work::Shuffle => {
            return Err(ProblemCode::Unsupported);
        }
    };
    // Nobody wants to know any more.
    done.unwrap_or(Ok(()))
}

/// A script, from the card or from who asked.
struct Script<'a> {
    files: Files<'a>,
    /// Empty when it is not on the card.
    path: &'a str,
    text: Text<'a>,
    size: u32,
    modified: Option<Stamp>,
}

enum Text<'a> {
    File(File),
    Here(&'a [u8]),
}

impl<'a> Script<'a> {
    async fn open(mut files: Files<'a>, what: &'a What) -> Result<Self, ProblemCode> {
        let path = match what {
            What::Text(text) => {
                let text = text.as_str().as_bytes();
                return Ok(Self { files, path: "", text: Text::Here(text), size: length(text.len()), modified: None });
            }
            What::File(path) => path.as_str(),
        };
        let place = Path::named(path).map_err(card_code)?;
        let info = files.stat(place).await.map_err(card_code)?;
        let file = files.open(place).await.map_err(card_code)?;
        let size = u32::try_from(file.size()).unwrap_or(u32::MAX);
        Ok(Self { files, path, text: Text::File(file), size, modified: Some(info.modified) })
    }

    /// It gives less than there is room for only at the end.
    async fn read(&mut self, from: u32, into: &mut [u8]) -> Result<usize, Error> {
        match &mut self.text {
            Text::File(file) => self.files.read(file, from.into(), into).await,
            Text::Here(text) => {
                let rest = usize::try_from(from).ok().and_then(|from| text.get(from..)).unwrap_or_default();
                Ok(into.iter_mut().zip(rest).map(|(place, byte)| *place = *byte).count())
            }
        }
    }

    /// The keyboard that it is typed with, by the order of [`Keys`]. One that was said by hand has to be there. `own` is
    /// the one that is kept for this script.
    async fn layout(
        &mut self,
        keys: &Keys,
        own: &LayoutName,
    ) -> Result<(LayoutName, Layout, Option<Gone>), ProblemCode> {
        let Keys { by_hand, usual } = keys;
        if !by_hand.as_str().is_empty() {
            let layout = layout(&mut self.files, by_hand.as_str()).await.map_err(|_| ProblemCode::Invalid)?;
            return Ok((by_hand.clone(), layout, None));
        }
        if own.as_str().is_empty() {
            return self.said_layout(usual).await;
        }
        match layout(&mut self.files, own.as_str()).await {
            Ok(layout) => Ok((own.clone(), layout, None)),
            Err(why) => {
                let (name, layout, _) = self.said_layout(usual).await?;
                Ok((name, layout, Some(Gone { name: own.clone(), is_own: true, why })))
            }
        }
    }

    /// The one that the script says, or the usual one.
    async fn said_layout(&mut self, usual: &LayoutName) -> Result<(LayoutName, Layout, Option<Gone>), ProblemCode> {
        let mut start = [0; 512];
        let count = self.read(0, &mut start).await.map_err(card_code)?;
        if let Some(name) = says_layout(&start[..count])
            && let Ok(layout) = layout(&mut self.files, name.as_str()).await
        {
            return Ok((name, layout, None));
        }
        match layout(&mut self.files, usual.as_str()).await {
            Ok(layout) if usual.as_str().is_empty() => Ok((LayoutName::of(US), layout, None)),
            Ok(layout) => Ok((usual.clone(), layout, None)),
            Err(why) => Ok((LayoutName::of(US), Layout::US, Some(Gone { name: usual.clone(), is_own: false, why }))),
        }
    }

    async fn check(&mut self, keys: &Keys, tell: &Tell<'_, Found>) -> Result<(Checked, Layout), ProblemCode> {
        let own = match self.path {
            "" => LayoutName::default(),
            path => folders::kept(&mut self.files, path).await.map_err(card_code)?,
        };
        let (name, layout, gone) = self.layout(keys, &own).await?;
        let mut notes = Notes::default();
        let mut check = Check::new(&layout);
        let (mut bytes, mut at) = ([0; PIECE], 0);
        loop {
            let count = self.read(at, &mut bytes).await.map_err(card_code)?;
            if count == 0 {
                break;
            }
            for bytes in bytes[..count].chunks(FEW) {
                check.read(bytes, |problem| notes.take(problem));
                notes.tell(tell).await;
            }
            at += length(count);
        }
        let summary = check.finish(|problem| notes.take(problem));
        notes.tell(tell).await;
        let Notes { count, stops_at, missing, never, .. } = notes;
        let checked = Checked {
            size: self.size,
            lines: summary.lines,
            length: summary.length,
            can_finish: summary.can_finish,
            awaits_person: summary.awaits_person,
            stops_at,
            count,
            identity: summary.identity,
            layout: name,
            own,
            gone,
            missing,
            never,
        };
        tell.fact(Found::Checked(checked.clone())).await;
        Ok((checked, layout))
    }
}

/// So many bytes are checked at once. What a check finds in them has room in [`Notes`]: a problem is known at a letter or
/// at the end of a line, and there are only a few in one of these.
const FEW: usize = 4;

/// What a check finds.
#[derive(Default)]
struct Notes {
    /// Not told yet.
    new: [Option<BadusbTrouble>; 2 * FEW],
    told: usize,
    count: u32,
    stops_at: u32,
    missing: Letters,
    never: Letters,
}

impl Notes {
    fn take(&mut self, problem: Problem) {
        if let Trouble::Fault(Fault::NoKey(letter)) | Trouble::Doubt(Doubt::NotTyped(letter)) = problem.what {
            if letter.is_ascii() { &mut self.missing } else { &mut self.never }.push(letter);
        }
        let trouble = told(problem);
        let is_first_fault = self.stops_at == 0 && is_fault(&trouble);
        if is_first_fault {
            self.stops_at = trouble.line;
        }
        self.count = self.count.saturating_add(1);
        // The one that stops it is what the person reads first, so that one is always told.
        if (self.told < TROUBLES || is_first_fault)
            && let Some(place) = self.new.iter_mut().find(|place| place.is_none())
        {
            *place = Some(trouble);
            self.told += 1;
        }
    }

    async fn tell(&mut self, tell: &Tell<'_, Found>) {
        for trouble in self.new.iter_mut().filter_map(Option::take) {
            tell.fact(Found::Trouble(trouble)).await;
        }
    }
}

const US: &str = "en-US";

/// "REM layout: pt-BR", in one of the first ten lines. Whoever does not know it reads a comment.
fn says_layout(start: &[u8]) -> Option<LayoutName> {
    // The last line may go on after this.
    let is_all = start.len() < 512;
    let end = if is_all { start.len() } else { start.iter().rposition(|byte| *byte == b'\n').unwrap_or(0) };
    start[..end].split(|byte| *byte == b'\n').take(10).find_map(|line| {
        let comment = str::from_utf8(line).ok()?.trim().strip_prefix("REM ")?;
        LayoutName::whole(comment.trim_start().strip_prefix("layout:")?.trim())
    })
}

pub async fn layout(files: &mut Files<'_>, name: &str) -> Result<Layout, Without> {
    if name.is_empty() {
        return Ok(Layout::US);
    }
    if let Some(ours) = BuiltIn::find(name) {
        return Ok(ours.layout());
    }
    read_layout(files, SCRIPTS, name).await.map(|bytes| Layout::of(&bytes))
}

/// The file of a layout, in one of the folders with scripts.
pub async fn read_layout(
    files: &mut Files<'_>,
    folder: Folder,
    name: &str,
) -> Result<[u8; Layout::FILE_SIZE], Without> {
    let path = layout_path(name);
    let path = folder.path(path.as_str()).map_err(|_| Without::NotThere)?;
    let mut file = files.open(path).await.map_err(|_| Without::NotThere)?;
    let mut bytes = [0; Layout::FILE_SIZE];
    if file.size() != Layout::FILE_SIZE as u64 || files.read(&mut file, 0, &mut bytes).await != Ok(bytes.len()) {
        return Err(Without::Damaged);
    }
    Ok(bytes)
}

pub fn layout_path(name: &str) -> oxiflipper_design::Text<96> {
    oxiflipper_design::Text::from_format(format_args!("{LAYOUTS}/{name}.kl"))
}

fn length(bytes: usize) -> u32 {
    u32::try_from(bytes).unwrap_or(u32::MAX)
}

async fn open(files: Files<'_>, what: &What, keys: &Keys, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let mut script = Script::open(files, what).await?;
    give(&mut script, 0, tell).await?;
    script.check(keys, tell).await.map(drop)
}

async fn read(files: Files<'_>, what: &What, from: u32, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    give(&mut Script::open(files, what).await?, from, tell).await
}

/// As much of the text as the screen keeps.
async fn give(script: &mut Script<'_>, from: u32, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    for piece in 0..text::SIZE / PIECE {
        let mut bytes = [0; PIECE];
        let at = from.saturating_add(length(piece * PIECE));
        let length = script.read(at, &mut bytes).await.map_err(card_code)?;
        if length == 0 {
            break;
        }
        tell.fact(Found::Piece { at, bytes, length }).await;
    }
    Ok(())
}

/// A card that is not there has none, and those of the firmware still are.
async fn list(mut files: Files<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let (found, next) = match next_layout(&mut files, SCRIPTS, place).await {
            Ok(found) => found,
            Err(Error::Gone | Error::NotFound) => return Ok(()),
            Err(error) => return Err(card_code(error)),
        };
        if let Some((name, is_whole)) = found {
            tell.fact(Found::Layout { name, is_whole }).await;
        }
        from = next;
    }
    Ok(())
}

/// The first file of a layout from this place on, with whether it has the right size, and where the next one is.
pub async fn next_layout(
    files: &mut Files<'_>,
    folder: Folder,
    from: Place,
) -> Result<(Option<(LayoutName, bool)>, Option<Place>), Error> {
    let mut found = None;
    let next = files.list(folder.path(LAYOUTS)?, from, |listed| {
        let name = listed.name.strip_suffix(".kl").filter(|name| !listed.is_cut && !name.starts_with('.'));
        let Some(name) = name.filter(|_| !listed.info.is_folder).and_then(LayoutName::whole) else {
            return ControlFlow::Continue(());
        };
        if found.is_some() {
            return ControlFlow::Break(());
        }
        found = Some((name, listed.info.size == Layout::FILE_SIZE as u64));
        ControlFlow::Continue(())
    });
    let next = next.await?;
    Ok((found, next))
}

#[allow(clippy::too_many_arguments, reason = "each is another part of the device")]
async fn type_it(
    order: &Order,
    permit: &impl Permit,
    files: Files<'_>,
    keyboard: &mut dyn Keyboard,
    clock: &dyn Clock,
    held: &mut Held,
    stop: &Stop,
    changes: &mut dyn FnMut() -> Option<Work>,
    tell: &Tell<'_, Found>,
) -> Result<Result<(), ProblemCode>, Stopped> {
    let prepared = stop.race(|| prepare(order, files, held, tell)).await?;
    let mut script = match prepared {
        Ok(Ok(script)) => script,
        Ok(Err(end)) => return Ok(tell_end(end, tell).await),
        Err(code) => return Ok(Err(code)),
    };
    let Some(kept) = &mut held.0 else { return Ok(Err(ProblemCode::Failed)) };
    let end = match Typing::begin(keyboard, permit, &kept.me, order.takes_over) {
        Ok(typing) => run(order.begins, &mut script, typing, clock, kept, stop, changes, tell).await,
        Err(NotReady::InUse(by)) => Some(End::InUse(by)),
        Err(NotReady::Failed) => Some(End::NotStarted),
    };
    if !kept.is_whole {
        held.0 = None;
    }
    Ok(match end {
        Some(end) => tell_end(end, tell).await,
        None => Ok(()),
    })
}

async fn tell_end(end: End, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let result = match end {
        End::Done => Ok(()),
        End::Trouble(_) => Err(ProblemCode::Invalid),
        End::Lost => Err(ProblemCode::LinkLost),
        End::Unreadable => Err(ProblemCode::NoCard),
        End::InUse(_) => Err(ProblemCode::Busy),
        End::NotStarted => Err(ProblemCode::Failed),
        End::NobodyCame => Err(ProblemCode::NotAnswered),
        End::Changed => Err(ProblemCode::Changed),
    };
    tell.fact(Found::Ended(end)).await;
    result
}

/// Has the script open and what is typed of it in `held`, new or as it was paused.
async fn prepare<'a>(
    order: &'a Order,
    files: Files<'a>,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Result<Script<'a>, End>, ProblemCode> {
    let mut script = Script::open(files, &order.what).await?;
    if order.begins == Begins::Start {
        held.0 = None;
        let (checked, layout) = script.check(&order.keys, tell).await?;
        if !checked.can_finish && !order.anyway {
            return Err(ProblemCode::Invalid);
        }
        let way = order.way.unwrap_or_else(|| order.mine.way(checked.identity.as_ref()));
        held.0 = Some(Kept {
            run: Run::new(&layout),
            me: order.mine.me(way, checked.identity.as_ref()),
            length: duration(checked.length, way),
            size: script.size,
            modified: script.modified,
            since: None,
            is_whole: false,
        });
        return Ok(Ok(script));
    }
    Ok(match &held.0 {
        // It was not over by itself when it had to be, so nobody knows where it was.
        None | Some(Kept { is_whole: false, .. }) => Err(End::Lost),
        Some(kept) if (kept.size, kept.modified) != (script.size, script.modified) => Err(End::Changed),
        Some(_) => Ok(script),
    })
}

/// What the wait was for.
enum Woke {
    /// It is time, or there is something else to do.
    Up,
    /// The person pressed the key that the script waits for.
    Key,
    Computer(Option<u64>),
}

/// Types until the end, or until somebody wants a pause. Then there is no end, and [`Kept`] is whole.
#[allow(clippy::too_many_arguments, reason = "each is another part of the device")]
async fn run(
    begins: Begins,
    script: &mut Script<'_>,
    mut typing: Typing<'_>,
    clock: &dyn Clock,
    kept: &mut Kept,
    stop: &Stop,
    changes: &mut dyn FnMut() -> Option<Work>,
    tell: &Tell<'_, Found>,
) -> Option<End> {
    if let Me::Bluetooth { .. } = kept.me {
        tell.fact(Found::Called(typing.called())).await;
    }
    // Nobody listens since then, so this one is always news.
    let since = poll_fn(|cx| typing.poll_computer(cx, Some(u64::MAX))).await;
    kept.meet(since, clock.now());
    kept.is_whole = false;
    if begins != Begins::Start {
        kept.run.resume(clock.now());
    }
    if begins == Begins::Key {
        kept.run.go_on(clock.now());
    }
    let mut news = News::default();
    let mut lamps: Option<Lamps> = None;
    let mut alone_since = clock.now();
    loop {
        let now = clock.now();
        let is_wanted = stop.is_wanted();
        if !is_wanted {
            kept.run.pause(now);
        }
        // All that it can become is one for which the person pressed the key.
        if changes().is_some() {
            kept.run.go_on(now);
        }
        if typing.lamps() != lamps {
            lamps = typing.lamps();
            lamps.into_iter().for_each(|lamps| kept.run.set_lamps(lamps));
        }
        if kept.since.is_some() {
            alone_since = now;
        }
        let step = kept.run.next(now);
        news.tell(kept, now, matches!(step, Step::Over(_)), tell).await;
        let until = match step {
            Step::Read { offset } => {
                let mut bytes = [0; PIECE];
                match script.read(offset, &mut bytes).await {
                    Ok(count) => kept.run.read(&bytes[..count]),
                    Err(_) => kept.run.cannot_read(clock.now()),
                }
                continue;
            }
            Step::Send(report) => {
                if typing.send(&report).await.is_err() {
                    kept.meet(None, clock.now());
                }
                continue;
            }
            Step::Over(end) => {
                return match end {
                    language::End::Done => Some(End::Done),
                    language::End::Stopped => None,
                    language::End::Disconnected => Some(End::Lost),
                    language::End::Unreadable => Some(End::Unreadable),
                    language::End::Fault(place, fault) => {
                        Some(End::Trouble(told(Problem { place, what: Trouble::Fault(fault) })))
                    }
                };
            }
            // Only a moment, so that something else has its turn.
            Step::Wait { until } if until <= now => now + 1,
            Step::Wait { .. } | Step::Idle if !is_wanted => {
                kept.is_whole = true;
                return None;
            }
            Step::Idle if kept.since.is_none() && now >= alone_since + LONGEST_WAIT => {
                kept.run.pause(now);
                kept.is_whole = true;
                return Some(End::NobodyCame);
            }
            Step::Idle if kept.since.is_none() => alone_since + LONGEST_WAIT,
            Step::Idle => u64::MAX,
            Step::Wait { until } => until.min(now + TICK),
        };
        let wait = poll_fn(|cx| {
            if stop.is_wanted() != is_wanted {
                return Poll::Ready(Woke::Up);
            }
            if changes().is_some() {
                return Poll::Ready(Woke::Key);
            }
            if let Poll::Ready(since) = typing.poll_computer(cx, kept.since) {
                return Poll::Ready(Woke::Computer(since));
            }
            clock.poll_until(cx, until).map(|()| Woke::Up)
        });
        match stop.race(|| wait).await {
            Ok(Woke::Computer(since)) => kept.meet(since, clock.now()),
            Ok(Woke::Key) => kept.run.go_on(clock.now()),
            Ok(Woke::Up) | Err(Stopped) => {}
        }
    }
}

impl Kept {
    /// Another computer, the same one again, or none.
    fn meet(&mut self, since: Option<u64>, now: u64) {
        if since == self.since {
            return;
        }
        if self.since.is_some() {
            self.run.disconnected(now);
        }
        since.into_iter().for_each(|since| self.run.connected(since));
        self.since = since;
    }
}

/// What the screen heard last.
#[derive(Default)]
struct News {
    state: Option<State>,
    done: u32,
    at: u64,
}

impl News {
    async fn tell(&mut self, kept: &Kept, now: u64, is_over: bool, tell: &Tell<'_, Found>) {
        let status = kept.run.status(now);
        let waits = matches!(self.state, Some(State { doing: Doing::Waits(_), .. }));
        let doing = match status.doing {
            language::Doing::AwaitsComputer if kept.since.is_none() => Doing::AwaitsComputer,
            language::Doing::AwaitsComputer => Doing::Starts,
            language::Doing::Waits { left_ms } if waits || left_ms > SHORT => {
                Doing::Waits(u32::try_from(left_ms.div_ceil(1000)).unwrap_or(u32::MAX))
            }
            language::Doing::Types | language::Doing::Waits { .. } => Doing::Types,
            language::Doing::AwaitsButton => Doing::AwaitsKey,
            // It is where it was.
            language::Doing::Paused | language::Doing::Over(_) => self.state.map_or(Doing::Starts, |state| state.doing),
        };
        let seconds = u32::try_from(status.elapsed_ms / 1000).unwrap_or(u32::MAX);
        let state = State { line: status.line, seconds, doing };
        let is_other =
            self.state.is_none_or(|old| core::mem::discriminant(&old.doing) != core::mem::discriminant(&doing));
        if self.state == Some(state) || !is_other && !is_over && now < self.at + TICK {
            return;
        }
        (self.state, self.at) = (Some(state), now);
        tell.fact(Found::State(state)).await;
        // How long it takes is only about right, so the bar is full when it is over and not before.
        let done = (status.elapsed_ms.saturating_mul(1000) / kept.length.max(1)).min(999);
        let done = u32::try_from(done).unwrap_or(999).max(self.done);
        if done != self.done {
            self.done = done;
            tell.progress(done, 1000);
        }
    }
}
