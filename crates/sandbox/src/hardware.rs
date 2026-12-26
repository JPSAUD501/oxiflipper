// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{
    Computer, KeyUse, NfcRequest, OnAir, OnBluetooth, REQUEST, Request, RfidUse, UsbRoleBytes, Wave, Ways, WireUse,
    Wired, Writer, put_answer,
};
use oxiflipper_design::Line;
use oxiflipper_kit::{
    Came, KeyRole, LONGEST_COMMAND, Part, Refusal, Role, UsbRole,
    nfc::{Frame, Listen, Send, Step},
};

use crate::{
    cage::Cage,
    drivers::Drivers,
    files::Files,
    guard::{Guard, Press},
    guest::{End, give},
};

/// What an app asks of the hardware.
pub(crate) enum Asks<'a> {
    Stop(Part),
    KeepSending(KeepSending),
    OnAir(OnAir<'a>),
    Nfc(NfcRequest<'a>),
    Rfid(RfidUse<'a>),
    ContactKey(KeyUse<'a>),
    Wired(Wired<'a>),
    OneWire(WireUse<'a>),
    Bluetooth(OnBluetooth<'a>),
    Computer(Computer<'a>),
}

impl<'a> Asks<'a> {
    /// None is that it is about something else.
    pub fn of(request: Request<'a>) -> Result<Option<Self>, End> {
        let asks = match request {
            Request::Stop(part) => Ok(Self::Stop(part)),
            Request::KeepSending(part) => Ok(Self::KeepSending(KeepSending(part))),
            Request::OnAir(ask) => ask.open().map(Self::OnAir),
            Request::Nfc(ask) => ask.open().map(Self::Nfc),
            Request::Rfid(ask) => ask.open().map(Self::Rfid),
            Request::ContactKey(ask) => ask.open().map(Self::ContactKey),
            Request::Wired(ask) => ask.open().map(Self::Wired),
            Request::OneWire(ask) => ask.open().map(Self::OneWire),
            Request::Bluetooth(ask) => ask.open().map(Self::Bluetooth),
            Request::Computer(ask) => ask.open().map(Self::Computer),
            _ => return Ok(None),
        };
        asks.map(Some).map_err(|_| End::Nonsense)
    }
}

/// See [`Hardware::keep_sending`](oxiflipper_kit::Hardware::keep_sending).
#[derive(Clone, Copy)]
pub(crate) struct KeepSending(pub Part);

/// Does it when the app may, and says how long the answer is that is on the desk now.
pub(crate) async fn act(
    cage: &mut impl Cage,
    files: &mut impl Files,
    drivers: &mut impl Drivers,
    guard: &mut Guard,
    press: impl FnOnce() -> Press,
    asks: Asks<'_>,
) -> usize {
    let mut answer = [0; REQUEST];
    let mut to = Writer::new(&mut answer);
    put_answer(&mut to, Ok(()));
    let done = match asks {
        Asks::Stop(part) => {
            guard.stop(part);
            drivers.stop(part).await;
            Ok(())
        }
        Asks::KeepSending(ask) => match guard.check(&ask, press) {
            Ok(()) => drivers.keep_sending(ask.0).await.inspect(|()| guard.keep(ask.0)),
            refused => refused,
        },
        Asks::OnAir(ask) => match guard.check(&ask, press) {
            Ok(()) => air(files, drivers, ask, &mut to).await.inspect(|()| guard.done(&ask)),
            refused => refused,
        },
        Asks::Nfc(ask) => match guard.check(&ask, press) {
            Ok(()) => nfc(files, drivers, ask, &mut to).await.inspect(|()| guard.done(&ask)),
            refused => refused,
        },
        Asks::Rfid(ask) => match guard.check(&ask, press) {
            Ok(()) => rfid(files, drivers, ask).await.inspect(|()| guard.done(&ask)),
            refused => refused,
        },
        Asks::ContactKey(ask) => match guard.check(&ask, press) {
            Ok(()) => contact_key(files, drivers, ask).await.inspect(|()| guard.done(&ask)),
            refused => refused,
        },
        Asks::Wired(ask) => match guard.check(&ask, press) {
            Ok(()) => drivers.wired(ask, &mut to).await.inspect(|()| {
                guard.done(&ask);
                match ask {
                    Wired::OpenSerial(port, ways, _) => guard.port(port, ways != Ways::Hears),
                    Wired::Close(port) => guard.port(port, false),
                    _ => {}
                }
            }),
            refused => refused,
        },
        Asks::OneWire(ask) => match guard.check(&ask, press) {
            Ok(()) => drivers.one_wire(ask, &mut to).await.inspect(|()| match ask {
                // It takes the place of the chip that the device was.
                WireUse::Open(_) => guard.stop(Part::OneWire),
                ask => guard.done(&ask),
            }),
            refused => refused,
        },
        Asks::Bluetooth(ask) => match guard.check(&ask, press) {
            Ok(()) => drivers.bluetooth(ask, &mut to).await.inspect(|()| match ask {
                OnBluetooth::Forget => guard.stop(Part::Bluetooth),
                ask => guard.done(&ask),
            }),
            refused => refused,
        },
        Asks::Computer(ask) => match guard.check(&ask, press) {
            Ok(()) => computer(files, drivers, ask, &mut to).await.inspect(|()| guard.done(&ask)),
            refused => refused,
        },
    };
    // What does not fit is a mistake of the driver, and the app is not to blame for it.
    let done = done.and_then(|()| to.finish().ok_or(Refusal::Broken));
    let length = done.unwrap_or_else(|refusal| {
        let mut to = Writer::new(&mut answer);
        put_answer(&mut to, Err(refusal));
        to.length()
    });
    give(cage, &answer[..length])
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
