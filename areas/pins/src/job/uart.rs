// SPDX-License-Identifier: GPL-3.0-only

//! The works of the part with the serial ports.

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;

use oxiflipper_app::Tell;
use oxiflipper_ports::{
    BridgeNews, Bridging, Clock, HeardByte, Permit, SerialBridge, SerialEar, SerialListening, Stop,
};
use oxiflipper_protocol::oxi::ProblemCode;

use super::{in_use, until_over};
use crate::work::{Broken, Does, Few, Found, Outgoing, SerialLine, Taken, Talk, Work};

/// The numbers of the adapter do not change more often than a person can read them.
const NEXT_COUNT: u64 = 50;

/// What [`perform_uart`] needs of the device.
pub struct UartParts<'p> {
    pub bridge: &'p mut dyn SerialBridge,
    pub ear: &'p mut dyn SerialEar,
    pub clock: &'p dyn Clock,
    /// The latest value of this work, once, when the screen has another one by now.
    pub change: &'p dyn Fn() -> Option<Work>,
}

/// Does one work of this part, as [`super::perform`] does one of the first.
pub async fn perform_uart(
    work: &Work,
    parts: UartParts<'_>,
    permit: Option<&dyn Permit>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let clock = parts.clock;
    let goes_on = pin!(go_on(work, parts, permit, tell));
    until_over(work, goes_on, clock, stop).await
}

async fn go_on(
    work: &Work,
    UartParts { bridge, ear, clock, change }: UartParts<'_>,
    permit: Option<&dyn Permit>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    // The shell gives one with all that needs it.
    let permit = permit.ok_or(ProblemCode::Refused);
    let takes_over = work.takes_over;
    match &work.does {
        Does::Bridge { how, sends } => {
            let bridging = Bridging::begin(bridge, how, takes_over, permit?);
            match bridging {
                Ok(bridging) => adapt(bridging, *sends, change, clock, tell).await,
                Err(taken) => in_use(taken, tell).await,
            }
        }
        Does::Hear { line, echoes } => {
            let echoes = if *echoes { Some(permit?) } else { None };
            hear(ear, line, takes_over, echoes, tell).await
        }
        Does::Talk(what) => {
            let permit = if what.is_sending() { Some(permit?) } else { None };
            talk(ear, what, takes_over, permit, clock, tell).await
        }
        // All else is of the other parts.
        _ => Err(ProblemCode::Unsupported),
    }
}

async fn adapt(
    mut bridging: Bridging<'_>,
    mut sends: Option<Outgoing>,
    change: &dyn Fn() -> Option<Work>,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let (mut sent, mut next_count) = (0, 0);
    loop {
        let found = poll_fn(|cx| {
            // The screen has no other for it before this one went out.
            if sends.is_none()
                && let Some(Work { does: Does::Bridge { sends: more, .. }, .. }) = change()
            {
                (sends, sent) = (more, 0);
            }
            if let Some(Outgoing { number, bytes }) = sends {
                while let Some(left) = bytes.bytes().get(sent..).filter(|left| !left.is_empty()) {
                    let Poll::Ready(count) = bridging.poll_send(cx, left) else { break };
                    sent += count;
                }
                if sent >= bytes.bytes().len() {
                    sends = None;
                    return Poll::Ready(Found::Sent(number));
                }
            }
            if clock.poll_until(cx, next_count).is_pending() {
                return Poll::Pending;
            }
            bridging.poll_news(cx).map(|news| match news {
                BridgeNews::Computer(computer) => Found::Computer(computer),
                BridgeNews::Passed(passed) => {
                    next_count = clock.now() + NEXT_COUNT;
                    Found::Passed(passed)
                }
            })
        });
        let found = found.await;
        tell.fact(found).await;
    }
}

async fn hear(
    ear: &mut dyn SerialEar,
    line: &SerialLine,
    takes_over: bool,
    echoes: Option<&dyn Permit>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let mut listening = match SerialListening::begin(ear, line, takes_over) {
        Ok(listening) => listening,
        Err(taken) => return in_use(taken, tell).await,
    };
    let mut room = [0; Few::MOST];
    loop {
        match listening.hear(&mut room).await {
            HeardByte::Bytes(count) => {
                let (said, count) = Few::new(room.get(..count).unwrap_or(&room));
                if let Some(permit) = echoes
                    && let Err(taken) = listening.send(room.get(..count).unwrap_or_default(), permit).await
                {
                    return in_use(taken, tell).await;
                }
                tell.fact(Found::Said(said)).await;
            }
            HeardByte::Broken(broken) => tell.fact(Found::Broken(broken)).await,
            HeardByte::Taken(taken) => return in_use(taken, tell).await,
        }
    }
}

/// What is ready now, and nothing that has to be waited for.
async fn ready<T>(does: impl Future<Output = T>) -> Option<T> {
    let mut does = pin!(does);
    poll_fn(|cx| match does.as_mut().poll(cx) {
        Poll::Ready(value) => Poll::Ready(Some(value)),
        Poll::Pending => Poll::Ready(None),
    })
    .await
}

async fn talk(
    ear: &mut dyn SerialEar,
    Talk { line, steps, says, waits, quiet }: &Talk,
    takes_over: bool,
    permit: Option<&dyn Permit>,
    clock: &dyn Clock,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let listening = match SerialListening::begin(ear, line, takes_over) {
        Ok(listening) => listening,
        Err(taken) => return in_use(taken, tell).await,
    };
    let mut talking = Talking { listening, left: Talk::MOST, last: None, clock, tell };
    let talks = async {
        if let Some(permit) = permit {
            for step in steps.iter().flatten() {
                talking.listening.tell(step.rts, step.dtr, permit);
                let end = clock.now().saturating_add(step.ms.into());
                talking.hear(Some(end), None).await?;
                clock.until(end).await;
            }
            for piece in says.bytes().chunks(Few::MOST) {
                talking.listening.send(piece, permit).await?;
                talking.hear_ready().await?;
            }
            tell.fact(Found::SaidAll).await;
        }
        let end = waits.map(|waits| clock.now().saturating_add(waits.into()));
        talking.hear(end, *quiet).await
    };
    match talks.await {
        Ok(()) => Ok(()),
        Err(taken) => in_use(taken, tell).await,
    }
}

/// Hears for [`talk`], until there is no more room.
struct Talking<'t> {
    listening: SerialListening<'t>,
    left: usize,
    /// When something came the last time.
    last: Option<u64>,
    clock: &'t dyn Clock,
    tell: &'t Tell<'t, Found>,
}

impl Talking<'_> {
    /// Until then, or until nothing came for so long after something did.
    async fn hear(&mut self, end: Option<u64>, quiet: Option<u32>) -> Result<(), Taken> {
        let clock = self.clock;
        while self.left > 0 {
            let mut room = [0; Few::MOST];
            let into = room.get_mut(..self.left.min(Few::MOST)).unwrap_or_default();
            let is_quiet = quiet.zip(self.last).map(|(quiet, last)| last.saturating_add(quiet.into()));
            let heard = match end.into_iter().chain(is_quiet).min() {
                None => Some(self.listening.hear(into).await),
                Some(until) => clock.within(until.saturating_sub(clock.now()), || self.listening.hear(into)).await,
            };
            let Some(heard) = heard else { break };
            self.say(heard, &room).await?;
        }
        Ok(())
    }

    /// What came already. The other side may answer while it hears the rest.
    async fn hear_ready(&mut self) -> Result<(), Taken> {
        while self.left > 0 {
            let mut room = [0; Few::MOST];
            let into = room.get_mut(..self.left.min(Few::MOST)).unwrap_or_default();
            let Some(heard) = ready(self.listening.hear(into)).await else { break };
            self.say(heard, &room).await?;
        }
        Ok(())
    }

    async fn say(&mut self, heard: HeardByte, room: &[u8]) -> Result<(), Taken> {
        match heard {
            HeardByte::Bytes(count) => {
                let (said, count) = Few::new(room.get(..count).unwrap_or(room));
                (self.left, self.last) = (self.left - count, Some(self.clock.now()));
                self.tell.fact(Found::Said(said)).await;
            }
            // A line that goes quiet says nothing new to a program.
            HeardByte::Broken(Broken::Quiet) => {}
            HeardByte::Broken(broken) => self.tell.fact(Found::Broken(broken)).await,
            HeardByte::Taken(taken) => return Err(taken),
        }
        Ok(())
    }
}
