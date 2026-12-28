// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
};

use oxiflipper_calls::{
    Bad, Computer, Crosses, KeyUse, NfcRequest, OnAir, OnBluetooth, REQUEST, Request, Rest, RfidUse, UsbRoleBytes,
    Wave, Ways, WireUse, Wired, Writer, put_answer, read_ntag,
};
use oxiflipper_design::Line;
use oxiflipper_kit::{
    Came, KeyRole, LONGEST_COMMAND, Part, Refusal, Role, UsbRole,
    nfc::{Frame, Listen, Send, Step},
};

use crate::{
    cage::Cage,
    drivers::{Cards, Drivers},
    files::Files,
    guard::{Guard, Press},
    guest::{End, give},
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

/// The answer is that something was wrong with the message itself, or how it went.
type Done = Result<Result<(), Refusal>, End>;

/// Waits for this where there is a driver for it. The compiler keeps what an `async` function may wait for, also behind a
/// condition that it knows to be false. In a plain function it does not.
macro_rules! only {
    ($can:expr, $work:expr) => {{
        let mut work = pin!($work);
        poll_fn(|cx| if const { $can } { work.as_mut().poll(cx) } else { Poll::Ready(Ok(Err(Refusal::NotPossible))) })
            .await
    }};
}

/// Does it when the app may, and says how long the answer is that is on the desk now.
///
/// What no driver can answer is refused as it came, so that a firmware without that driver has no code that reads it.
pub(crate) async fn act<H: Drivers>(
    cage: &mut impl Cage,
    files: &mut impl Files,
    drivers: &mut H,
    guard: &mut Guard,
    room: &mut [u8; REQUEST],
    press: impl FnOnce() -> Press,
    request: Request<'_>,
) -> Result<usize, End> {
    let mut to = Writer::new(room);
    put_answer(&mut to, Ok(()));
    let at = Desk { files, drivers, guard, to: &mut to };
    let done = match request {
        Request::Stop(part) => {
            at.guard.stop(part);
            at.drivers.stop(part).await;
            Ok(())
        }
        Request::KeepSending(part) => only!(H::CAN.sends(), at.keep_sending(press, part))?,
        Request::OnAir(ask) => only!(H::CAN.air, at.air(press, ask))?,
        Request::Nfc(ask) if const { matches!(H::CAN.nfc, Cards::All) } => {
            only!(matches!(H::CAN.nfc, Cards::All), at.nfc(press, ask))?
        }
        Request::Nfc(ask) => only!(matches!(H::CAN.nfc, Cards::Ntag), at.be_ntag(press, ask))?,
        Request::Rfid(ask) => only!(H::CAN.rfid, at.rfid(press, ask))?,
        Request::ContactKey(ask) => only!(H::CAN.contact_key, at.contact_key(press, ask))?,
        Request::Wired(ask) => only!(H::CAN.wired, at.wired(press, ask))?,
        Request::OneWire(ask) => only!(H::CAN.one_wire, at.one_wire(press, ask))?,
        Request::Bluetooth(ask) => only!(H::CAN.bluetooth, at.bluetooth(press, ask))?,
        Request::Computer(ask) => only!(H::CAN.computer, at.computer(press, ask))?,
        _ => Err(Refusal::NotPossible),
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

/// All that a question about the hardware is answered with.
struct Desk<'d, 'w, F, H> {
    files: &'d mut F,
    drivers: &'d mut H,
    guard: &'d mut Guard,
    to: &'d mut Writer<'w>,
}

impl<F: Files, H: Drivers> Desk<'_, '_, F, H> {
    async fn keep_sending(self, press: impl FnOnce() -> Press, part: Part) -> Done {
        let ask = KeepSending(part);
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(self.drivers.keep_sending(part).await.inspect(|()| self.guard.done(&ask)))
    }

    async fn air(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let ask = open(ask)?;
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(air(self.files, self.drivers, ask, self.to).await.inspect(|()| self.guard.done(&ask)))
    }

    async fn nfc(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let ask = open(ask)?;
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(nfc(self.files, self.drivers, ask, self.to).await.inspect(|()| self.guard.done(&ask)))
    }

    async fn be_ntag(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let Some(ask) = read_ntag(ask).map(NfcRequest::Be) else { return Ok(Err(Refusal::NotPossible)) };
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(self.drivers.nfc(ask).await.inspect(|()| self.guard.done(&ask)))
    }

    async fn rfid(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let ask = open(ask)?;
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(rfid(self.files, self.drivers, ask).await.inspect(|()| self.guard.done(&ask)))
    }

    async fn contact_key(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let ask = open(ask)?;
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(contact_key(self.files, self.drivers, ask).await.inspect(|()| self.guard.done(&ask)))
    }

    async fn wired(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let ask = open(ask)?;
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(self.drivers.wired(ask, self.to).await.inspect(|()| {
            self.guard.done(&ask);
            match ask {
                Wired::OpenSerial(port, ways, _) => self.guard.port(port, ways != Ways::Hears),
                Wired::Close(port) => self.guard.port(port, false),
                _ => {}
            }
        }))
    }

    async fn one_wire(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let ask = open(ask)?;
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(self.drivers.one_wire(ask, self.to).await.inspect(|()| match ask {
            // It takes the place of the chip that the device was.
            WireUse::Open(_) => self.guard.stop(Part::OneWire),
            ask => self.guard.done(&ask),
        }))
    }

    async fn bluetooth(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let ask = open(ask)?;
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(self.drivers.bluetooth(ask, self.to).await.inspect(|()| match ask {
            OnBluetooth::Forget => self.guard.stop(Part::Bluetooth),
            ask => self.guard.done(&ask),
        }))
    }

    async fn computer(self, press: impl FnOnce() -> Press, ask: Rest<'_>) -> Done {
        let ask = open(ask)?;
        if let Err(refusal) = self.guard.check(&ask, press) {
            return Ok(Err(refusal));
        }
        Ok(computer(self.files, self.drivers, ask, self.to).await.inspect(|()| self.guard.done(&ask)))
    }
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

async fn rfid(files: &mut impl Files, drivers: &mut impl Drivers, ask: RfidUse<'_>) -> Result<(), Refusal> {
    let whole = &mut Line::default();
    let ask = match ask {
        RfidUse::Record { file, field } => RfidUse::Record { file: place(files, file, true, whole).await?, field },
        RfidUse::Play { file, lasts } => RfidUse::Play { file: place(files, file, false, whole).await?, lasts },
        ask => ask,
    };
    drivers.rfid(ask).await
}

async fn contact_key(files: &mut impl Files, drivers: &mut impl Drivers, ask: KeyUse<'_>) -> Result<(), Refusal> {
    let whole = &mut Line::default();
    let ask = match ask {
        KeyUse::Save(file) => KeyUse::Save(place(files, file, true, whole).await?),
        KeyUse::Be(KeyRole::File(file)) => KeyUse::Be(KeyRole::File(place(files, file, false, whole).await?)),
        KeyUse::Write(KeyRole::File(file)) => KeyUse::Write(KeyRole::File(place(files, file, false, whole).await?)),
        ask => ask,
    };
    drivers.contact_key(ask).await
}

async fn nfc(
    files: &mut impl Files,
    drivers: &mut impl Drivers,
    ask: NfcRequest<'_>,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let whole = &mut Line::default();
    let mut frame = Frame::new();
    let step = match ask {
        NfcRequest::Exchange { layer, say, most } => {
            let mut bytes = [0; LONGEST_COMMAND];
            let room = &mut bytes[..usize::from(most).min(LONGEST_COMMAND)];
            let count = drivers.nfc_exchange(layer, say, room).await?;
            to.put(room.get(..count).ok_or(Refusal::Broken)?);
            return Ok(());
        }
        NfcRequest::Send { technology, frame: wave, gap, within, receive } => {
            wave.put_in(&mut frame);
            Step::Send(Send { technology, frame: &frame, gap, listen: Listen { within, receive } })
        }
        NfcRequest::Reset(time) => Step::Reset(time),
        NfcRequest::Save(file) => return drivers.nfc(NfcRequest::Save(place(files, file, true, whole).await?)).await,
        NfcRequest::Write(file) => {
            return drivers.nfc(NfcRequest::Write(place(files, file, false, whole).await?)).await;
        }
        NfcRequest::Be(Role::File(file)) => {
            return drivers.nfc(NfcRequest::Be(Role::File(place(files, file, false, whole).await?))).await;
        }
        ask => return drivers.nfc(ask).await,
    };
    let mut heard = Frame::new();
    match drivers.nfc_step(step, &mut heard).await? {
        came @ (Came::Frame | Came::Collision { .. }) => match Wave::new(&heard) {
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
