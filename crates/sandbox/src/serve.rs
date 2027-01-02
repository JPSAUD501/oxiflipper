// SPDX-License-Identifier: GPL-3.0-only

use core::{
    convert::Infallible,
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
};

use oxiflipper_calls::{
    Bad, Computer, NfcRequest, OnAir, OnBluetooth, Reader, Request, UsbRoleBytes, Wave, Ways, WireUse, Wired, Writer,
    put_answer,
};
use oxiflipper_kit::{
    Came, Part, Refusal, UsbRole,
    ibutton::Changes,
    nfc::{Frame, Weight},
};

use crate::{
    drivers::{Can, Drivers},
    guard::{Guard, Rules},
    rules::{
        cards::{CoilUse, ContactUse},
        nfc::{NfcUse, weigh},
    },
    window::Window,
};

/// See [`Hardware::keep_sending`](oxiflipper_kit::Hardware::keep_sending).
#[derive(Clone, Copy)]
pub(crate) struct KeepSending(pub Part);

/// Waits for this where there is a driver for it. The compiler keeps what an `async` function may wait for, also behind a
/// condition that it knows to be false. In a plain function it does not.
macro_rules! only {
    ($can:expr, $work:expr) => {{
        let mut work = pin!($work);
        poll_fn(|cx| {
            if const { H::CAN.has($can) } { work.as_mut().poll(cx) } else { Poll::Ready(Err(Refusal::NotPossible)) }
        })
        .await
    }};
}

/// Room for the answers of drivers that only say yes or no.
pub const YES_OR_NO: usize = 16;

/// Does what the app behind this window asks these drivers for, when it may. It goes on for as long as the app is open.
///
/// `room` is for the longest answer that these drivers give, which is at most
/// [`REQUEST`](oxiflipper_calls::REQUEST), and at least [`YES_OR_NO`]. One that is longer is [broken](Refusal::Broken).
pub async fn serve<H: Drivers>(window: &Window, drivers: &mut H, room: &mut [u8]) -> Infallible {
    window.open(H::CAN);
    loop {
        window.asked(H::CAN).await;
        let done = act(window, drivers, room).await;
        window.answers(done.map(|length| &room[..length]));
    }
}

/// What an app wants of the hardware, with what the firmware has to know of it to let it.
enum Wanted<'a> {
    KeepSending(KeepSending),
    Air(OnAir<'a>),
    Nfc(NfcUse<'a>),
    Rfid(CoilUse<'a>),
    ContactKey(ContactUse<'a>),
    Wired(Wired<'a>),
    OneWire(WireUse<'a>),
    Bluetooth(OnBluetooth<'a>),
    Computer(Computer<'a>),
}

impl<'a> Wanted<'a> {
    /// What no driver can answer is refused as it came, so that a firmware without that driver has no code that reads it.
    fn of<H: Drivers>(request: Request<'a>, guard: &Guard) -> Result<Option<Self>, Bad> {
        Ok(Some(match request {
            Request::KeepSending(part) if const { H::CAN.has(Can::KEEPS) } => Self::KeepSending(KeepSending(part)),
            Request::OnAir(ask) if const { H::CAN.has(Can::AIR) } => Self::Air(ask.open()?),
            Request::Nfc(ask) if const { H::CAN.has(Can::NFC) } => {
                let ask = ask.open()?;
                // Who only is a tag says no to each step of a reader, whatever that does to a card.
                let does = if const { H::CAN.has(Can::NFC_READS) } { weigh(&ask, &guard.tag) } else { Weight::Looks };
                Self::Nfc(NfcUse { ask, does })
            }
            Request::Rfid(ask) if const { H::CAN.has(Can::RFID) } => Self::Rfid(CoilUse::new(ask.open()?, guard.gaps)),
            Request::ContactKey(ask) if const { H::CAN.has(Can::CONTACT_KEY) } => {
                Self::ContactKey(ContactUse::new(ask.open()?, guard.key))
            }
            Request::Wired(ask) if const { H::CAN.has(Can::WIRED) } => Self::Wired(ask.open()?),
            Request::OneWire(ask) if const { H::CAN.has(Can::ONE_WIRE) } => Self::OneWire(ask.open()?),
            Request::Bluetooth(ask) if const { H::CAN.has(Can::BLUETOOTH) } => Self::Bluetooth(ask.open()?),
            Request::Computer(ask) if const { H::CAN.has(Can::COMPUTER) } => Self::Computer(ask.open()?),
            _ => return Ok(None),
        }))
    }

    /// None is what [`of`](Self::of) never gives for these drivers, so they have no code for the rules of others.
    fn rules<H: Drivers>(&self) -> Option<&dyn Rules> {
        Some(match self {
            Self::KeepSending(ask) if const { H::CAN.has(Can::KEEPS) } => ask,
            Self::Air(ask) if const { H::CAN.has(Can::AIR) } => ask,
            Self::Nfc(ask) if const { H::CAN.has(Can::NFC) } => ask,
            Self::Rfid(ask) if const { H::CAN.has(Can::RFID) } => ask,
            Self::ContactKey(ask) if const { H::CAN.has(Can::CONTACT_KEY) } => ask,
            Self::Wired(ask) if const { H::CAN.has(Can::WIRED) } => ask,
            Self::OneWire(ask) if const { H::CAN.has(Can::ONE_WIRE) } => ask,
            Self::Bluetooth(ask) if const { H::CAN.has(Can::BLUETOOTH) } => ask,
            Self::Computer(ask) if const { H::CAN.has(Can::COMPUTER) } => ask,
            _ => return None,
        })
    }

    /// The driver gets it now.
    fn begins(&self, guard: &mut Guard) {
        if let Self::ContactKey(_) = self {
            // Until it is known that all of it went out.
            guard.key = Changes::UNKNOWN;
        }
    }

    /// The driver did it.
    fn is_done(&self, rules: &dyn Rules, guard: &mut Guard) {
        match self {
            // It takes the place of the chip that the device was.
            Self::OneWire(WireUse::Open(_)) => return guard.stop(Part::OneWire),
            Self::Bluetooth(OnBluetooth::Forget) => return guard.stop(Part::Bluetooth),
            Self::Rfid(ask) => guard.gaps = ask.gaps,
            Self::ContactKey(ask) => guard.key = ask.after,
            _ => {}
        }
        guard.done(rules);
        match self {
            Self::Wired(Wired::OpenSerial(port, ways, _)) => guard.port(*port, *ways != Ways::Hears),
            Self::Wired(Wired::Close(port)) => guard.port(*port, false),
            _ => {}
        }
    }
}

/// What the app asks for, which is all of the message.
fn asked(message: &[u8]) -> Result<Request<'_>, Bad> {
    let mut from = Reader::new(message);
    let request = from.take()?;
    from.finish()?;
    Ok(request)
}

/// How long the answer is. Otherwise what the app said makes no sense.
#[expect(clippy::await_holding_refcell_ref, reason = "only who has the turn looks at it")]
async fn act<H: Drivers>(window: &Window, drivers: &mut H, room: &mut [u8]) -> Result<usize, Bad> {
    let message = window.message();
    let mut to = Writer::new(room);
    put_answer(&mut to, Ok(()));
    let done = match asked(&message)? {
        Request::Stop(part) => {
            drivers.stop(part).await;
            Ok(())
        }
        request => {
            let wanted = Wanted::of::<H>(request, &window.guard())?;
            match wanted {
                None => Err(Refusal::NotPossible),
                Some(wanted) => drive(window, drivers, &wanted, &mut to).await,
            }
        }
    };
    // What does not fit is a mistake of the driver, and the app is not to blame for it.
    Ok(done.and_then(|()| to.finish().ok_or(Refusal::Broken)).unwrap_or_else(|refusal| {
        let mut to = Writer::new(room);
        put_answer(&mut to, Err(refusal));
        to.length()
    }))
}

async fn drive<H: Drivers>(
    window: &Window,
    drivers: &mut H,
    wanted: &Wanted<'_>,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let rules = wanted.rules::<H>().ok_or(Refusal::NotPossible)?;
    let verdict = window.guard().check(rules, None);
    match verdict {
        Some(verdict) => verdict?,
        None => {
            let press = window.press().await;
            // By now the lock may be there.
            window.guard().check(rules, Some(press)).unwrap_or(Err(Refusal::NotPossible))?;
        }
    }
    wanted.begins(&mut window.guard());
    match *wanted {
        Wanted::KeepSending(KeepSending(part)) => only!(Can::KEEPS, drivers.keep_sending(part)),
        Wanted::Air(ask) => only!(Can::AIR, air(window, drivers, ask, to)),
        Wanted::Nfc(NfcUse { ask, .. }) => {
            let is_step = matches!(ask, NfcRequest::Send { .. } | NfcRequest::Reset(_));
            if const { H::CAN.has(Can::NFC_READS) } && is_step {
                only!(Can::NFC_READS, read(window, drivers, ask, to))
            } else {
                only!(Can::NFC, drivers.nfc(ask))
            }
        }
        Wanted::Rfid(CoilUse { ask, .. }) => only!(Can::RFID, drivers.rfid(ask)),
        Wanted::ContactKey(ContactUse { ask, .. }) => only!(Can::CONTACT_KEY, drivers.contact_key(ask, to)),
        Wanted::Wired(ask) => only!(Can::WIRED, drivers.wired(ask, to)),
        Wanted::OneWire(ask) => only!(Can::ONE_WIRE, drivers.one_wire(ask, to)),
        Wanted::Bluetooth(ask) => only!(Can::BLUETOOTH, drivers.bluetooth(ask, to)),
        Wanted::Computer(ask) => only!(Can::COMPUTER, computer(window, drivers, ask, to)),
    }?;
    wanted.is_done(rules, &mut window.guard());
    Ok(())
}

/// A step of the reader that the app is.
async fn read(
    window: &Window,
    drivers: &mut impl Drivers,
    ask: NfcRequest<'_>,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let mut then = |came, heard: &Frame| {
        if let NfcRequest::Send { technology, frame: wave, .. } = ask {
            let mut frame = Frame::new();
            wave.put_in(&mut frame);
            window.guard().tag.heard(technology, &frame, heard);
        }
        let wave = match came {
            Came::Frame | Came::Collision { .. } => Wave::new(heard),
            came => return to.put(came),
        };
        // None is that more came than a frame can have.
        to.put(if wave.is_some() { came } else { Came::Broken });
        if let Some(wave) = wave {
            to.put(wave);
        }
    };
    drivers.nfc_step(ask, &mut then).await
}

#[expect(clippy::await_holding_refcell_ref, reason = "only who has the turn looks at it")]
async fn air(
    window: &Window,
    drivers: &mut impl Drivers,
    mut ask: OnAir<'_>,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let place;
    if let OnAir::SendFile { file, .. } | OnAir::PressFile { file, .. } | OnAir::Buttons { file } = &mut ask {
        place = window.place(file, false).await.map_err(Refusal::File)?;
        *file = place.as_str();
    }
    drivers.air(ask, to).await
}

#[expect(clippy::await_holding_refcell_ref, reason = "only who has the turn looks at it")]
async fn computer(
    window: &Window,
    drivers: &mut impl Drivers,
    ask: Computer<'_>,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let Computer::Be(role) = ask else { return drivers.computer(ask, to).await };
    let Some((file, is_read_only, identity)) = role.disk() else { return drivers.computer(ask, to).await };
    let place = window.place(file, !is_read_only).await.map_err(Refusal::File)?;
    let role = UsbRole::Disk { file: place.as_str(), is_read_only, identity: &identity };
    drivers.computer(Computer::Be(UsbRoleBytes::Given(&role)), to).await
}
