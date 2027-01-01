// SPDX-License-Identifier: GPL-3.0-only

//! What a paired agent asks for here. What takes a while is a screen that does it, as with every area: see
//! [`Settings::ask_for`]. A setting and an alarm have their answer at once: see [`crate::answer`].

use oxiflipper_design::Text;
use oxiflipper_ports::machine::{CardFacts, CardIs, Charging, Power, Speeds};
use oxiflipper_protocol::oxi::{
    BatteryReadResult, BatteryReadResultState, CardFormatResult, CardMeasureResult, CardMeasureResultSpeed,
    CardReadResult, CardReadResultState, CardReleaseResult, CardUseResult, JobFound, Operation, ProblemCode, Request,
};
use oxiflipper_ui::{Of, Settings as Device, Stays};

use crate::{
    Does, Screen, Settings, Topic, Work,
    rows::{Item, Page},
    work::Also,
};

/// What a program wants to know once it is over.
#[derive(Stays)]
pub(crate) struct Wanted {
    operation: Operation,
    charge_up_to: u32,
    /// As the first word about the card says it, which is before it is formatted.
    free_before: Option<u32>,
    /// "8.5".
    revision: Text<8>,
    speeds: [CardMeasureResultSpeed; Speeds::BLOCKS.len()],
    pub also: Also,
}

impl Wanted {
    pub fn see(&mut self, card: &CardIs) {
        let facts = if let CardIs::InUse(facts) = card { Some(facts) } else { None };
        self.free_before.get_or_insert(facts.map_or(0, |facts| short(facts.free_kilobytes)));
        if let Some(CardFacts { revision: (whole, part), .. }) = facts {
            self.revision = Text::from_format(format_args!("{whole}.{part}"));
        }
    }

    pub fn measured(&mut self, speeds: &Speeds) {
        for (to, (block, speed)) in self.speeds.iter_mut().zip(Speeds::BLOCKS.into_iter().zip(speeds.0)) {
            *to = CardMeasureResultSpeed { block: block.into(), written: speed.written, read: speed.read };
        }
    }
}

/// A card has less than four terabytes.
fn short(kilobytes: u64) -> u32 {
    u32::try_from(kilobytes).unwrap_or(u32::MAX)
}

const fn state_of(card: &CardIs) -> Option<CardReadResultState> {
    Some(match card {
        CardIs::None => return None,
        CardIs::Starting => CardReadResultState::Starting,
        CardIs::NotRead => CardReadResultState::NotRead,
        CardIs::Released { .. } => CardReadResultState::Released,
        CardIs::InUse(_) => CardReadResultState::InUse,
    })
}

impl Settings {
    /// The screen that does what a program asked for.
    pub(crate) fn ask_for(&mut self, request: &Request<'_>, settings: &Device) -> Result<(), ProblemCode> {
        let on_card = |item| Screen::List(Page::Card, item);
        let (screen, work) = match request {
            Request::CardRead => (Screen::Card(<_>::default()), Work::Read(Topic::Card)),
            Request::CardRelease => (on_card(Item::TakeOut), Work::Release),
            Request::CardUse => (on_card(Item::UseCard), Work::TakeBack),
            Request::CardMeasure => (Screen::Speed(Some(0)), Work::Measure),
            // One that cannot be read has no serial number to say.
            Request::CardFormat(asked) => {
                let serial = (asked.serial != 0).then_some(asked.serial);
                (Screen::Goes(Does::Format, 0), Work::Format { serial })
            }
            Request::DeviceReset => (Screen::Goes(Does::Reset, 0), Work::Reset),
            Request::DeviceWipe => (Screen::Goes(Does::Wipe, 0), Work::Wipe),
            _ => return Err(ProblemCode::Unsupported),
        };
        self.want(request, settings, screen, work)
    }

    pub(crate) fn want(
        &mut self,
        request: &Request<'_>,
        settings: &Device,
        screen: Screen,
        work: Work,
    ) -> Result<(), ProblemCode> {
        let wanted = Wanted {
            operation: request.operation_for::<Of<Self>>().ok_or(ProblemCode::Unsupported)?,
            charge_up_to: settings.power.charge_up_to.get().unsigned_abs(),
            free_before: None,
            revision: Text::default(),
            speeds: Default::default(),
            also: Also::default(),
        };
        (self.screen, self.doing) = (screen, Some(work));
        (self.wanted, self.alarms) = (Some(wanted), settings.alarms);
        Ok(())
    }

    pub(crate) fn battery_found(&self) -> Option<JobFound<'_>> {
        let charge_up_to = self.wanted.as_ref()?.charge_up_to;
        Some(JobFound::BatteryRead(battery(self.known.power.flatten()?, charge_up_to)))
    }

    pub(crate) fn job_found(&self) -> JobFound<'_> {
        let Some(wanted) = &self.wanted else { return JobFound::Unknown };
        let card = self.known.card.as_ref();
        let state = card.and_then(state_of);
        let found = match wanted.operation {
            Operation::CardRead => state.map(|state| {
                JobFound::CardRead(match card {
                    Some(CardIs::InUse(card)) => CardReadResult {
                        state,
                        name: card.name.as_str(),
                        format: card.format.as_str(),
                        kilobytes: short(card.kilobytes),
                        free_kilobytes: short(card.free_kilobytes),
                        maker: card.maker.as_str(),
                        product: card.product.as_str(),
                        revision: wanted.revision.as_str(),
                        serial: card.serial,
                        made_in_month: card.month.into(),
                        made_in_year: card.year.into(),
                        trash_count: wanted.also.trash_things,
                        trash_kilobytes: short(wanted.also.trash_bytes.div_ceil(1000)),
                        is_locked: card.is_locked,
                        is_blocked: wanted.also.is_blocked,
                    },
                    _ => CardReadResult { state, ..CardReadResult::default() },
                })
            }),
            Operation::CardRelease => state.map(|state| JobFound::CardRelease(CardReleaseResult { state })),
            Operation::CardUse => state.map(|state| JobFound::CardUse(CardUseResult { state })),
            // What was not measured is not there.
            Operation::CardMeasure => (wanted.speeds[0].block > 0)
                .then_some(JobFound::CardMeasure(CardMeasureResult { speeds: &wanted.speeds })),
            Operation::CardFormat => match card {
                Some(CardIs::InUse(card)) => Some(JobFound::CardFormat(CardFormatResult {
                    free_kilobytes_before: wanted.free_before.unwrap_or(0),
                    free_kilobytes_after: short(card.free_kilobytes),
                })),
                _ => None,
            },
            Operation::DeviceReset => Some(JobFound::DeviceReset),
            Operation::DeviceWipe => Some(JobFound::DeviceWipe),
            _ => None,
        };
        found.unwrap_or(JobFound::Unknown)
    }
}

fn battery(power: Power, charge_up_to: u32) -> BatteryReadResult {
    let state = match power.state {
        Charging::InUse => BatteryReadResultState::InUse,
        Charging::Charging => BatteryReadResultState::Charging,
        Charging::Full => BatteryReadResultState::Full,
        Charging::Held => BatteryReadResultState::Held,
        Charging::Resting => BatteryReadResultState::Resting,
    };
    let flow = u32::from(power.milliamps.unsigned_abs());
    let (milliamps_in, milliamps_out) = if power.milliamps > 0 { (flow, 0) } else { (0, flow) };
    BatteryReadResult {
        percent: power.percent.into(),
        state,
        millivolts: power.millivolts.into(),
        milliamps_in,
        milliamps_out,
        tenths_of_a_degree: power.temperature.unsigned_abs().into(),
        is_below_zero: power.temperature < 0,
        health_percent: power.health.into(),
        charge_up_to,
        on_for_seconds: power.on_for,
    }
}
