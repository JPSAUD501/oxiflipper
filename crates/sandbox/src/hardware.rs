// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{OnBluetooth, REQUEST, Request, Ways, Wired, Writer, put_answer};
use oxiflipper_kit::{Part, Refusal};

use crate::{
    cage::Cage,
    drivers::Drivers,
    guard::{Guard, Press},
    guest::{End, give},
};

/// What an app asks of the hardware.
pub(crate) enum Asks<'a> {
    Stop(Part),
    Wired(Wired<'a>),
    Bluetooth(OnBluetooth<'a>),
}

impl<'a> Asks<'a> {
    /// None is that it is about something else.
    pub fn of(request: Request<'a>) -> Result<Option<Self>, End> {
        let asks = match request {
            Request::Stop(part) => Ok(Self::Stop(part)),
            Request::Wired(ask) => ask.open().map(Self::Wired),
            Request::Bluetooth(ask) => ask.open().map(Self::Bluetooth),
            _ => return Ok(None),
        };
        asks.map(Some).map_err(|_| End::Nonsense)
    }
}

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
            guard.end(part);
            drivers.stop(part).await;
            Ok(())
        }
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
                OnBluetooth::Forget => guard.end(Part::Bluetooth),
                ask => guard.done(&ask),
            }),
            refused => refused,
        },
    };
    // What does not fit is a mistake of the driver, and the app is not to blame for it.
    let done = done.and_then(|()| to.finish().ok_or(Refusal::Damaged));
    let length = done.unwrap_or_else(|refusal| {
        let mut to = Writer::new(&mut answer);
        put_answer(&mut to, Err(refusal));
        to.length()
    });
    give(cage, &answer[..length])
}
