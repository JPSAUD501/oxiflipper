// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use oxiflipper_ports::codes::{BinRaw, Cipher, Code, Codes, Saying, Secret, Selection, ShortPulse};
use oxiflipper_ports::{Files, Permit, Sender, Unsent};
use oxiflipper_signal::Carrier;
use oxiflipper_transmit::{late, whole};

use super::air::{Catcher, Caught, LONGEST_UNKNOWN, There, Tuner};
use super::card::preset_of;
use super::{Bench, Doing, Trouble, secret};
use crate::{Found, Moment, Of, Repeating, Repeats, WhenFull, held::is_same_press, report::Senses};

/// Whatever says the same so soon after we did is an echo of it, in milliseconds.
const ECHO: u64 = 100;

/// What went out last, and until when it is not heard.
struct Echo {
    /// None for bits that nobody knows.
    code: Option<Code>,
    until: u64,
}

/// What goes out.
enum Out {
    /// The codes are ready to say it.
    Code(Code),
    /// The last ones that came.
    Bits,
}

/// Sends again each signal that comes, until it is stopped. It hears nothing while it sends.
pub async fn repeat<P: Permit>(how: &Repeating, on: &mut Doing<'_, P>) -> Result<(), Trouble> {
    let Doing { bench, radio, permit, held, stop, .. } = on;
    let permit = permit.ok_or(Trouble::Unasked)?;
    let clock = bench.clock;
    held.forget(Of::Repeated);
    let ends = how.seconds.map(|seconds| clock.now() + u64::from(seconds) * 1_000);
    let (mut pulses, mut bits) = ([ShortPulse::NONE; LONGEST_UNKNOWN], BinRaw::EMPTY);
    let mut catcher = Catcher::new(bench.codes, how.setting.frequency, Selection::ALL, Senses::default(), true);
    if let Some(over) = how.hop {
        // Where it may not send there is nothing to repeat.
        let may_send = |frequency| radio.may_send(frequency, how.limits).is_ok();
        if stop.race(|| catcher.hop(over, bench, may_send)).await.is_err() {
            return Ok(());
        }
    }
    radio.may_send(catcher.frequency, how.limits)?;

    let tune = async || {
        let preset = preset_of(&how.setting.modulation, bench).await?;
        Tuner::new(&how.setting, preset, bench.tell, held).await
    };
    let Ok(tuner) = stop.race(tune).await else { return Ok(()) };
    let mut tuner = tuner?;
    let Bench { files, cipher, codes, tell, .. } = bench;
    let mut echo = Echo { code: None, until: 0 };
    let sent = Cell::new(0);
    loop {
        let used = tuner.go(*radio, catcher.frequency, tell).await?;
        let mut there = There::new(*radio, clock, used);
        let caught = loop {
            let next = stop.race(|| catcher.next(*codes, &mut there, &mut pulses, &mut bits));
            let Ok(caught) = next.await else { return Ok(()) };
            let caught = caught?;
            if ends.is_some_and(|ends| clock.now() >= ends) {
                return Ok(());
            }
            let is_echo = clock.now() < echo.until
                && match &caught {
                    Caught::Code(code) => echo.code.is_some_and(|last| is_same_press(*codes, &last, code)),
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
                held.keep(*codes, &code, &moment, Repeats::OneRow, WhenFull::RemoveOld).tell(tell).await;
                // One that we hear and cannot say is only in the list.
                is_ready(code, files, *cipher, *codes).await.then_some(Out::Code(code))
            }
            Caught::Bits => {
                held.bits().clone_from(&bits);
                held.keep_bits(&moment, WhenFull::RemoveOld).tell(tell).await;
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
                Out::Code(code) => (Some(code), whole(&mut sender, carrier, Saying(*codes), 1, goes_on).await),
                Out::Bits => (None, whole(&mut sender, carrier, bits.play(), 1, goes_on).await),
            };
            tell.fact(Found::Sent(sent.get())).await;
            tell.fact(Found::Repeats(false)).await;
            match end {
                Ok(()) => echo = Echo { code, until: clock.now() + ECHO },
                Err(Unsent::Stopped) => return Ok(()),
                Err(Unsent::Late) => return Err(late(&tuner.tuning(carrier.frequency), how.limits, *radio).into()),
                Err(Unsent::Source(trouble)) => return Err(trouble.into()),
            }
        }
        catcher.reset(*codes);
    }
}

/// Gets ready to say the code as it was heard, so a counter in it does not move.
async fn is_ready(code: Code, files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &mut dyn Codes) -> bool {
    if codes.say(&code, &Secret::None).is_ok() {
        return true;
    }
    let (code, secret) = secret(files, cipher, codes, code).await;
    codes.say(&code, &secret).is_ok()
}
