// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want, over the ports. Whatever it took from the device is as it was when it ends, also when it is
//! dropped halfway. Each part of the code has its own works, and [`reach`] has the ones of the second.

use core::future::poll_fn;
use core::ops::{Deref, DerefMut};
use core::pin::pin;
use core::task::{Context, Poll};

use oxiflipper_app::Tell;
use oxiflipper_design::{Text, Touch};
use oxiflipper_ports::{
    Card, Clock, Files, Folder, Stop,
    bench::{Body, Inside, Refused, Rgb, Subghz, Wave, Wrong},
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::File;
use oxiflipper_ui::{Permit, Work as _, card_code};

use crate::{
    What, Work,
    body::TURNS,
    health::Health,
    tune::{self, Tune},
    work::{Found, Lamp, Melody, Strokes},
};

pub(crate) mod reach;

pub use reach::{ReachPorts, run_reach};

/// The parts of the device that [`run`] uses. Each of them is only used while a work needs it.
pub struct Ports<'p> {
    pub clock: &'p dyn Clock,
    pub inside: &'p dyn Inside,
    pub body: &'p mut dyn Body,
    pub card: &'p dyn Card,
}

/// What sends ends after this, in milliseconds, whoever asked for it and for how long.
const LONGEST: u32 = 300_000;
/// A card only answers.
const LONGEST_ANSWERS: u32 = 600_000;

/// Gives back what it has, however the work ends.
struct Until<'p, P: ?Sized> {
    port: &'p mut P,
    rest: fn(&mut P),
}

impl<P: ?Sized> Drop for Until<'_, P> {
    fn drop(&mut self) {
        (self.rest)(self.port);
    }
}

impl<P: ?Sized> Deref for Until<'_, P> {
    type Target = P;

    fn deref(&self) -> &P {
        self.port
    }
}

impl<P: ?Sized> DerefMut for Until<'_, P> {
    fn deref_mut(&mut self) -> &mut P {
        self.port
    }
}

/// Counts what is left of the time that a work has.
struct Time<'c> {
    clock: &'c dyn Clock,
    longest: Option<u32>,
    ends_at: Option<u64>,
}

impl Time<'_> {
    /// Waits so many milliseconds, unless all of the time is over before that. It says whether there is any left.
    async fn goes_on(&self, milliseconds: u64) -> bool {
        let next = self.clock.now().saturating_add(milliseconds);
        match self.ends_at {
            Some(end) if end < next => {
                self.clock.until(end).await;
                false
            }
            _ => {
                self.clock.until(next).await;
                true
            }
        }
    }

    /// The same, with something else that is asked meanwhile. When that has an answer it does not wait any longer.
    async fn goes_on_beside<T>(
        &self,
        milliseconds: u64,
        mut poll: impl FnMut(&mut Context<'_>) -> Poll<T>,
    ) -> Result<bool, T> {
        let mut rest = pin!(self.goes_on(milliseconds));
        poll_fn(|cx| match poll(cx) {
            Poll::Ready(answer) => Poll::Ready(Err(answer)),
            Poll::Pending => rest.as_mut().poll(cx).map(Ok),
        })
        .await
    }

    fn poll_end(&self, cx: &mut Context<'_>) -> Poll<()> {
        self.ends_at.map_or(Poll::Pending, |end| self.clock.poll_until(cx, end))
    }
}

const fn code(why: &Refused) -> ProblemCode {
    match why {
        Refused::Region | Refused::NoRegion => ProblemCode::Region,
        Refused::Unsupported => ProblemCode::Unsupported,
        Refused::Busy(_) => ProblemCode::Busy,
        Refused::NoRoom => ProblemCode::TooManyOpen,
        Refused::Failed | Refused::NoFiveVolts | Refused::Stuck | Refused::Wrong(_) => ProblemCode::Failed,
    }
}

/// What the ports say, as this area tells it.
struct Say<'s, 't> {
    inside: &'s dyn Inside,
    tell: &'s Tell<'t, Found>,
}

impl Say<'_, '_> {
    async fn fact(&self, found: Found) {
        self.tell.fact(found).await;
    }

    /// The screen has words for why, and a program only hears the code, so the rest is in the log.
    async fn refused(&self, why: Refused) -> ProblemCode {
        let words = match &why {
            Refused::Wrong(Wrong { what, measured, expected }) => {
                let what = what.as_str();
                Text::<64>::from_format(format_args!("{what} is {measured:#04X}, and not {expected:#04X}"))
            }
            Refused::Busy(who) => Text::from_format(format_args!("in use by {}", who.as_str())),
            Refused::Region => Text::of("not allowed here"),
            Refused::NoRegion => Text::of("nobody said where this is"),
            Refused::Unsupported => Text::of("this part cannot"),
            Refused::NoRoom => Text::of("no memory left"),
            Refused::Failed => Text::of("no answer"),
            Refused::NoFiveVolts => Text::of("no answer, and the pins have no 5 V"),
            Refused::Stuck => Text::of("it does not get where it was told to"),
        };
        self.inside.note(format_args!("test: {}", words.as_str()));
        let code = code(&why);
        self.fact(Found::Refused(why)).await;
        code
    }

    async fn check<T>(&self, done: Result<T, Refused>) -> Result<T, ProblemCode> {
        match done {
            Ok(done) => Ok(done),
            Err(why) => Err(self.refused(why).await),
        }
    }

    /// A radio says what it is tuned to, or why it does not do it.
    async fn tuned(&self, wave: &Wave, done: Result<u32, Refused>) -> Result<(), ProblemCode> {
        // One on the pins that does not answer is not there.
        let is_missing = matches!(wave, Wave::Subghz { radio: Subghz::Outside, .. })
            && matches!(done, Err(Refused::Failed | Refused::NoFiveVolts));
        let kilohertz = self.check(done).await.map_err(|code| if is_missing { ProblemCode::NotFound } else { code })?;
        self.fact(Found::Tuned(kilohertz)).await;
        Ok(())
    }
}

/// For who could not even get the parts that a work needs: says why, as a work that finds out by itself does.
pub async fn refuse(why: Refused, inside: &dyn Inside, tell: &Tell<'_, Found>) -> ProblemCode {
    Say { inside, tell }.refused(why).await
}

impl<'c> Time<'c> {
    /// What sends does nothing without a permit for that, and always ends.
    fn of(work: &Work, permit: Option<&Permit>, clock: &'c dyn Clock) -> Result<Self, ProblemCode> {
        let effect = work.effect();
        let is_let = effect <= Effect::Listens || permit.is_some_and(|permit| permit.effect() >= effect);
        if !is_let {
            return Err(ProblemCode::Refused);
        }
        let most = if matches!(work.what, What::Card { .. }) { LONGEST_ANSWERS } else { LONGEST };
        let longest = match effect {
            Effect::Sends => Some(work.longest.unwrap_or(most).min(most)),
            _ => work.longest,
        };
        Ok(Self { clock, longest, ends_at: longest.map(|longest| clock.now().saturating_add(longest.into())) })
    }
}

/// Does what a screen of the first part wants. It ends when it is done, when its time is over, or when it is stopped.
/// `later` gives what the work became, once each time: see `Changes::take` of the runner.
pub async fn run(
    work: &Work,
    later: &dyn Fn() -> Option<Work>,
    permit: Option<&Permit>,
    ports: Ports<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let time = Time::of(work, permit, ports.clock)?;
    let say = Say { inside: ports.inside, tell };
    // Whoever stopped it knows that.
    stop.race(|| look(&work.what, later, ports, &time, &say)).await.unwrap_or(Ok(()))
}

async fn look(
    what: &What,
    later: &dyn Fn() -> Option<Work>,
    ports: Ports<'_>,
    time: &Time<'_>,
    say: &Say<'_, '_>,
) -> Result<(), ProblemCode> {
    let Say { inside, tell } = *say;
    match what {
        What::Keys(strokes) => write_down(*strokes, later, inside, time).await,
        What::Memory => loop {
            tell.fact(Found::Memory(inside.memory())).await;
            for (at, piece) in (0..).map_while(|at| inside.piece(at)).enumerate() {
                tell.fact(Found::Piece(at, piece)).await;
            }
            if !time.goes_on(1000).await {
                return Ok(());
            }
        },
        What::Tasks => loop {
            let mut count = 0;
            while let Some(task) = inside.task(count) {
                tell.fact(Found::Task(count, task)).await;
                count += 1;
            }
            tell.fact(Found::Tasks { count, idle: inside.idle() }).await;
            if !time.goes_on(1000).await {
                return Ok(());
            }
        },
        What::Health => {
            tell.fact(Found::Health(Health::of(inside))).await;
            Ok(())
        }
        What::Log { after, level } => {
            let mut after = *after;
            loop {
                if let Some(level) = level {
                    inside.follow_log(*level);
                }
                let mut has_any = false;
                while let Some(line) = inside.log(after) {
                    after = line.number;
                    has_any |= level.is_none_or(|level| line.level <= level);
                    // Who shows it leaves out what is under the level, and counts what is missing.
                    tell.fact(Found::Line(line)).await;
                }
                // Who waits only for a while wants the next ones, and not all of them until then.
                if has_any && time.ends_at.is_some() || !time.goes_on(100).await {
                    return Ok(());
                }
            }
        }
        What::LogPins => loop {
            tell.fact(Found::LogPins(inside.log_pins_user())).await;
            if !time.goes_on(1000).await {
                return Ok(());
            }
        },
        What::Power => loop {
            tell.fact(Found::Power(say.check(inside.power()).await?)).await;
            if !time.goes_on(500).await {
                return Ok(());
            }
        },
        What::Registers => loop {
            let mut count = 0;
            while let Some(register) = inside.register(count) {
                tell.fact(Found::Register(count, register)).await;
                count += 1;
            }
            if count == 0 {
                return Err(ProblemCode::Failed);
            }
            if !time.goes_on(1000).await {
                return Ok(());
            }
        },
        What::Pictures => {
            while time.goes_on(1000).await {
                tell.fact(Found::Pictures(inside.pictures())).await;
            }
            Ok(())
        }
        What::Lamp(lamp) => shine(&mut *Until { port: ports.body, rest: Body::rest }, *lamp, time, say).await,
        What::Shake => {
            let mut body = Until { port: ports.body, rest: Body::rest };
            body.motor(true);
            body.light(Rgb([0, 255, 0]));
            stays(&mut *body, time, say).await
        }
        What::Play { tune, volume } => {
            let mut body = Until { port: ports.body, rest: Body::rest };
            play(tune, *volume, &mut *body, ports.card, time.clock, say).await
        }
        What::Panel(panel) => {
            let mut body = Until { port: ports.body, rest: Body::rest };
            body.panel(*panel);
            while time.goes_on(1000).await {
                say.check(body.check()).await?;
                tell.fact(Found::Pictures(inside.pictures())).await;
            }
            Ok(())
        }
        // These are of the other part.
        What::Send(_) | What::Hop { .. } | What::Bursts | What::Field(_) | What::Card { .. } => {
            Err(ProblemCode::Unsupported)
        }
        What::Cable | What::Usb(_) | What::Stack | What::Timings(_) | What::Signals | What::Listen(_) => {
            Err(ProblemCode::Unsupported)
        }
    }
}

/// One line for each thing that a key did.
async fn write_down(
    mut strokes: Strokes,
    later: &dyn Fn() -> Option<Work>,
    inside: &dyn Inside,
    time: &Time<'_>,
) -> Result<(), ProblemCode> {
    let mut written = Strokes::default();
    loop {
        for touch in strokes.since(&written) {
            let (key, does) = match touch {
                Touch::Press(key) => (key, "pressed"),
                Touch::Repeat(key) => (key, "again"),
                Touch::Hold(key) => (key, "down"),
                Touch::Release(key) => (key, "up"),
                // No key of the device.
                Touch::Letter(_) | Touch::Edit(_) => continue,
            };
            inside.note(format_args!("keys: {key:?} {does}"));
        }
        written = strokes;
        // The runner wakes this when there is a change.
        let next = poll_fn(|cx| match later() {
            Some(work) => Poll::Ready(Some(work)),
            None => time.poll_end(cx).map(|()| None),
        });
        match next.await {
            Some(Work { what: What::Keys(now), .. }) => strokes = now,
            Some(_) => {}
            None => return Ok(()),
        }
    }
}

/// Until the time is over, or something of it is not as it was told.
async fn stays(body: &mut dyn Body, time: &Time<'_>, say: &Say<'_, '_>) -> Result<(), ProblemCode> {
    while time.goes_on(250).await {
        say.check(body.check()).await?;
    }
    Ok(())
}

async fn shine(body: &mut dyn Body, lamp: Lamp, time: &Time<'_>, say: &Say<'_, '_>) -> Result<(), ProblemCode> {
    fn set(body: &mut dyn Body, lamp: Lamp) {
        match lamp {
            Lamp::Steady(light) => body.light(light),
            Lamp::Blinks(light) => body.blink(light),
            Lamp::With(light, display) => {
                body.light(light);
                body.display(display);
            }
            Lamp::Off | Lamp::Turns => body.light(Rgb::default()),
        }
    }
    if lamp == Lamp::Turns {
        for lamp in TURNS {
            set(body, lamp);
            if !time.goes_on(1000).await {
                return Ok(());
            }
            say.check(body.check()).await?;
        }
        return Ok(());
    }
    set(body, lamp);
    stays(body, time, say).await
}

/// A tune, a piece at a time.
enum Score<'t> {
    Text(&'t [u8]),
    File { files: Files<'t>, file: File, at: u64 },
}

impl<'t> Score<'t> {
    async fn open(tune: &'t Melody, card: &'t dyn Card) -> Result<Self, ProblemCode> {
        let path = match tune {
            Melody::File(path) => path,
            Melody::Text(text) => return Ok(Self::Text(text.as_str().as_bytes())),
            Melody::Test | Melody::Tone(..) => return Ok(Self::Text(tune::TEST.as_bytes())),
        };
        let rest = path.as_str().strip_prefix("/ext/").ok_or(ProblemCode::Invalid)?;
        let path = Folder::CARD.path(rest).map_err(card_code)?;
        let mut files = Files::new(card);
        let file = files.open(path).await.map_err(card_code)?;
        Ok(Self::File { files, file, at: 0 })
    }

    /// The next letters, and none at the end.
    async fn read(&mut self, into: &mut [u8]) -> Result<usize, ProblemCode> {
        match self {
            Self::Text(text) => {
                let (now, rest) = text.split_at(text.len().min(into.len()));
                into[..now.len()].copy_from_slice(now);
                *text = rest;
                Ok(now.len())
            }
            Self::File { files, file, at } => {
                let count = files.read(file, *at, into).await.map_err(card_code)?;
                *at += count as u64;
                Ok(count)
            }
        }
    }
}

/// Reads all of a tune once before it plays, so one with a mistake makes no sound.
async fn play(
    melody: &Melody,
    volume: u8,
    body: &mut dyn Body,
    card: &dyn Card,
    clock: &dyn Clock,
    say: &Say<'_, '_>,
) -> Result<(), ProblemCode> {
    let Say { inside, tell } = say;
    if let Melody::Tone(hertz, milliseconds) = *melody {
        body.tone(Some((hertz, volume)));
        say.check(body.check()).await?;
        clock.sleep(milliseconds.into()).await;
        tell.progress(milliseconds, milliseconds);
        return Ok(());
    }
    let mut total = 0;
    for is_heard in [false, true] {
        let mut score = Score::open(melody, card).await?;
        let (mut tune, mut letters, mut done) = (Tune::default(), [0; 32], 0_u32);
        loop {
            let count = score.read(&mut letters).await?;
            let end = (count == 0).then_some(None);
            for letter in letters[..count].iter().copied().map(Some).chain(end) {
                let note = if let Some(letter) = letter { tune.feed(letter) } else { tune.finish() };
                let note = match note {
                    Ok(Some(note)) => note,
                    Ok(None) => continue,
                    Err(mistake) => {
                        let (at, letters) = (mistake.at, mistake.letters.as_str());
                        inside.note(format_args!("sound: a mistake at letter {at}: {letters}"));
                        tell.fact(Found::Mistake(mistake)).await;
                        return Err(ProblemCode::Invalid);
                    }
                };
                done = done.saturating_add(note.milliseconds);
                if is_heard {
                    body.tone(note.hertz.map(|hertz| (hertz, volume)));
                    say.check(body.check()).await?;
                    clock.sleep(note.milliseconds.into()).await;
                    tell.progress(done, total);
                }
            }
            if count == 0 {
                break;
            }
        }
        total = done;
    }
    Ok(())
}
