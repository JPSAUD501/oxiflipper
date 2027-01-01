// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
};

use oxiflipper_calls::{
    Bad, Computer, Crosses, NfcRequest, OnAir, OnBluetooth, REQUEST, Request, Rest, UsbRoleBytes, Wave, Ways, WireUse,
    Wired, Writer, put_answer,
};
use oxiflipper_design::Line;
use oxiflipper_kit::{
    Came, Part, Refusal, UsbRole,
    ibutton::Changes,
    nfc::{Frame, KnownTag, Listen, Send, Step},
};

use crate::{
    cage::Cage,
    drivers::Drivers,
    files::Files,
    guard::{Guard, Press, Rules},
    guest::{End, give},
    rules::{
        cards::{CoilUse, ContactUse},
        nfc::NfcUse,
    },
};

/// See [`Hardware::keep_sending`](oxiflipper_kit::Hardware::keep_sending).
#[derive(Clone, Copy)]
pub(crate) struct KeepSending(pub Part);

/// Whether [`act`] is who answers this.
pub(crate) const fn is_asked(request: &Request<'_>) -> bool {
    matches!(
        request,
        Request::Stop(_)
            | Request::KeepSending(_)
            | Request::OnAir(_)
            | Request::Nfc(_)
            | Request::Rfid(_)
            | Request::ContactKey(_)
            | Request::Wired(_)
            | Request::OneWire(_)
            | Request::Bluetooth(_)
            | Request::Computer(_)
    )
}

/// Waits for this where there is a driver for it. The compiler keeps what an `async` function may wait for, also behind a
/// condition that it knows to be false. In a plain function it does not.
macro_rules! only {
    ($can:expr, $work:expr) => {{
        let mut work = pin!($work);
        poll_fn(|cx| if const { $can } { work.as_mut().poll(cx) } else { Poll::Ready(Err(Refusal::NotPossible)) }).await
    }};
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
    fn of<H: Drivers>(request: Request<'a>, guard: &Guard) -> Result<Option<Self>, End> {
        Ok(Some(match request {
            Request::KeepSending(part) if const { H::CAN.sends() } => Self::KeepSending(KeepSending(part)),
            Request::OnAir(ask) if const { H::CAN.air } => Self::Air(open(ask)?),
            Request::Nfc(ask) if const { H::CAN.nfc } => Self::Nfc(NfcUse::new(open(ask)?, &guard.tag)),
            Request::Rfid(ask) if const { H::CAN.rfid } => Self::Rfid(CoilUse::new(open(ask)?, guard.gaps)),
            Request::ContactKey(ask) if const { H::CAN.contact_key } => {
                Self::ContactKey(ContactUse::new(open(ask)?, guard.key))
            }
            Request::Wired(ask) if const { H::CAN.wired } => Self::Wired(open(ask)?),
            Request::OneWire(ask) if const { H::CAN.one_wire } => Self::OneWire(open(ask)?),
            Request::Bluetooth(ask) if const { H::CAN.bluetooth } => Self::Bluetooth(open(ask)?),
            Request::Computer(ask) if const { H::CAN.computer } => Self::Computer(open(ask)?),
            _ => return Ok(None),
        }))
    }

    fn rules(&self) -> &dyn Rules {
        match self {
            Self::KeepSending(ask) => ask,
            Self::Air(ask) => ask,
            Self::Nfc(ask) => ask,
            Self::Rfid(ask) => ask,
            Self::ContactKey(ask) => ask,
            Self::Wired(ask) => ask,
            Self::OneWire(ask) => ask,
            Self::Bluetooth(ask) => ask,
            Self::Computer(ask) => ask,
        }
    }

    /// The driver gets it now.
    fn begins(&self, guard: &mut Guard) {
        if let Self::ContactKey(_) = self {
            // Until it is known that all of it went out.
            guard.key = Changes::UNKNOWN;
        }
    }

    /// The driver did it.
    fn is_done(&self, guard: &mut Guard) {
        match self {
            // It takes the place of the chip that the device was.
            Self::OneWire(WireUse::Open(_)) => return guard.stop(Part::OneWire),
            Self::Bluetooth(OnBluetooth::Forget) => return guard.stop(Part::Bluetooth),
            Self::Rfid(ask) => guard.gaps = ask.gaps,
            Self::ContactKey(ask) => guard.key = ask.after,
            _ => {}
        }
        guard.done(self.rules());
        match self {
            Self::Wired(Wired::OpenSerial(port, ways, _)) => guard.port(*port, *ways != Ways::Hears),
            Self::Wired(Wired::Close(port)) => guard.port(*port, false),
            _ => {}
        }
    }
}

/// Does it when the app may, and says how long the answer is that is on the desk now.
pub(crate) async fn act<H: Drivers>(
    cage: &mut impl Cage,
    files: &mut impl Files,
    drivers: &mut H,
    guard: &mut Guard,
    room: &mut [u8; REQUEST],
    press: &dyn Fn() -> Press,
    request: Request<'_>,
) -> Result<usize, End> {
    let mut to = Writer::new(room);
    put_answer(&mut to, Ok(()));
    let done = if let Request::Stop(part) = request {
        guard.stop(part);
        drivers.stop(part).await;
        Ok(())
    } else {
        match Wanted::of::<H>(request, guard)? {
            None => Err(Refusal::NotPossible),
            Some(wanted) => match guard.check(wanted.rules(), press) {
                Err(refusal) => Err(refusal),
                Ok(()) => {
                    wanted.begins(guard);
                    let done = drive(files, drivers, &wanted, &mut guard.tag, &mut to).await;
                    done.inspect(|()| wanted.is_done(guard))
                }
            },
        }
    };
    // What does not fit is a mistake of the driver, and the app is not to blame for it.
    let done = done.and_then(|()| to.finish().ok_or(Refusal::Broken));
    let length = done.unwrap_or_else(|refusal| {
        let mut to = Writer::new(room);
        put_answer(&mut to, Err(refusal));
        to.length()
    });
    Ok(give(cage, &room[..length]))
}

async fn drive<H: Drivers>(
    files: &mut impl Files,
    drivers: &mut H,
    wanted: &Wanted<'_>,
    tag: &mut KnownTag,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    match *wanted {
        Wanted::KeepSending(KeepSending(part)) => only!(H::CAN.sends(), drivers.keep_sending(part)),
        Wanted::Air(ask) => only!(H::CAN.air, air(files, drivers, ask, to)),
        Wanted::Nfc(NfcUse { ask, .. }) => only!(H::CAN.nfc, nfc(drivers, ask, tag, to)),
        Wanted::Rfid(CoilUse { ask, .. }) => only!(H::CAN.rfid, drivers.rfid(ask)),
        Wanted::ContactKey(ContactUse { ask, .. }) => only!(H::CAN.contact_key, drivers.contact_key(ask, to)),
        Wanted::Wired(ask) => only!(H::CAN.wired, drivers.wired(ask, to)),
        Wanted::OneWire(ask) => only!(H::CAN.one_wire, drivers.one_wire(ask, to)),
        Wanted::Bluetooth(ask) => only!(H::CAN.bluetooth, drivers.bluetooth(ask, to)),
        Wanted::Computer(ask) => only!(H::CAN.computer, computer(files, drivers, ask, to)),
    }
}

async fn nfc(
    drivers: &mut impl Drivers,
    ask: NfcRequest<'_>,
    tag: &mut KnownTag,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let (mut frame, mut heard) = (Frame::new(), Frame::new());
    let step = match ask {
        NfcRequest::Send { technology, frame: wave, gap, within, receive } => {
            wave.put_in(&mut frame);
            Step::Send(Send { technology, frame: &frame, gap, listen: Listen { within, receive } })
        }
        NfcRequest::Reset(time) => Step::Reset(time),
        _ => return drivers.nfc(ask).await,
    };
    let came = drivers.nfc_step(step, &mut heard).await?;
    if let NfcRequest::Send { technology, .. } = ask {
        tag.heard(technology, &frame, &heard);
    }
    match came {
        Came::Frame | Came::Collision { .. } => match Wave::new(&heard) {
            Some(wave) => {
                to.put(came);
                to.put(wave);
            }
            // More came than a frame can have.
            None => to.put(Came::Broken),
        },
        came => to.put(came),
    }
    Ok(())
}

fn open<'a, T: Crosses<'a>>(ask: Rest<'a>) -> Result<T, End> {
    ask.open().map_err(|Bad| End::Nonsense)
}

/// Where the file is on the card for which the app has this name.
async fn place<'w>(
    files: &mut impl Files,
    name: &str,
    is_written: bool,
    whole: &'w mut Line,
) -> Result<&'w str, Refusal> {
    *whole = files.place(name, is_written).await.map_err(Refusal::File)?;
    Ok(whole.as_str())
}

async fn air(
    files: &mut impl Files,
    drivers: &mut impl Drivers,
    mut ask: OnAir<'_>,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let whole = &mut Line::default();
    if let OnAir::SendFile { file, .. } | OnAir::PressFile { file, .. } | OnAir::Buttons { file } = &mut ask {
        *file = place(files, file, false, whole).await?;
    }
    drivers.air(ask, to).await
}

async fn computer(
    files: &mut impl Files,
    drivers: &mut impl Drivers,
    ask: Computer<'_>,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let Computer::Be(role) = ask else { return drivers.computer(ask, to).await };
    let Some((file, is_read_only, identity)) = role.disk() else { return drivers.computer(ask, to).await };
    let whole = &mut Line::default();
    let file = place(files, file, !is_read_only, whole).await?;
    let role = UsbRole::Disk { file, is_read_only, identity: &identity };
    drivers.computer(Computer::Be(UsbRoleBytes::Given(&role)), to).await
}
