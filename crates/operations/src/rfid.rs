// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::{Needs, Tell};
use oxiflipper_area_rfid::{
    Found as Its, Listen, Ports, What, Work, work_act_commands, work_commands, work_raw_commands, work_write_commands,
};
use oxiflipper_design::{Line, Text};
use oxiflipper_device::rfid::{
    LONGEST_TAG, NotRaw, Pulse, RawHead, Rfid, RfidCommands, Run, Tag, TagKind, Trouble, Wave, Written,
};
use oxiflipper_ports::{Card as Storage, Clock, Coil, Files, Random, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_rfid::{Card, Demodulation, Facts, Protocol};
use oxiflipper_tags::Copied;
use oxiflipper_ui::Ending;

use crate::{
    Calls, Paper, Takes, ended,
    station::{self, Came},
};

type Station<'s> = station::Station<'s, Work, Its>;

/// What a job of these commands gets from the device.
pub struct RfidDrivers<'d> {
    pub card: &'d dyn Storage,
    pub coil: &'d mut dyn Coil,
    pub random: &'d dyn Random,
    pub clock: &'d dyn Clock,
}

/// The command that reads a tag of 125 kHz, for as long as this is there. Without drivers it only reads a line.
pub async fn serve_rfid(calls: &Calls, drivers: Option<RfidDrivers<'_>>) -> ! {
    serve(calls, drivers, async |work, ports, stop, tell| work_commands(work, ports, stop, tell).await).await
}

/// The same for the one that writes a tag. With all of the commands in one part, there is no room for it.
pub async fn serve_rfid_writes(calls: &Calls, drivers: Option<RfidDrivers<'_>>) -> ! {
    serve(calls, drivers, async |work, ports, stop, tell| work_write_commands(work, ports, stop, tell).await).await
}

/// The same for the one that acts as a tag.
pub async fn serve_rfid_acts(calls: &Calls, drivers: Option<RfidDrivers<'_>>) -> ! {
    serve(calls, drivers, async |work, ports, stop, tell| work_act_commands(work, ports, stop, tell).await).await
}

/// The same for those with the pulses of a tag.
pub async fn serve_rfid_raw(calls: &Calls, drivers: Option<RfidDrivers<'_>>) -> ! {
    serve(calls, drivers, async |work, ports, stop, tell| work_raw_commands(work, ports, stop, tell).await).await
}

async fn serve(
    calls: &Calls,
    mut drivers: Option<RfidDrivers<'_>>,
    works: impl AsyncFn(&Work, Ports<'_>, &Stop, &Tell<'_, Its>) -> Result<(), ProblemCode>,
) -> ! {
    let station = Station::new(&calls.turns);
    let does = async |doing: &station::Doing<'_, Work, Its>| {
        let Some(RfidDrivers { card, coil, random, clock }) = &mut drivers else { return };
        let (files, clock) = (Files::new(*card), *clock);
        let ports = Ports { files, coil: &mut **coil, clock, random: *random, permit: doing.permit() };
        let (stop, tell) = (doing.stop(), &doing.tell());
        doing.go(clock, || async { ended(works(&doing.work, ports, stop, tell).await) }).await;
    };
    station.serve(calls, RfidCommands::new(RfidDoor::new(&station)), does).await
}

/// The coil for tags of 125 kHz, as the commands ask for it.
struct RfidDoor<'s> {
    station: &'s Station<'s>,
    /// The one that was heard, or that is written.
    card: Option<Card>,
    /// Of an animal, from the list on the SD card. None before anybody looked.
    country: Option<Text<32>>,
    /// What was on the back when the last write began.
    had: Option<Card>,
    /// Whether the next blank gets the card too.
    goes_on: bool,
    /// It is said once that a blank does not take it, and then it is tried again and again.
    was_refused: bool,
    trouble: Option<Trouble>,
}

impl<'s> RfidDoor<'s> {
    const fn new(station: &'s Station<'s>) -> Self {
        Self { station, card: None, country: None, had: None, goes_on: false, was_refused: false, trouble: None }
    }

    async fn news(&self) -> Result<Its, Ending> {
        loop {
            match self.station.news().await {
                Came::Fact(found) => return Ok(found),
                Came::Over(ending) => return Err(ending),
                Came::Progress(_) => {}
            }
        }
    }

    /// The command is what the person said, so whatever is on the back is the one that gets the card, as it was seen.
    fn copy(&mut self) {
        if let Some(card) = self.card {
            self.goes_on = true;
            self.station.start(Work::Copy { card, there: self.had, old: None, new: None, path: None, from: None });
        }
    }
}

fn country_of(card: &Card) -> Option<u16> {
    if let Facts::FdxB(chip) = card.facts() { Some(chip.country) } else { None }
}

fn tag_of(card: &Card) -> Tag {
    let mut tag = Tag { kind: card.protocol() as usize, bytes: [0; LONGEST_TAG] };
    for (place, byte) in tag.bytes.iter_mut().zip(card.data()) {
        *place = *byte;
    }
    tag
}

fn card_of(tag: &Tag) -> Option<Card> {
    let protocol = *Protocol::ALL.get(tag.kind)?;
    Card::new(protocol, tag.bytes.get(..protocol.size())?)
}

impl Rfid for RfidDoor<'_> {
    fn kind(&self, number: usize) -> Option<TagKind> {
        Protocol::ALL.get(number).map(|protocol| TagKind { name: protocol.name(), size: protocol.size() })
    }

    fn describe(&self, tag: &Tag, into: &mut [u8]) -> usize {
        let mut to = Paper::new(into);
        if let Some(card) = card_of(tag) {
            let country = self.country.as_ref().map(Text::as_str);
            // What does not fit is left out.
            let _ = card.print(self.station.settings().is_metric, country, &mut to);
        }
        to.len()
    }

    fn read(&mut self, wave: Wave) {
        (self.card, self.country) = (None, None);
        let way = match wave {
            Wave::Any => Listen::Turns,
            Wave::Ask => Listen::Only(Demodulation::Ask),
            Wave::Psk => Listen::Only(Demodulation::Psk),
        };
        self.station.start(Work::Listen { way });
    }

    fn found(&mut self) -> Option<Tag> {
        loop {
            match self.station.look()? {
                Came::Fact(Its::Card { card, .. }) => self.card = Some(card),
                Came::Fact(Its::Country(name)) => self.country = Some(name),
                Came::Fact(_) | Came::Progress(_) => {}
                Came::Over(ending) => {
                    let Some(card) = self.card else {
                        self.station.failed(ending);
                        return None;
                    };
                    match country_of(&card) {
                        Some(code) if self.country.is_none() => {
                            self.country = Some(Text::of("Unknown"));
                            self.station.start(Work::Country { code });
                        }
                        _ => return Some(tag_of(&card)),
                    }
                }
            }
        }
    }

    fn write(&mut self, tag: &Tag) {
        (self.card, self.had, self.was_refused) = (card_of(tag), None, false);
        self.copy();
    }

    fn written(&mut self) -> Option<Written> {
        loop {
            match self.station.look()? {
                Came::Fact(Its::Had(card)) => self.had = card,
                Came::Fact(Its::Copied(copied)) => match copied {
                    Copied::Done { .. } | Copied::WriteDown { .. } | Copied::Same => {
                        self.goes_on = false;
                        return Some(Written::Done);
                    }
                    Copied::Never => {
                        self.goes_on = false;
                        return Some(Written::NoBlank);
                    }
                    Copied::NoChange | Copied::Locked => {
                        if !core::mem::replace(&mut self.was_refused, true) {
                            return Some(Written::Refused);
                        }
                    }
                    Copied::NoneThere => {}
                },
                Came::Fact(_) | Came::Progress(_) => {}
                Came::Over(Ending::Done) if self.goes_on => self.copy(),
                Came::Over(ending) => self.station.failed(ending),
            }
        }
    }

    fn emulate(&mut self, tag: &Tag) {
        if let Some(card) = card_of(tag) {
            self.station.start(Work::Use { what: What::Card(card), seconds: 0 });
        }
    }

    async fn read_raw(&mut self, wave: Wave, path: &str) {
        self.trouble = None;
        let way = if wave == Wave::Psk { Demodulation::Psk } else { Demodulation::Ask };
        match Line::whole(path) {
            Some(path) => self.station.start(Work::Follow { way, path }),
            None => self.station.failed(Ending::Failed(ProblemCode::NotFound)),
        }
    }

    async fn emulate_raw(&mut self, path: &str) -> bool {
        self.trouble = None;
        let Some(path) = Line::whole(path) else { return false };
        self.station.start(Work::Send { path, seconds: 0 });
        loop {
            match self.news().await {
                Ok(Its::Opened(_)) => return true,
                Ok(_) => {}
                Err(Ending::Failed(ProblemCode::Unsupported | ProblemCode::Damaged)) => {
                    self.trouble = Some(Trouble::BadFile);
                    return true;
                }
                Err(_) => return false,
            }
        }
    }

    fn trouble(&mut self) -> Option<Trouble> {
        if self.trouble.is_some() {
            return self.trouble.take();
        }
        loop {
            match self.station.look()? {
                Came::Fact(Its::Skips) => return Some(Trouble::Missed),
                Came::Fact(_) | Came::Progress(_) => {}
                Came::Over(ending) => self.station.failed(ending),
            }
        }
    }

    async fn analyze(&mut self, path: &str) -> Result<RawHead, NotRaw> {
        self.station.finish().await;
        self.country = None;
        self.station.start(Work::Waves { path: Line::whole(path).ok_or(NotRaw::NoFile)? });
        loop {
            match self.news().await {
                Ok(Its::Opened(field)) => {
                    let millionths = u64::from(field.frequency) * 1_000_000;
                    return Ok(RawHead { frequency: millionths, duty: field.duty.into() });
                }
                Ok(_) => {}
                Err(Ending::Failed(ProblemCode::Unsupported | ProblemCode::Damaged)) => return Err(NotRaw::BadHead),
                Err(_) => return Err(NotRaw::NoFile),
            }
        }
    }

    async fn pulse(&mut self) -> Pulse {
        loop {
            match self.news().await {
                Ok(Its::Wave { wave, card }) => {
                    if let Some(code) = card.as_ref().and_then(country_of) {
                        self.station.finish().await;
                        self.station.start(Work::Country { code });
                        while let Ok(found) = self.news().await {
                            if let Its::Country(name) = found {
                                self.country = Some(name);
                            }
                        }
                    }
                    return Pulse::Pair { on: wave.high, whole: wave.period, tag: card.as_ref().map(tag_of) };
                }
                Ok(_) => {}
                Err(Ending::Failed(_)) => return Pulse::Bad,
                Err(_) => return Pulse::End,
            }
        }
    }

    async fn stop(&mut self) {
        self.station.finish().await;
    }
}

impl<R: Rfid> Takes for RfidCommands<R> {
    fn needs(run: &Run) -> Option<Needs> {
        match run {
            Run::Kinds { .. } | Run::WrongSize(_) | Run::Analyze { .. } => None,
            Run::Read { .. } | Run::Write { .. } | Run::Emulate { .. } | Run::Raw { .. } => Some(Needs::RFID),
        }
    }
}
