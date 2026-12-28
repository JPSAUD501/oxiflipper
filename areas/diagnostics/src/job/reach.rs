// SPDX-License-Identifier: GPL-3.0-only

//! The works of the second part: what the radios, the fields, infrared and the cable do.

use core::fmt::Write as _;
use core::future::poll_fn;

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_infrared::{Decoder, SILENCE};
use oxiflipper_ports::{
    Clock, Ear, Emitter, Heard as Hears, Listening, Sender, Stop, Unsent,
    bench::{Air, Bluetooth, Cable, Coil, Inside, Look, Reader, Sample, Says, Wave},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse};
use oxiflipper_ui::Permit;

use super::{LONGEST, Say, Time, Until};
use crate::{
    Held, What, Work, card,
    infrared::Hearing,
    work::{Bytes, Exchange, Found, Heard},
};

/// The parts of the device that [`run_reach`] uses. Each of them is only used while a work needs it.
pub struct ReachPorts<'p> {
    pub clock: &'p dyn Clock,
    pub inside: &'p dyn Inside,
    pub air: &'p mut dyn Air,
    pub coil: &'p mut dyn Coil,
    pub cable: &'p mut dyn Cable,
    pub reader: &'p mut dyn Reader,
    /// The infrared receiver.
    pub ear: &'p mut dyn Ear,
    /// Pin 2, with the carrier of infrared.
    pub pin: &'p mut dyn Emitter,
}

/// How long the 50 bursts take, with the 49 pauses between them, in microseconds.
pub(crate) const BURSTS: u32 = 99 * BURST;
const BURST: u32 = 600;

/// In milliseconds. What is on the display follows what happens.
const SOON: u64 = 250;

/// How many bytes of timings are told at once.
const PIECE: usize = 64;

/// Does what a screen of this part wants, as [`super::run`] does for the first.
pub async fn run_reach(
    work: &Work,
    permit: Option<&Permit>,
    ports: ReachPorts<'_>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let time = Time::of(work, permit, ports.clock)?;
    let given = permit.ok_or(ProblemCode::Refused);
    let say = Say { inside: ports.inside, tell };
    match &work.what {
        What::Send(wave) => on_air(ports.air, wave, Some(given?), &time, stop, &say).await,
        What::Listen(wave) => on_air(ports.air, wave, None, &time, stop, &say).await,
        What::Bursts => burst(ports, given?, stop, tell).await,
        // Whoever stopped it knows that.
        what => stop.race(|| reach(what, given, ports, held, &time, &say)).await.unwrap_or(Ok(())),
    }
}

async fn reach(
    what: &What,
    given: Result<&Permit, ProblemCode>,
    ports: ReachPorts<'_>,
    held: &mut Held,
    time: &Time<'_>,
    say: &Say<'_, '_>,
) -> Result<(), ProblemCode> {
    let Say { inside, tell } = *say;
    match what {
        What::Hop { channel, power } => hop(ports.air, *channel, *power, given?, time, say).await,
        What::Field(field) => {
            let mut coil = Until { port: ports.coil, rest: Coil::rest };
            say.check(coil.field(*field, given?)).await?;
            let total = time.longest.unwrap_or(LONGEST);
            let mut done = 0;
            loop {
                let next = time.goes_on_beside(1000, |cx| coil.poll_lost(cx)).await;
                if !say.check(next).await? {
                    return Ok(());
                }
                done += 1000;
                tell.progress(done, total);
            }
        }
        What::Card { takes_over } => {
            let cable = ports.cable;
            let look = cable.look();
            if look.user.is_some() && !takes_over {
                tell.fact(Found::Cable(look)).await;
                return Ok(());
            }
            be_card(ports.reader, cable, given?, time, say).await
        }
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
        What::Signals => hear(ports.ear, inside, held, tell).await,
        What::Usb(plug) => {
            let mut cable = Until { port: ports.cable, rest: Cable::rest };
            if let Err(refused) = cable.set(*plug) {
                tell.fact(Found::Cable(cable.look())).await;
                say.check(Err(refused)).await?;
            }
            loop {
                tell.fact(Found::Cable(cable.look())).await;
                say.check(cable.check()).await?;
                if !time.goes_on(SOON).await {
                    return Ok(());
                }
            }
        }
        // Each has a way of its own to stop.
        What::Send(_) | What::Listen(_) | What::Bursts => Err(ProblemCode::Refused),
        // These are of the other part.
        What::Memory
        | What::Tasks
        | What::Health
        | What::Log { .. }
        | What::LogPins
        | What::Power
        | What::Registers => Err(ProblemCode::Unsupported),
        What::Keys(_) | What::Lamp(_) | What::Shake | What::Play { .. } | What::Panel(_) | What::Pictures => {
            Err(ProblemCode::Unsupported)
        }
    }
}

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

async fn burst(ports: ReachPorts<'_>, given: &Permit, stop: &Stop, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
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
