// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;

use oxiflipper_calls::{KeyUse, REQUEST, Request, RfidUse, TRAIN, Use, WireAnswer, WireUse, put_refusal};
use oxiflipper_design::Line;
use oxiflipper_kit::{Ban, KeyRole, Nature, PULSES, Part, Refusal, Right, Rights, Trouble, signal::Pulse};

use crate::{
    cage::Cage,
    files::Files,
    guest::{End, Quit, Wants, asked, called, copy, with_desk},
};

/// The radios, the readers and the pins that an app may have, as it knows them from [`oxiflipper_kit::Hardware`]. What it
/// may do with them was looked at before: its rights, and that a key began what sends. What it says itself was not: how
/// long, how fast, on which pin.
///
/// Whoever has the drivers also knows what the person does, so Back, the panel and the lock end a use here, as
/// [`Nature`] says, and [`Ban::Locked`] and [`Refusal::InUse`] come from here. When the app is over, so is all that it
/// did.
///
/// A file is where [`Files::place`] says that it is: a whole path from the root of the card.
pub trait Drivers {
    fn stop(&mut self, _part: Part) -> impl Future<Output = ()> {
        async {}
    }

    /// See [`Hardware::keep_sending`](oxiflipper_kit::Hardware::keep_sending).
    fn keep_sending(&mut self, _part: Part) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// Whether that still holds, so that the next signal takes no key.
    fn keeps_sending(&self, _part: Part) -> bool {
        false
    }

    /// `pulses` are those that the use says will come, and none for the others.
    fn rfid(&mut self, _work: RfidUse<'_>, _pulses: &mut impl Train) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    fn contact_key(&mut self, _work: KeyUse<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// `read` is as long as a [`WireUse::Talk`] wants to read, and empty for the others.
    fn one_wire(&mut self, _work: WireUse<'_>, _read: &mut [u8]) -> impl Future<Output = Result<WireAnswer, Refusal>> {
        async { Err(Refusal::NotPossible) }
    }
}

/// None of it is possible.
#[derive(Clone, Copy, Default, Debug)]
pub struct NoDrivers;

impl Drivers for NoDrivers {}

/// Pulses come from the app, some at a time.
pub trait Train {
    /// None when that was all. None before all of them were there is that the app is over: then nothing may go out.
    fn next(&mut self) -> impl Future<Output = Option<&[Pulse]>>;
}

/// The rights that the app names, and those of them that the person gave.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Permit {
    pub named: Rights,
    pub given: Rights,
}

/// What the key does on the picture that the app is just told of. Without a key it does nothing.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Press {
    pub sends: bool,
    pub commits: bool,
}

impl Permit {
    /// As the bench of `stage` has it, where the tests of the apps are.
    fn check(self, work: &Use<'_>, hardware: &impl Drivers, press: impl FnOnce() -> Press) -> Result<(), Refusal> {
        let (part, nature) = match work {
            // What nobody began can be stopped too.
            Use::Stop(_) => return Ok(()),
            Use::KeepSending(part) => (*part, Nature::Sends),
            Use::Rfid(work) => (Part::Rfid, of_rfid(work)),
            Use::ContactKey(KeyUse::Read | KeyUse::Save(_)) => (Part::ContactKey, Nature::Listens),
            Use::ContactKey(KeyUse::Be(_) | KeyUse::Write(_)) => (Part::ContactKey, Nature::Sends),
            Use::OneWire(WireUse::Be { .. }) => (Part::OneWire, Nature::Serves),
            Use::OneWire(_) => (Part::OneWire, Nature::Listens),
        };
        let right = match part {
            Part::Infrared | Part::SubGhz => Right::Radio,
            Part::Nfc | Part::Rfid | Part::ContactKey => Right::Card,
            Part::OneWire => Right::Pins,
            Part::Usb
            | Part::Bluetooth
            | Part::Pins
            | Part::I2c
            | Part::Spi
            | Part::Serial
            | Part::Power
            | Part::Terminal => return Err(Refusal::NotPossible),
        };
        // To send with a radio or to be a card, what counts is the key.
        if !self.named.has(right) || !(self.given.has(right) || nature == Nature::Sends) {
            return Err(Refusal::NotAllowed(Ban::Right(right)));
        }
        if !nature.needs_key() {
            return Ok(());
        }
        let is_lock = matches!(work, Use::Rfid(RfidUse::LockBlock { .. }));
        let is_let = if is_lock {
            let press = press();
            press.sends && press.commits
        } else {
            nature == Nature::Sends && hardware.keeps_sending(part) || press().sends
        };
        if is_let { Ok(()) } else { Err(Refusal::NotAllowed(Ban::Key)) }
    }
}

const fn of_rfid(work: &RfidUse<'_>) -> Nature {
    match work {
        RfidUse::Read | RfidUse::ReadOnly(_) | RfidUse::WatchField | RfidUse::Record { .. } | RfidUse::Listen(_) => {
            Nature::Listens
        }
        RfidUse::Be(_)
        | RfidUse::Write(_)
        | RfidUse::WriteT5577 { .. }
        | RfidUse::HoldField(_)
        | RfidUse::SendPulses { .. }
        | RfidUse::Play { .. }
        | RfidUse::Ask { .. }
        | RfidUse::BePulses { .. }
        | RfidUse::WriteEm4305(_)
        | RfidUse::WriteBlocks { .. }
        | RfidUse::LockBlock { .. } => Nature::Sends,
    }
}

/// Does what the app wants with the hardware, and says how long the answer is that is on the desk now.
pub(crate) async fn act(
    cage: &mut impl Cage,
    files: &mut impl Files,
    hardware: &mut impl Drivers,
    permit: Permit,
    press: impl FnOnce() -> Press,
    work: Use<'_>,
) -> Result<usize, Quit> {
    if let Err(refusal) = permit.check(&work, hardware, press) {
        return Ok(refuse(cage, Some(refusal)));
    }
    let done = match work {
        Use::Stop(part) => {
            hardware.stop(part).await;
            Ok(())
        }
        Use::KeepSending(part) => hardware.keep_sending(part).await,
        Use::Rfid(work) => {
            let mut whole = Line::default();
            match place_of_rfid(files, work, &mut whole).await {
                Ok(work) => return with_train(cage, hardware, work).await,
                Err(refusal) => Err(refusal),
            }
        }
        Use::ContactKey(work) => {
            let mut whole = Line::default();
            match place_of_key(files, work, &mut whole).await {
                Ok(work) => hardware.contact_key(work).await,
                Err(refusal) => Err(refusal),
            }
        }
        Use::OneWire(work) => {
            let mut room = [0; WireUse::PIECE];
            let count = if let WireUse::Talk { read, .. } = work { read.into() } else { 0 };
            let read = room.get_mut(..count).ok_or(End::Nonsense)?;
            match hardware.one_wire(work, read).await {
                Ok(given) => {
                    return Ok(with_desk(cage, |to| {
                        put_refusal(to, None);
                        to.put(given);
                        to.raw(read);
                    }));
                }
                Err(refusal) => Err(refusal),
            }
        }
    };
    Ok(refuse(cage, done.err()))
}

fn refuse(cage: &mut impl Cage, refusal: Option<Refusal>) -> usize {
    with_desk(cage, |to| put_refusal(to, refusal))
}

/// Puts the whole path in the place of the name that the app has for a file.
async fn place_of_rfid<'w>(
    files: &mut impl Files,
    work: RfidUse<'w>,
    whole: &'w mut Line,
) -> Result<RfidUse<'w>, Refusal> {
    Ok(match work {
        RfidUse::Record { file, field } => RfidUse::Record { file: place(files, file, true, whole).await?, field },
        RfidUse::Play { file, lasts } => RfidUse::Play { file: place(files, file, false, whole).await?, lasts },
        work => work,
    })
}

async fn place_of_key<'w>(
    files: &mut impl Files,
    work: KeyUse<'w>,
    whole: &'w mut Line,
) -> Result<KeyUse<'w>, Refusal> {
    Ok(match work {
        KeyUse::Save(file) => KeyUse::Save(place(files, file, true, whole).await?),
        KeyUse::Be(KeyRole::File(file)) => KeyUse::Be(KeyRole::File(place(files, file, false, whole).await?)),
        KeyUse::Write(KeyRole::File(file)) => KeyUse::Write(KeyRole::File(place(files, file, false, whole).await?)),
        work => work,
    })
}

async fn place<'w>(
    files: &mut impl Files,
    name: &str,
    is_written: bool,
    whole: &'w mut Line,
) -> Result<&'w str, Refusal> {
    let place: Result<Line, Trouble> = files.place(name, is_written).await;
    *whole = place.map_err(Refusal::File)?;
    Ok(whole.as_str())
}

async fn with_train(cage: &mut impl Cage, hardware: &mut impl Drivers, work: RfidUse<'_>) -> Result<usize, Quit> {
    let left = work.pulses();
    if left > PULSES {
        return Ok(refuse(cage, Some(Refusal::NotPossible)));
    }
    let mut train = Coming { cage, pulses: [Pulse::low(0); TRAIN], left, quit: None };
    let done = hardware.rfid(work, &mut train).await;
    // The app sends all that it said, also what the driver has no use for.
    while done.is_ok() && train.next().await.is_some() {}
    match train.quit {
        Some(quit) => Err(quit),
        None => Ok(refuse(train.cage, done.err())),
    }
}

/// The app waits for the answer to the use, or to the pulses before, and gives the next ones when it has it.
struct Coming<'c, C> {
    cage: &'c mut C,
    pulses: [Pulse; TRAIN],
    left: usize,
    /// It ended on the way.
    quit: Option<Quit>,
}

impl<C: Cage> Coming<'_, C> {
    async fn go_on(&mut self) -> Result<usize, Quit> {
        let length = refuse(self.cage, None);
        let Wants::Answer(length) = called(self.cage.go_on(length).await)? else { return Err(End::Nonsense.into()) };
        let mut request = [0; REQUEST];
        let Request::Pulses(pulses) = asked(copy(self.cage, &mut request, length)?)? else {
            return Err(End::Nonsense.into());
        };
        let count = pulses.count();
        if count == 0 || count > self.left {
            return Err(End::Nonsense.into());
        }
        pulses.collect(&mut self.pulses).ok_or(End::Nonsense)?;
        self.left -= count;
        Ok(count)
    }
}

impl<C: Cage> Train for Coming<'_, C> {
    async fn next(&mut self) -> Option<&[Pulse]> {
        if self.left == 0 || self.quit.is_some() {
            return None;
        }
        match self.go_on().await {
            Ok(count) => self.pulses.get(..count),
            Err(quit) => {
                self.quit = Some(quit);
                None
            }
        }
    }
}
