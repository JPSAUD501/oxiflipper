// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Tell;
use oxiflipper_ports::codes::{Codes, Preset, Registers, Settings, Strength};
use oxiflipper_ports::{Clock, Copies, Files, Radio, Tuning, Untuned};

use super::Trouble;
use super::air::{There, read_settings};
use crate::{Finding, Found, Strongest};

/// What the radio needs to say how loud it is after it was tuned, in milliseconds (Read, in upstream's analyzer, as the
/// filters and the steps here).
const SETTLES: u64 = 2;
/// Between two rounds.
const PAUSE: u64 = 10;
/// How far from the strongest known frequency it looks, and in which steps, in hertz.
const BESIDE: u32 = 300_000;
const STEP: usize = 20_000;

/// How much of the band the radio hears at once, as register MDMCFG4 has it.
#[derive(Clone, Copy)]
enum Width {
    /// 650 kHz, so that nothing near a known frequency is missed.
    Wide = 0x17,
    /// 58 kHz, to tell where in it that is.
    Narrow = 0xF7,
}

/// In the order that the radio takes them: pairs, two zeros, and the power table, which nobody uses.
fn registers(width: Width) -> ([u8; Registers::LONGEST], usize) {
    let ours = [(0x10, width as u8), (0x11, 0x7F), (0x1B, 0x07), (0x1C, 0x08), (0x1D, 0x30)];
    let base = Preset::Am650.registers();
    let others = base.pairs().filter(|(register, _)| ours.iter().all(|(other, _)| other != register));
    let mut bytes = [0; Registers::LONGEST];
    let mut count = 0;
    for ([register, value], pair) in bytes.as_chunks_mut().0.iter_mut().zip(others.chain(ours)) {
        (*register, *value) = pair;
        count += 2;
    }
    (bytes, (count + 2 + base.power().len()).min(Registers::LONGEST))
}

/// The strongest of these frequencies.
async fn strongest(
    all: impl Iterator<Item = u32>,
    width: Width,
    how: &Finding,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
) -> Result<Option<Strongest>, Trouble> {
    let (bytes, count) = registers(width);
    let mut best: Option<Strongest> = None;
    for hertz in all {
        // Without the antenna only the remote in the hand is loud, and not one of a neighbor.
        let copies = Copies::default();
        let tuning = Tuning { hertz, registers: &bytes[..count], from: how.antenna, is_isolated: true, copies };
        let used = match radio.tune(&tuning) {
            // A person can have one in the list that no radio reaches.
            Err(Untuned::OutOfReach) => continue,
            other => other?,
        };
        let mut there = There::new(radio, clock, used);
        clock.sleep(SETTLES).await;
        let Some(strength) = there.strength() else { continue };
        if best.is_none_or(|best| best.strength < strength) {
            best = Some(Strongest { hertz, strength });
        }
    }
    Ok(best)
}

/// Goes through all known frequencies and those of the person, and then around the strongest, until enough of them rested.
pub async fn find(
    how: &Finding,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    codes: &dyn Codes,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let began = clock.now();
    let own = read_settings(files, codes).await;
    let ours = Settings::<0, 0>::new();
    let mut press: Option<Press> = None;
    let mut left = how.presses;
    // Its key may still be down, and that is no other press.
    let mut before: Option<Press> = None;
    loop {
        let others = own.frequencies().filter(|own| ours.frequencies().all(|known| known != *own));
        let all = ours.frequencies().chain(others);
        let loudest = strongest(all, Width::Wide, how, clock, radio).await?;
        let mut now = loudest.filter(|loudest| loudest.strength >= how.above);
        if let Some(near) = now {
            let around = (near.hertz - BESIDE..=near.hertz + BESIDE).step_by(STEP);
            let exact = strongest(around, Width::Narrow, how, clock, radio).await?;
            now = exact.filter(|exact| exact.strength >= how.above).or(now);
        }
        let time = clock.now();
        if let Some(press) = &mut before {
            if now.is_some_and(|now| press.is_same(now)) {
                press.last = time;
                now = None;
            }
            before = before.filter(|press| time - press.last < Press::RESTS);
        }
        if let Some(found) = now {
            match &mut press {
                Some(press) if press.is_same(found) => press.hear(found, time),
                _ => press = Some(Press::new(found, time)),
            }
        }
        let strength = now.or(loudest).map_or(Strength(i16::MIN), |loudest| loudest.strength);
        tell.fact(Found::Near { strength, now: press.as_ref().map(Press::is_at) }).await;
        if let Some(over) = press.as_ref().filter(|press| press.is_over(time)) {
            if over.rounds >= Press::ROUNDS {
                tell.fact(Found::Frequency(over.is_at())).await;
                left = left.saturating_sub(1);
                if left == 0 {
                    return Ok(());
                }
                before = press;
            }
            press = None;
        }
        if how.seconds.is_some_and(|seconds| time - began >= u64::from(seconds) * 1_000) {
            return Ok(());
        }
        clock.sleep(PAUSE).await;
    }
}

/// One press of a remote, over the rounds in which it was heard.
struct Press {
    /// Of all rounds, in hertz.
    sum: u64,
    rounds: u32,
    strength: Strength,
    /// In milliseconds, as the next one.
    since: u64,
    last: u64,
}

impl Press {
    /// Heard once only, it can be a click of something else (Assumed). Two rounds take less than a short press.
    const ROUNDS: u32 = 2;
    /// Further away it is another remote, in hertz.
    const FAR: u32 = 500_000;
    /// So long after its end the number still stands, in milliseconds, for a remote that is pressed in short bursts.
    const RESTS: u64 = 1_000;
    /// So long it is the same, and a person who holds the key need not let go.
    const STEADY: u64 = 2_000;

    const fn new(found: Strongest, now: u64) -> Self {
        Self { sum: found.hertz as u64, rounds: 1, strength: found.strength, since: now, last: now }
    }

    fn hear(&mut self, found: Strongest, now: u64) {
        self.sum += u64::from(found.hertz);
        self.rounds += 1;
        self.strength = self.strength.max(found.strength);
        self.last = now;
    }

    fn is_same(&self, found: Strongest) -> bool {
        self.is_at().hertz.abs_diff(found.hertz) <= Self::FAR
    }

    /// The middle of all rounds, in whole kHz.
    const fn is_at(&self) -> Strongest {
        let middle = self.sum / self.rounds as u64;
        Strongest { hertz: ((middle + 500) / 1_000 * 1_000) as u32, strength: self.strength }
    }

    const fn is_over(&self, now: u64) -> bool {
        now - self.last >= Self::RESTS || self.last - self.since >= Self::STEADY
    }
}
