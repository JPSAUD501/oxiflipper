// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{NfcRequest, OnBluetooth, REQUEST, Request, Wave, Ways, Wired, Writer, put_answer};
use oxiflipper_kit::{
    Came, LONGEST_COMMAND, Part, Refusal,
    nfc::{Frame, Listen, Send, Step},
};

use crate::{
    cage::Cage,
    drivers::Drivers,
    guard::{Guard, Press},
    guest::{End, give},
};

/// What an app asks of the hardware.
pub(crate) enum Asks<'a> {
    Stop(Part),
    KeepSending(KeepSending),
    Nfc(NfcRequest<'a>),
    Wired(Wired<'a>),
    Bluetooth(OnBluetooth<'a>),
}

impl<'a> Asks<'a> {
    /// None is that it is about something else.
    pub fn of(request: Request<'a>) -> Result<Option<Self>, End> {
        let asks = match request {
            Request::Stop(part) => Ok(Self::Stop(part)),
            Request::KeepSending(part) => Ok(Self::KeepSending(KeepSending(part))),
            Request::Nfc(ask) => ask.open().map(Self::Nfc),
            Request::Wired(ask) => ask.open().map(Self::Wired),
            Request::Bluetooth(ask) => ask.open().map(Self::Bluetooth),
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
        Asks::Nfc(ask) => match guard.check(&ask, press) {
            Ok(()) => nfc(drivers, ask, &mut to).await.inspect(|()| guard.done(&ask)),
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
        Asks::Bluetooth(ask) => match guard.check(&ask, press) {
            Ok(()) => drivers.bluetooth(ask, &mut to).await.inspect(|()| match ask {
                OnBluetooth::Forget => guard.stop(Part::Bluetooth),
                ask => guard.done(&ask),
            }),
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

async fn nfc(drivers: &mut impl Drivers, ask: NfcRequest<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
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
