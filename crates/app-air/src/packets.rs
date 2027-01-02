// SPDX-License-Identifier: GPL-3.0-only

use core::{
    convert::Infallible,
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
};

use embassy_futures::{
    join::join,
    select::{Either3, select3},
};
use oxiflipper_calls::{OnAir, Writer};
use oxiflipper_kit::{Lasts, Missing, Part, Refusal, Sent, Tuning};
use oxiflipper_ports::codes::{Quality, Strength};
use oxiflipper_ports::{Antenna, Exchange, LONGEST_PACKET, RadioGone, Stop, Unheard};
use oxiflipper_sandbox::{Can, Window};

use crate::{
    Parts, Rules,
    desk::{Desk, Does},
    parts::{Air as Chip, Pressed, Trouble, tuning},
    pulses::{End, times},
    sends::finish,
    state::{Answer, Ears, Fresh, OnRadio, Order, Packet, Task},
};

/// The driver for packets, both ways, because what answers to one may do so at once.
pub struct Packets;

impl Does for Packets {
    const CAN: Can = Can::PACKETS;

    fn order(desk: &Desk<'_>, ask: OnAir<'_>, _: &mut Writer<'_>) -> Result<Option<Order>, Refusal> {
        if let Some(ears) = Ears::of(&ask) {
            return desk.listen(ears);
        }
        let OnAir::SendPacket { bytes: given, on, lasts } = ask else { return Err(Refusal::NotPossible) };
        let mut bytes = [0; Sent::LONGEST_PACKET];
        let count = given.len();
        bytes.get_mut(..count).filter(|_| count > 0).ok_or(Refusal::NotPossible)?.copy_from_slice(given);
        Ok(Some(Order::Radio(OnRadio::Packet { bytes, count, on }, lasts)))
    }
}

impl Packets {
    /// It goes on for as long as it is there, also while the app is busy or hangs.
    pub async fn serve(desk: &Desk<'_>, window: &Window, parts: &mut impl Parts, rules: &dyn Rules) -> Infallible {
        join(desk.serve::<Self>(window), Self::run(desk, parts, rules)).await.0
    }

    /// Does all that takes the radio, and has it for no longer than there is something to do.
    pub async fn run(desk: &Desk<'_>, parts: &mut impl Parts, rules: &dyn Rules) -> Infallible {
        loop {
            let chosen = parts.chosen();
            let from = desk.wait(&desk.air.runner, |state| state.wish(Can::PACKETS, chosen)).await;
            let from = from.unwrap_or(chosen);
            if let Err(refusal) =
                parts.radio(from, async |radio| on_radio(desk, radio, from, chosen, rules).await).await
            {
                desk.air.lose(Part::SubGhz, refusal);
            }
        }
    }
}

async fn on_radio(desk: &Desk<'_>, radio: &mut dyn Chip, from: Antenna, chosen: Antenna, rules: &dyn Rules) {
    loop {
        // Nothing is on while nobody wants anything.
        radio.rest();
        match desk.task::<Packets>(from, chosen).await {
            Task::Leave => return,
            Task::Listen(Ears::Packets(on)) => {
                let heard = match Exchange::new(radio, tuning(&on, chosen)) {
                    Ok(exchange) => hear(desk, exchange).await,
                    Err(untuned) => Err(Trouble::from(untuned).0),
                };
                if let Err(refusal) = heard {
                    desk.air.lose(Part::SubGhz, refusal);
                }
            }
            // It listens there once it was told to the app.
            Task::Do(Order::Listen(ears @ Ears::Packets(on))) => {
                match oxiflipper_ports::Packets::listen(radio, &tuning(&on, chosen)) {
                    Ok(_) => desk.begin(ears),
                    Err(untuned) => desk.air.answer(Err(Trouble::from(untuned).0)),
                }
            }
            Task::Do(Order::Radio(OnRadio::Packet { bytes, count, on }, lasts)) => {
                send_now(desk, radio, (&bytes, count), on, lasts, chosen, rules).await;
            }
            Task::Do(_) | Task::Listen(_) => desk.air.answer(Err(Refusal::NotPossible)),
        }
    }
}

async fn hear(desk: &Desk<'_>, mut exchange: Exchange<'_>) -> Result<(), Refusal> {
    let mut bytes = [0; LONGEST_PACKET];
    loop {
        let heard = {
            let mut next = pin!(exchange.hear(&mut bytes));
            poll_fn(|cx| {
                desk.air.runner.register(cx.waker());
                match desk.air.with(|state| (state.interrupts(None).is_some(), state.fresh.is_some())) {
                    (true, _) => Poll::Ready(None),
                    (_, true) => Poll::Pending,
                    _ => next.as_mut().poll(cx).map(Some),
                }
            })
            .await
        };
        let Some(heard) = heard else { return Ok(()) };
        let packet = heard.map_err(|RadioGone| Refusal::Missing(Missing::Radio))?;
        let count = packet.length;
        let mut short = [0; Sent::LONGEST_PACKET];
        let whole = short.get_mut(..count).zip(bytes.get(..count));
        let is_whole = whole.map(|(to, from)| to.copy_from_slice(from)).is_some();
        desk.air.tell(if is_whole {
            let (strength, quality) = (Strength(packet.strength), Quality(packet.quality));
            Fresh::Packet { bytes: short, count, strength, quality }
        } else {
            // The app has no room for one byte more.
            Fresh::Broken(Part::SubGhz)
        });
    }
}

async fn send_now(
    desk: &Desk<'_>,
    radio: &mut dyn Chip,
    (bytes, count): (&Packet, usize),
    on: Tuning,
    lasts: Lasts,
    chosen: Antenna,
    rules: &dyn Rules,
) {
    let ready = radio.may_send(on.frequency, rules.limits()).map_err(Trouble::from).and_then(|()| {
        let used = oxiflipper_ports::Packets::listen(radio, &tuning(&on, chosen))?;
        Ok((used, desk.time_left()?))
    });
    let (used, most) = match ready {
        Ok(ready) => ready,
        Err(Trouble(refusal)) => {
            desk.air.finish(None);
            return desk.air.answer(Err(refusal));
        }
    };
    desk.air.answer(Ok(Answer::Done));
    let bytes = bytes.get(..count).unwrap_or_default();
    let sends = send(desk, radio, &on, bytes, lasts, chosen, rules);
    let end = match select3(desk.cut(), sends, desk.clock.sleep(most)).await {
        Either3::First(cut) => End::Cut(cut),
        Either3::Second(end) => end,
        Either3::Third(()) => End::TooLong,
    };
    finish(desk, radio, end, (used, on.frequency), rules);
}

async fn send(
    desk: &Desk<'_>,
    radio: &mut dyn Chip,
    on: &Tuning,
    bytes: &[u8],
    lasts: Lasts,
    chosen: Antenna,
    rules: &dyn Rules,
) -> End {
    let Ok(mut exchange) = Exchange::new(radio, tuning(on, chosen)) else { return End::Late };
    let stop = Stop::new();
    let mut left = times(lasts, 1);
    loop {
        match exchange.send(bytes, rules.limits(), &Pressed, &stop).await {
            Ok(()) => left = left.saturating_sub(1),
            Err(Unheard::Barred(barred)) => return End::Refused(Trouble::from(barred).0),
            Err(Unheard::Length) => return End::Refused(Refusal::NotPossible),
            Err(Unheard::Gone | Unheard::Stopped) => return End::Late,
        }
        if left == 0 && !desk.goes_on(lasts) {
            return End::Whole;
        }
    }
}
