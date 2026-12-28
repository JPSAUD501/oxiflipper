// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want, over the ports. Whatever it took from the device is as it was when it ends, also when it is
//! dropped halfway.

use core::fmt::Write as _;
use core::future::poll_fn;
use core::ops::{Deref, DerefMut};
use core::pin::pin;
use core::task::{Context, Poll};

use oxiflipper_app::Tell;
use oxiflipper_design::{Text, Touch};
use oxiflipper_infrared::{Decoder, SILENCE};
use oxiflipper_ports::{
    Card, Clock, Ear, Emitter, Files, Folder, Heard as Hears, Listening, Sender, Stop, Unsent,
    bench::{Air, Bluetooth, Body, Cable, Coil, Inside, Look, Reader, Refused, Rgb, Sample, Says, Subghz, Wave, Wrong},
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse};
use oxiflipper_storage::File;
use oxiflipper_ui::{Permit, Work as _, card_code};

use crate::{
    Held, What, Work,
    body::TURNS,
    card,
    infrared::Hearing,
    tune::{self, Tune},
    work::{Bytes, Exchange, Found, Heard, Lamp, Melody, Strokes},
};

/// The parts of the device that this area uses. Each of them is only used while a work needs it.
pub struct Ports<'p> {
    pub clock: &'p dyn Clock,
    pub inside: &'p dyn Inside,
    pub body: &'p mut dyn Body,
    pub air: &'p mut dyn Air,
    pub coil: &'p mut dyn Coil,
    pub cable: &'p mut dyn Cable,
    pub reader: &'p mut dyn Reader,
    pub card: &'p dyn Card,
    /// The infrared receiver.
    pub ear: &'p mut dyn Ear,
    /// Pin 2, with the carrier of infrared.
    pub pin: &'p mut dyn Emitter,
}

/// How long the 50 bursts take, with the 49 pauses between them, in microseconds.
pub(crate) const BURSTS: u32 = 99 * BURST;
const BURST: u32 = 600;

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
        match &why {
            Refused::Wrong(Wrong { what, measured, expected }) => {
                self.inside.note(format_args!("test: {} is {measured:#04X}, and not {expected:#04X}", what.as_str()));
            }
            Refused::Busy(who) => self.inside.note(format_args!("test: in use by {:?}", who.as_str())),
            why => self.inside.note(format_args!("test: {why:?}")),
        }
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

/// Ends when it is done, when its time is over, or when it is stopped. What sends does nothing without a permit for that.
/// `later` gives what the work became, once each time: see `Changes::take` of the runner.
pub async fn run(
    work: &Work,
    later: &dyn Fn() -> Option<Work>,
    permit: Option<&Permit>,
    ports: Ports<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let (clock, effect) = (ports.clock, work.effect());
    let is_let = effect <= Effect::Listens || permit.is_some_and(|permit| permit.effect() >= effect);
    if !is_let {
        return Err(ProblemCode::Refused);
    }
    let most = if matches!(work.what, What::Card { .. }) { LONGEST_ANSWERS } else { LONGEST };
    let longest = match effect {
        Effect::Sends => Some(work.longest.unwrap_or(most).min(most)),
        _ => work.longest,
    };
    let time = Time { clock, ends_at: longest.map(|longest| clock.now().saturating_add(longest.into())) };
    let say = Say { inside: ports.inside, tell };
    let done = match (&work.what, permit) {
        (What::Send(wave), Some(given)) => return on_air(ports.air, wave, Some(given), &time, stop, &say).await,
        (What::Listen(wave), _) => return on_air(ports.air, wave, None, &time, stop, &say).await,
        (What::Hop { channel, power }, Some(given)) => {
            stop.race(|| hop(ports.air, *channel, *power, given, &time, &say)).await
        }
        (What::Bursts, Some(given)) => return burst(ports, given, stop, tell).await,
        (What::Field(field), Some(given)) => {
            let shine = async || {
                let mut coil = Until { port: ports.coil, rest: Coil::rest };
                say.check(coil.field(*field, given)).await?;
                let total = longest.unwrap_or(LONGEST);
                let mut done = 0;
                loop {
                    let next = time.goes_on_beside(1000, |cx| coil.poll_lost(cx)).await;
                    if !say.check(next).await? {
                        return Ok(());
                    }
                    done += 1000;
                    tell.progress(done, total);
                }
            };
            stop.race(shine).await
        }
        (What::Card { takes_over }, Some(given)) => {
            let cable = ports.cable;
            let look = cable.look();
            if look.user.is_some() && !takes_over {
                tell.fact(Found::Cable(look)).await;
                return Ok(());
            }
            stop.race(|| be_card(ports.reader, cable, given, &time, &say)).await
        }
        (What::Keys(strokes), _) => stop.race(|| write_down(*strokes, later, ports.inside, &time)).await,
        (what, _) => stop.race(|| look(what, ports, held, &time, &say)).await,
    };
    // Whoever stopped it knows that.
    done.unwrap_or(Ok(()))
}

/// Everything that needs no permit to send.
async fn look(
    what: &What,
    ports: Ports<'_>,
    held: &mut Held,
    time: &Time<'_>,
    say: &Say<'_, '_>,
) -> Result<(), ProblemCode> {
    let tell = say.tell;
    /// In milliseconds. What is on the display follows what happens.
    const SOON: u64 = 250;
    let inside = ports.inside;
    match what {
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
        What::Log { after, level } => {
            let mut after = *after;
            loop {
                let mut has_any = false;
                while let Some(line) = inside.log(after) {
                    after = line.number;
                    has_any |= line.level <= *level;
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
        What::Cable => loop {
            tell.fact(Found::Cable(ports.cable.look())).await;
            if !time.goes_on(SOON).await {
                return Ok(());
            }
        },
        What::Stack => {
            tell.fact(Found::Stack(inside.stack(), inside.connected())).await;
            Ok(())
        }
        What::Pictures => {
            while time.goes_on(1000).await {
                tell.fact(Found::Pictures(inside.pictures())).await;
            }
            Ok(())
        }
        What::Timings(number) => {
            let Some(timings) = held.timings(*number) else {
                tell.fact(Found::NotKept).await;
                return Ok(());
            };
            let mut piece = Text::default();
            for timing in timings {
                if piece.as_str().len() + 6 > PIECE {
                    tell.fact(Found::Timings(core::mem::take(&mut piece))).await;
                }
                // There is room for it, and for a space.
                let _ = write!(piece, "{timing} ");
            }
            tell.fact(Found::Timings(piece)).await;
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
        What::Signals => hear(ports.ear, inside, held, tell).await,
        What::Usb(plug) => {
            let mut cable = Until { port: ports.cable, rest: Cable::rest };
            say.check(cable.set(*plug)).await?;
            loop {
                tell.fact(Found::Cable(cable.look())).await;
                say.check(cable.check()).await?;
                if !time.goes_on(SOON).await {
                    return Ok(());
                }
            }
        }
        // Each has a way of its own, and most of them would send.
        What::Keys(_)
        | What::Listen(_)
        | What::Send(_)
        | What::Hop { .. }
        | What::Bursts
        | What::Field(_)
        | What::Card { .. } => Err(ProblemCode::Refused),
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

/// How many bytes of timings are told at once.
const PIECE: usize = 64;

/// A radio at its test, with a look at it so often, until all of it went out or the time is over.
async fn follow(air: &mut dyn Air, milliseconds: u64, time: &Time<'_>, say: &Say<'_, '_>) -> Result<(), ProblemCode> {
    loop {
        let next = time.goes_on_beside(milliseconds, |cx| air.poll_end(cx)).await;
        if next == Ok(false) {
            return Ok(());
        }
        say.fact(Found::Sample(air.sample())).await;
        if let Err(end) = next {
            return say.check(end).await;
        }
    }
}

/// Sends with a permit, and listens without one. However it ends, it says how many packets there were.
async fn on_air(
    air: &mut dyn Air,
    wave: &Wave,
    given: Option<&Permit>,
    time: &Time<'_>,
    stop: &Stop,
    say: &Say<'_, '_>,
) -> Result<(), ProblemCode> {
    let mut air = Until { port: air, rest: Air::rest };
    let done = stop.race(|| test(&mut *air, wave, given, time, say)).await;
    let is_carrier = matches!(
        wave,
        Wave::Subghz { says: Says::Carrier, .. } | Wave::Bluetooth { says: Bluetooth::Carrier { .. }, .. }
    );
    if !is_carrier && !matches!(done, Ok(Err(_))) {
        /// In milliseconds.
        const COUNTED_WITHIN: u64 = 500;
        let count = time.clock.within(COUNTED_WITHIN, || poll_fn(|cx| air.poll_count(cx))).await;
        if let Some(packets) = count {
            // A screen that stopped it only hears of the progress.
            say.tell.progress(packets, packets);
            say.fact(Found::Sample(Sample { packets: Some(packets), ..air.sample() })).await;
        }
    }
    done.unwrap_or(Ok(()))
}

async fn test(
    air: &mut dyn Air,
    wave: &Wave,
    given: Option<&Permit>,
    time: &Time<'_>,
    say: &Say<'_, '_>,
) -> Result<(), ProblemCode> {
    let tuned = match given {
        Some(given) => air.send(wave, given),
        None => air.listen(wave),
    };
    say.tuned(wave, tuned).await?;
    follow(air, 250, time, say).await
}

/// A carrier that is on another channel every two seconds, beginning with this one.
async fn hop(
    air: &mut dyn Air,
    channel: u8,
    power: u8,
    given: &Permit,
    time: &Time<'_>,
    say: &Say<'_, '_>,
) -> Result<(), ProblemCode> {
    let mut air = Until { port: air, rest: Air::rest };
    for channel in (0..40).cycle().skip(channel.into()) {
        let wave = Wave::Bluetooth { channel, says: Bluetooth::Carrier { power } };
        say.tuned(&wave, air.send(&wave, given)).await?;
        for _ in 0..8 {
            match time.goes_on_beside(250, |cx| air.poll_end(cx)).await {
                Ok(true) => say.fact(Found::Sample(air.sample())).await,
                Ok(false) => return Ok(()),
                Err(end) => return say.check(end).await,
            }
        }
    }
    Ok(())
}

async fn burst(ports: Ports<'_>, given: &Permit, stop: &Stop, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let carrier = Carrier { frequency: 38_000, duty: 330_000 };
    let levels = [Level::High, Level::Low].into_iter().cycle();
    let mut bursts = levels.take((BURSTS / BURST) as usize).map(|level| Pulse::new(level, BURST));
    let started = ports.inside.microseconds();
    match Sender::new(ports.pin, given, stop).play(carrier, &mut bursts).await {
        Ok(()) => {
            let took = ports.inside.microseconds().wrapping_sub(started);
            ports.inside.note(format_args!("infrared: the bursts took {took} us of {BURSTS}"));
            tell.fact(Found::Took(took)).await;
            Ok(())
        }
        Err(Unsent::Stopped) => Ok(()),
        Err(Unsent::Late) => Err(ProblemCode::Failed),
        Err(Unsent::Source(never)) => match never {},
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

async fn hear(
    ear: &mut dyn Ear,
    inside: &dyn Inside,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let mut listening = Listening::new(ear, SILENCE);
    let (mut decoder, mut hearing) = (Decoder::default(), Hearing::default());
    let mut pulses = [Pulse::low(0); 32];
    // The rest of a signal is not a signal, so nothing counts until it is over.
    let mut is_broken = false;
    loop {
        match listening.hear(&mut pulses).await {
            Hears::Pulses(_) | Hears::Lost if is_broken => {}
            Hears::Silence if is_broken => is_broken = false,
            Hears::Pulses(count) => {
                for pulse in &pulses[..count] {
                    hearing.hear(*pulse, held);
                    if let Some(found) = decoder.feed(*pulse) {
                        said(hearing.decoded(found, held), inside, held, tell).await;
                    }
                }
            }
            Hears::Silence => {
                if let Some(found) = decoder.silence() {
                    said(hearing.decoded(found, held), inside, held, tell).await;
                }
                if let Some(found) = hearing.silence(held) {
                    said(found, inside, held, tell).await;
                }
            }
            Hears::Lost => {
                is_broken = true;
                decoder.reset();
                hearing = Hearing::default();
                said(Found::Signal(0, Heard::Lost), inside, held, tell).await;
            }
        }
    }
}

/// Every signal is in the log as well, with all that is known of it.
async fn said(found: Found, inside: &dyn Inside, held: &Held, tell: &Tell<'_, Found>) {
    match &found {
        Found::Signal(_, Heard::Known(message)) => {
            let (name, address, command) = (message.protocol().name(), message.address(), message.command());
            inside.note(format_args!("infrared: {name} {address:02X} {command:02X}"));
        }
        Found::Signal(number, Heard::Unknown { count, mark }) => {
            inside.note(format_args!("infrared: {count} timings {mark:04X}"));
            let mut line = Text::<80>::default();
            for timing in held.timings(*number).into_iter().flatten() {
                if line.as_str().len() + 6 > 80 {
                    inside.note(format_args!("{}", core::mem::take(&mut line).as_str()));
                }
                let _ = write!(line, "{timing} ");
            }
            inside.note(format_args!("{}", line.as_str()));
        }
        Found::Signal(_, Heard::TooLong) => {
            inside.note(format_args!("infrared: more than {} timings", oxiflipper_infrared::Raw::MOST));
        }
        Found::Signal(_, Heard::Lost) => inside.note(format_args!("infrared: one was lost")),
        _ => {}
    }
    tell.fact(found).await;
}

async fn be_card(
    reader: &mut dyn Reader,
    cable: &dyn Cable,
    given: &Permit,
    time: &Time<'_>,
    say: &Say<'_, '_>,
) -> Result<(), ProblemCode> {
    let tell = say.tell;
    let mut reader = Until { port: reader, rest: Reader::rest };
    say.check(reader.insert(card::ANSWER_TO_RESET, given)).await?;
    let (mut command, mut answer) = ([0; card::COMMAND], [0; card::ANSWER]);
    let mut seen: Option<Look> = None;
    loop {
        let look = cable.look();
        if seen.as_ref() != Some(&look) {
            seen = Some(look.clone());
            tell.fact(Found::Cable(look)).await;
        }
        let next = time.clock.within(250, || poll_fn(|cx| reader.poll_command(cx, &mut command))).await;
        if let Some(length) = next {
            let command = &command[..length.min(card::COMMAND)];
            let count = card::answer(command, length, &mut answer);
            reader.answer(&answer[..count]);
            let (data, status) = answer[..count].split_at(count - 2);
            let status = [status[0], status[1]];
            let exchange = Exchange { command: Bytes::of(command, length), data: Bytes::of(data, data.len()), status };
            tell.fact(Found::Exchange(exchange)).await;
        }
        if time.ends_at.is_some_and(|end| end <= time.clock.now()) {
            return Ok(());
        }
    }
}
