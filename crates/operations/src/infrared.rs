// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::task::{Context, Poll};

use oxiflipper_app::{Needs, Tell};
use oxiflipper_area_infrared::{
    Found as Its, Given, HearAs, Heard, Held, How, Lengths, Light, Out, Piece, Ports, What, Work, run_commands,
    run_file_commands, run_universal_commands,
};
use oxiflipper_design::{Line, is_same_name};
use oxiflipper_device::infrared::{
    Decoded, Infrared, InfraredCommands, Message, NoRemote, NotDecoded, Protocol, Run, Signal, Which,
};
use oxiflipper_infrared as protocols;
use oxiflipper_ports::{self as ports, Card, Clock, Ear, Emitter, Files, Pins, Power, Sender, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_signal::{Carrier, Pulse};
use oxiflipper_ui::Ending;

use crate::{
    Calls, Takes, keep,
    station::{self, Came},
};

/// Where the remotes for many devices are.
const PACKS: &str = "/ext/infrared/assets/";

type Station<'s> = station::Station<'s, Work, Its>;

/// What a job of these commands gets from the device.
pub struct InfraredDrivers<'d> {
    pub card: &'d dyn Card,
    /// None for commands that only read files.
    pub light: Option<InfraredLight<'d>>,
    pub pins: &'d mut dyn Pins,
    pub clock: &'d dyn Clock,
}

/// The receiver, and what goes out.
pub struct InfraredLight<'d> {
    pub ear: &'d mut dyn Ear,
    pub emitter: &'d mut dyn Emitter,
    /// The emitter looks at it each time that it starts.
    pub light: &'d Cell<Light>,
    pub power: &'d mut dyn Power,
}

/// What a command that listens to nothing has.
struct Deaf;

impl Ear for Deaf {
    fn listen(&mut self, _: u32) {}

    fn poll_hear(&mut self, _: &mut Context<'_>, _: &mut [Pulse]) -> Poll<ports::Heard> {
        Poll::Pending
    }

    fn rest(&mut self) {}
}

/// The commands of infrared that hear a signal or send one that was typed, for as long as this is there. Without drivers
/// they only read a line.
pub async fn serve_infrared(calls: &Calls, drivers: Option<InfraredDrivers<'_>>) -> ! {
    serve(calls, drivers, async |work, ports, held, stop, tell| run_commands(work, ports, held, stop, tell).await).await
}

/// The same for the one that goes through the remotes for many devices. With all of it in one part, there is no room.
pub async fn serve_infrared_universal(calls: &Calls, drivers: Option<InfraredDrivers<'_>>) -> ! {
    serve(calls, drivers, async |work, ports, held, stop, tell| {
        run_universal_commands(work, ports, held, stop, tell).await
    })
    .await
}

/// The same for the one that says what the signals of a file are.
pub async fn serve_infrared_files(calls: &Calls, drivers: Option<InfraredDrivers<'_>>) -> ! {
    serve(calls, drivers, async |work, ports, held, stop, tell| run_file_commands(work, ports, held, stop, tell).await)
        .await
}

async fn serve(
    calls: &Calls,
    mut drivers: Option<InfraredDrivers<'_>>,
    works: impl AsyncFn(&Work, Ports<'_>, &mut Held, &Stop, &Tell<'_, Its>) -> Ending,
) -> ! {
    let mut held = Held::default();
    let station = Station::new(&calls.turns);
    let does = async |doing: &station::Doing<'_, Work, Its>| {
        let Some(InfraredDrivers { card, light, pins, clock }) = &mut drivers else { return };
        let (files, pins, clock) = (Files::new(*card), &mut **pins, *clock);
        let mut deaf = Deaf;
        let (ear, out) = match light {
            Some(InfraredLight { ear, emitter, light, power }) => {
                let out = doing.permit().map(|permit| Out {
                    sender: Sender::new(&mut **emitter, permit, doing.stop()),
                    light,
                    power: &mut **power,
                    permit,
                });
                (&mut **ear, out)
            }
            None => (&mut deaf as &mut dyn Ear, None),
        };
        let ports = Ports { files, ear: Some(ear), out, pins, clock };
        let (stop, tell) = (doing.stop(), &doing.tell());
        doing.go(clock, || works(&doing.work, ports, &mut held, stop, tell)).await;
    };
    station.serve(calls, InfraredCommands::new(InfraredDoor::new(&station)), does).await
}

/// Infrared, as the commands ask for it.
struct InfraredDoor<'s> {
    station: &'s Station<'s>,
    /// Those that a command adds one by one.
    lengths: Lengths<500>,
    /// Of the signal that is shown now.
    piece: Option<Piece>,
    shown: u16,
    /// Which one of a list comes next, while its job goes on.
    next: usize,
    /// The number of the last signal of a remote that began to go out, from 1.
    sent: Cell<u32>,
    /// How many signals there are to send with one name.
    count: u32,
}

impl<'s> InfraredDoor<'s> {
    const fn new(station: &'s Station<'s>) -> Self {
        Self { station, lengths: Lengths::EMPTY, piece: None, shown: 0, next: 0, sent: Cell::new(0), count: 0 }
    }

    /// The next thing that the job found. At its end there is how it ended.
    async fn found(&self) -> Result<Its, Ending> {
        loop {
            match self.station.news().await {
                Came::Fact(found) => return Ok(found),
                Came::Over(ending) => return Err(ending),
                Came::Progress(_) => {}
            }
        }
    }

    /// How the job ended, once it did.
    async fn end(&self) -> Ending {
        loop {
            if let Err(ending) = self.found().await {
                return ending;
            }
        }
    }

    /// Goes on with a list where it is, or begins it again.
    async fn list(&mut self, number: usize, work: impl FnOnce() -> Work) {
        if !self.station.goes_on() || self.next != number {
            self.station.finish().await;
            self.next = 0;
            self.station.start(work());
        }
    }

    async fn group(&mut self) -> Result<Option<(Line, u32)>, NoRemote> {
        loop {
            match self.found().await {
                Ok(Its::Group { name, count }) => return Ok(Some((name, count))),
                Ok(_) => {}
                Err(Ending::Failed(_)) => return Err(NoRemote),
                Err(_) => return Ok(None),
            }
        }
    }

    fn give_out(&mut self, what: What) {
        (self.next, self.sent) = (0, Cell::new(0));
        let from = self.station.settings().infrared;
        self.station.start(Work::Send { what, how: How::Times(1), from });
    }

    fn say(message: protocols::Message, is_repeat: bool) -> Message {
        let protocol = protocols::Protocol::ALL.iter().position(|protocol| *protocol == message.protocol());
        Message {
            protocol: protocol.unwrap_or_default(),
            address: message.address(),
            command: message.command(),
            is_repeat,
        }
    }
}

/// Whole, or not at all: a path that is cut is another file.
fn path(remote: &str) -> Option<Line> {
    let is_name = !remote.contains('/') && PACKS.len() + remote.len() + ".ir".len() < 256;
    is_name.then(|| Line::from_format(format_args!("{PACKS}{remote}.ir")))
}

impl Infrared for InfraredDoor<'_> {
    fn is_busy(&self) -> bool {
        // Whoever has it is named once the command begins.
        false
    }

    fn protocol(&self, number: usize) -> Option<Protocol> {
        let protocol = protocols::Protocol::ALL.get(number)?;
        Some(Protocol {
            name: protocol.name(),
            address: protocol.address_bits() as u8,
            command: protocol.command_bits() as u8,
        })
    }

    fn listen(&mut self, decodes: bool) {
        self.piece = None;
        self.station.start(Work::Follow { hear_as: if decodes { HearAs::Automatic } else { HearAs::Raw } });
    }

    fn heard(&mut self) -> Option<Signal> {
        loop {
            match self.station.look()? {
                Came::Fact(Its::Heard(Heard::Known(message))) => {
                    return Some(Signal::Message(Self::say(message, false)));
                }
                Came::Fact(Its::Again(message)) => {
                    return Some(Signal::Message(Self::say(message, true)));
                }
                Came::Fact(Its::Lengths(piece)) if piece.at == 0 => {
                    (self.piece, self.shown) = (Some(piece), 0);
                    return Some(Signal::Raw(piece.all.into()));
                }
                Came::Over(ending) => self.station.failed(ending),
                Came::Fact(_) | Came::Progress(_) => {}
            }
        }
    }

    async fn pulse(&mut self) -> Option<u32> {
        loop {
            let piece = self.piece?;
            if let Some(length) = piece.lengths().get(usize::from(self.shown - piece.at)) {
                self.shown += 1;
                return Some(*length);
            }
            self.piece = None;
            while self.piece.is_none() && self.shown < piece.all {
                if let Its::Lengths(next) = self.found().await.ok()? {
                    self.piece = Some(next);
                }
            }
        }
    }

    fn clear(&mut self) {
        self.lengths = Lengths::EMPTY;
    }

    fn add(&mut self, pulse: u32) -> bool {
        self.lengths.add(pulse)
    }

    fn send_raw(&mut self, frequency: u32, duty: u8) {
        let carrier = Carrier { frequency, duty: u32::from(duty) * 10_000 };
        let lengths = core::mem::replace(&mut self.lengths, Lengths::EMPTY);
        self.give_out(What::Typed(carrier, lengths));
    }

    fn send(&mut self, message: Message) {
        let Message { protocol, address, command, .. } = message;
        let protocol = protocols::Protocol::ALL.get(protocol);
        match protocol.and_then(|protocol| protocols::Message::new(*protocol, address, command)) {
            Some(message) => self.give_out(What::Given(Given::Message(message))),
            None => self.station.failed(Ending::Failed(ProblemCode::Unsupported)),
        }
    }

    fn is_sending(&self) -> bool {
        loop {
            match self.station.look() {
                Some(Came::Progress(progress)) => self.sent.set(progress.done),
                Some(Came::Over(ending)) => self.station.failed(ending),
                Some(Came::Fact(_)) => {}
                // One of many is over when the next one begins.
                None => return self.station.goes_on() && self.sent.get() <= self.next as u32,
            }
        }
    }

    fn stop(&mut self) {
        self.station.stop();
    }

    async fn remote(&mut self, number: usize, into: &mut [u8]) -> Option<usize> {
        self.list(number, || Work::Packs).await;
        while let Ok(found) = self.found().await {
            if let Its::Remote(name) = found {
                self.next += 1;
                if self.next > number {
                    return Some(keep(name.as_str(), into));
                }
            }
        }
        None
    }

    async fn signal(&mut self, remote: &str, number: usize, into: &mut [u8]) -> Result<Option<usize>, NoRemote> {
        let path = path(remote).ok_or(NoRemote)?;
        self.list(number, || Work::Library { path }).await;
        while let Some((name, _)) = self.group().await? {
            self.next += 1;
            if self.next > number {
                return Ok(Some(keep(name.as_str(), into)));
            }
        }
        Ok(None)
    }

    async fn count(&mut self, remote: &str, signal: &str) -> Result<u32, NoRemote> {
        self.station.finish().await;
        self.count = 0;
        self.station.start(Work::Library { path: path(remote).ok_or(NoRemote)? });
        while let Some((name, count)) = self.group().await? {
            if is_same_name(name.as_str(), signal) {
                self.count = count;
                break;
            }
        }
        self.station.finish().await;
        Ok(self.count)
    }

    async fn send_one(&mut self, remote: &str, signal: &str, number: u32) {
        self.next = number as usize + 1;
        // One job sends all of them, one after the other, as when a person tries them on the screen.
        if number == 0
            && let (Some(path), Some(name)) = (path(remote), Line::whole(signal))
        {
            self.sent.set(0);
            let from = self.station.settings().infrared;
            self.station.start(Work::Try { path, name, number: 1, to: Some(self.count), from });
        }
    }

    async fn decode(&mut self, from: &str, to: Option<&str>) -> Result<(), NotDecoded> {
        self.station.finish().await;
        let from = Line::whole(from).ok_or(NotDecoded::NoFile)?;
        let to = to.map(|to| Line::whole(to).ok_or(NotDecoded::NotWritten)).transpose()?;
        self.station.start(Work::Decode { from, to });
        let mut is_open = false;
        loop {
            match self.found().await {
                Ok(Its::Opened) => is_open = true,
                Ok(Its::Ready) => return Ok(()),
                Ok(_) => {}
                Err(ending) if is_open => {
                    // The path that is not there is said with the file.
                    if ending != Ending::Failed(ProblemCode::NotFound) {
                        self.station.failed(ending);
                    }
                    return Err(NotDecoded::NotWritten);
                }
                Err(Ending::Failed(ProblemCode::Unsupported | ProblemCode::Damaged)) => {
                    return Err(NotDecoded::BadHead);
                }
                Err(_) => return Err(NotDecoded::NoFile),
            }
        }
    }

    async fn decoded(&mut self, into: &mut [u8]) -> Decoded {
        loop {
            return match self.found().await {
                Ok(Its::Recording { name, lengths }) => {
                    Decoded::Raw { name: keep(name.as_str(), into), pulses: lengths.into() }
                }
                Ok(Its::Heard(Heard::Known(message))) => Decoded::Message(Self::say(message, false)),
                Ok(Its::Again(message)) => Decoded::Message(Self::say(message, true)),
                Ok(Its::Known) => Decoded::Known,
                Ok(Its::Broken { name, number }) => {
                    let which = Which { name: keep(name.as_str(), into), number };
                    match self.end().await {
                        Ending::Failed(ProblemCode::Damaged | ProblemCode::Unsupported) => {}
                        // What came before it did not go on the card either.
                        ending => self.station.failed(ending),
                    }
                    Decoded::Invalid(which)
                }
                Ok(Its::Unsaved { name, number }) => {
                    let which = Which { name: keep(name.as_str(), into), number };
                    let ending = self.end().await;
                    self.station.failed(ending);
                    Decoded::NotSaved(which)
                }
                Ok(_) => continue,
                Err(ending @ Ending::Failed(_)) => {
                    self.station.failed(ending);
                    Decoded::Cut
                }
                Err(_) => Decoded::End,
            };
        }
    }
}

impl<I: Infrared> Takes for InfraredCommands<I> {
    fn needs(run: &Run) -> Option<Needs> {
        match run {
            Run::Usage { .. } | Run::Signals { .. } | Run::Decode { .. } => None,
            Run::Listen { .. } | Run::Send { .. } | Run::Universal { .. } => Some(Needs::INFRARED),
        }
    }
}
