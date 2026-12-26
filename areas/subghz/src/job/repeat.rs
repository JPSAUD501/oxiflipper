// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use oxiflipper_app::Tell;
use oxiflipper_ports::{Clock, Files, Permit, Radio, Sender, Stop, Unsent};
use oxiflipper_signal::{Carrier, Pulse};
use oxiflipper_subghz::{self as subghz, Cipher, Code, Secret, Selection};

use super::air::{Catcher, Caught, LONGEST_UNKNOWN, There, Tuner, keep, keep_bits, late, whole};
use super::{Trouble, secret};
use crate::{Found, Held, Moment, Of, Repeating, Repeats, WhenFull, held::is_same_press, report::Senses};

/// Whatever says the same so soon after we did is an echo of it, in milliseconds.
const ECHO: u64 = 100;

/// What went out last, and until when it is not heard.
struct Echo {
    /// None for bits that nobody knows.
    code: Option<Code>,
    until: u64,
}

/// What goes out.
#[allow(clippy::large_enum_variant, reason = "there is no heap to put a sender in")]
enum Out {
    Code(Code, subghz::Sender),
    /// The catcher has them.
    Bits,
}

/// Sends again each signal that comes, until it is stopped. It hears nothing while it sends.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send`")]
pub async fn repeat(
    how: &Repeating,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    permit: Option<&impl Permit>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    held.forget(Of::Repeated);
    let ends = how.seconds.map(|seconds| clock.now() + u64::from(seconds) * 1_000);
    let mut pulses = [Pulse::low(0); LONGEST_UNKNOWN];
    let mut catcher = Catcher::new(how.setting.frequency, Selection::ALL, Senses::default(), true, &mut pulses);
    if let Some(over) = how.hop {
        // Where it may not send there is nothing to repeat.
        let may_send = |frequency| radio.may_send(frequency, how.limits).is_ok();
        if stop.race(|| catcher.hop(over, files, may_send)).await.is_err() {
            return Ok(());
        }
    }
    radio.may_send(catcher.frequency, how.limits)?;

    let Ok(tuner) = stop.race(|| Tuner::new(&how.setting, files, held, tell)).await else { return Ok(()) };
    let mut tuner = tuner?;
    let mut echo = Echo { code: None, until: 0 };
    let sent = Cell::new(0);
    loop {
        tuner.go(radio, catcher.frequency).await?;
        let mut there = There::new(radio, clock);
        let caught = loop {
            let Ok(caught) = stop.race(|| catcher.next(&mut there)).await else { return Ok(()) };
            if ends.is_some_and(|ends| clock.now() >= ends) {
                return Ok(());
            }
            let is_echo = clock.now() < echo.until
                && match &caught {
                    Caught::Code(code) => echo.code.is_some_and(|last| is_same_press(&last, code)),
                    Caught::Bits => echo.code.is_none(),
                    Caught::Report(_) | Caught::Elsewhere | Caught::Nothing => false,
                };
            if !is_echo && !matches!(caught, Caught::Nothing) {
                break caught;
            }
        };
        let moment = Moment {
            frequency: catcher.frequency,
            modulation: tuner.modulation,
            strength: there.loudness(),
            when: clock.date(),
            place: None,
            of: Of::Repeated,
        };
        drop(there);
        let out = match caught {
            Caught::Report(_) | Caught::Elsewhere | Caught::Nothing => None,
            Caught::Code(code) => {
                keep(&code, &moment, Repeats::OneRow, WhenFull::RemoveOld, held, tell).await;
                // One that we hear and cannot say is only in the list.
                ready(code, files, cipher).await.map(|sender| Out::Code(code, sender))
            }
            Caught::Bits => {
                held.bits().clone_from(&catcher.bits);
                keep_bits(&moment, WhenFull::RemoveOld, files, held, tell).await;
                Some(Out::Bits)
            }
        };
        if let Some(out) = out {
            // A region may allow only so much of an hour.
            radio.may_send(moment.frequency, how.limits)?;
            tell.fact(Found::Repeats(true)).await;
            let carrier = Carrier { frequency: moment.frequency, duty: 1_000_000 };
            let times = Cell::new(0);
            let goes_on = || {
                times.set(times.get() + 1);
                sent.set(sent.get() + 1);
                times.get() < how.each
            };
            let mut sender = Sender::new(radio.emitter(), permit, stop);
            let (code, end) = match out {
                Out::Code(code, signal) => (Some(code), whole(&mut sender, carrier, signal, 1, goes_on).await),
                Out::Bits => (None, whole(&mut sender, carrier, catcher.bits.play(), 1, goes_on).await),
            };
            tell.fact(Found::Sent(sent.get())).await;
            tell.fact(Found::Repeats(false)).await;
            match end {
                Ok(()) => echo = Echo { code, until: clock.now() + ECHO },
                Err(Unsent::Stopped) => return Ok(()),
                Err(Unsent::Late) => return Err(late(how.setting.antenna, radio)),
                Err(Unsent::Source(trouble)) => return Err(trouble),
            }
        }
        catcher.reset();
    }
}

/// Says the code as it was heard, so a counter in it does not move.
async fn ready(code: Code, files: &mut Files<'_>, cipher: &mut dyn Cipher) -> Option<subghz::Sender> {
    if let Ok(sender) = subghz::Sender::new(&code, &Secret::None) {
        return Some(sender);
    }
    let (code, secret) = secret(files, cipher, code).await;
    subghz::Sender::new(&code, &secret).ok()
}
