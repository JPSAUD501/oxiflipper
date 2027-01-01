// SPDX-License-Identifier: GPL-3.0-only

//! The 5 V. The 3.3 V are always there, so an app has nothing to ask for.

use oxiflipper_header::State as Supply;

use super::*;

pub enum Volts {
    Off,
    /// They are on for as long as this loan is there.
    On(Loan),
    /// They are off so that a board begins anew.
    Rests(Instant),
    Comes(Wish),
}

/// The charger is asked five times, and answers within a tenth of a second.
const COMES: Duration = Duration::from_secs(1);

const fn why(lost: Lost) -> Refusal {
    match lost {
        Lost::NoPower(Why::TooMuchCurrent) => Refusal::Overloaded,
        Lost::NoPower(Why::BatteryLow) => Refusal::NotPossible,
        Lost::NoPower(Why::Charger) => Refusal::Damaged,
        Lost::TakenAway => OTHER,
    }
}

fn wish(name: &Holder) -> Result<Wish, Refusal> {
    Ask::new(name.as_str(), Parts::NOTHING).fed().asleep().lend().map_err(|taken| who(&taken))
}

impl Volts {
    /// When to look again, or why they are off.
    pub fn go_on(&mut self, context: &mut Context<'_>, name: &Holder) -> Result<Option<Instant>, Refusal> {
        let waker = Some(context.waker());
        if let Self::Rests(until) = *self {
            if Instant::now() < until {
                return Ok(Some(until));
            }
            *self = Self::Off;
            *self = Self::Comes(wish(name)?);
        }
        let ended = match self {
            Self::Off | Self::Rests(_) => None,
            Self::On(loan) => match loan.look(waker) {
                Poll::Ready(lost) => Some(lost),
                Poll::Pending => None,
            },
            Self::Comes(wish) => match wish.look(waker) {
                Poll::Ready(Ok(loan)) => {
                    *self = Self::On(loan);
                    // For the waker.
                    return self.go_on(context, name);
                }
                Poll::Ready(Err(lost)) => Some(lost),
                Poll::Pending => None,
            },
        };
        match ended {
            Some(lost) => {
                *self = Self::Off;
                Err(why(lost))
            }
            None => Ok(None),
        }
    }
}

impl AppWires {
    pub(super) async fn power_on(&self) -> Result<(), Refusal> {
        if self.with(|state| matches!(state.volts, Volts::On(_))) {
            return Ok(());
        }
        let loan = match with_timeout(COMES, wish(&self.name)?).await {
            Ok(Ok(loan)) => loan,
            Ok(Err(lost)) => return Err(why(lost)),
            Err(_) => return Err(Refusal::Damaged),
        };
        self.with(|state| state.volts = Volts::On(loan));
        Ok(())
    }

    /// The app goes on at once, and hears when they do not come back.
    pub(super) fn restart_power(&self, off: u32) -> Result<(), Refusal> {
        let is_from_cable = power::known().has_cable || five_volts::state() == Supply::FromCable;
        if is_from_cable {
            return Err(Refusal::NotPossible);
        }
        self.with(|state| {
            state.volts = Volts::Off;
            if five_volts::supply() != Supply::Off && !matches!(five_volts::supply(), Supply::Failed(_)) {
                // The person has them on, or a module lives from them.
                state.volts = Volts::Comes(wish(&self.name)?);
                return Err(Refusal::NotPossible);
            }
            state.volts = Volts::Rests(Instant::now() + Duration::from_millis(off.into()));
            Ok(())
        })
    }
}
