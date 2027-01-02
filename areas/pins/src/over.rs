// SPDX-License-Identifier: GPL-3.0-only

//! What comes over any tool: something else has the pins, or 5 V does not start.

use oxiflipper_design::{Action, Content, Icon, Name, Picture, Question, Signal, View};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Arrival, Both, Guest, Language, Posed, Rank, Shown, Sight, Spot, Stays, words::common};

use crate::{
    naming::Naming,
    options::Options,
    tool::message,
    words,
    work::{Fault, Taken},
};

const IN_USE: Both = Both("In use", "Em uso");
const USE_HERE: Both = Both("Use here", "Usar aqui");

const NO_POWER: Both = Both("No 5 V on the pin", "Sem 5 V no pino");
const TOO_MUCH: Both =
    Both("What is plugged in asks for too much. Unplug it", "O que está ligado puxa demais. Desligue-o");
const BATTERY_LOW: Both = Both("The battery is too low", "A bateria está fraca");
const CHARGING: Both = Both("USB is charging. Unplug the cable", "O USB está carregando. Tire o cabo");

const NOT_OPENED: Both = Both("It does not open", "Não abre");

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the name in")]
#[derive(Stays)]
pub(crate) enum Over {
    InUse(InUse),
    NoPower {
        fault: Fault,
        /// It is the switch of the device that failed, and not what one tool gives.
        is_switch: bool,
    },
    /// The screen of another area.
    NotOpened(ProblemCode),
    Naming(Naming),
}

/// Something else has what the person wants to use.
#[derive(Stays)]
pub(crate) struct InUse {
    pub taken: Taken,
    /// The tool sends as soon as it has it.
    pub sends: bool,
    pub is_yes: bool,
}

impl InUse {
    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let use_here = Action::press(sight.say(USE_HERE));
        let answers = [Action::press(sight.say(common::KEEP)), if self.sends { use_here.sends() } else { use_here }];
        let Taken { by, is_cable } = &self.taken;
        let thing = Name(if by.as_str().is_empty() { sight.say(words::MODULE) } else { by.as_str() });
        let icon = if *is_cable { Icon::Usb } else { Icon::Pins };
        let selected = usize::from(self.is_yes);
        let question = Question { icon, thing, words: "", by: "", answers: &answers, selected };
        let name = if *is_cable { "serial.taken" } else { "taken" };
        to.view(name, &View::new(sight.say(IN_USE), Content::Question(question)));
    }
}

pub(crate) fn show_not_opened(why: ProblemCode, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let why = if why == ProblemCode::TooManyOpen { sight.say(common::TOO_MANY) } else { "" };
    let content = message(Picture::Icon(Icon::Warning), sight.say(NOT_OPENED), why);
    to.view("not-opened", &View::new(sight.say(words::MODULES), content));
}

/// So the same fault is told in the same way as when it comes later, over any other screen.
pub(crate) fn no_power<'a>(fault: Fault, sight: &Sight<'a, Options>) -> Content<'a> {
    message(Picture::Icon(Icon::Warning), sight.say(NO_POWER), sight.say(why(fault)))
}

pub(crate) fn show_no_power(fault: Fault, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let content = no_power(fault, sight);
    let action = Some(Action::press(sight.say(common::TRY_AGAIN)).sends());
    to.view("power.failed", &View { action, ..View::new(Name(sight.say(words::POWER)), content) });
}

const fn why(fault: Fault) -> Both {
    match fault {
        Fault::TooMuchCurrent => TOO_MUCH,
        Fault::BatteryLow => BATTERY_LOW,
        Fault::Charging => CHARGING,
    }
}

/// The switch of 5 V went off by itself and the person is somewhere else. A yes goes to the switch.
pub(crate) static LOST_POWER: LostPower = LostPower;

pub(crate) struct LostPower;

impl LostPower {
    const FAULTS: [Fault; 3] = [Fault::TooMuchCurrent, Fault::BatteryLow, Fault::Charging];

    pub fn because(fault: Fault) -> Arrival {
        let number = Self::FAULTS.iter().position(|one| *one == fault).unwrap_or_default();
        Arrival::new(&LOST_POWER).with(number as u32)
    }
}

impl Guest for LostPower {
    fn area(&self) -> &'static str {
        "pins"
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn signal(&self) -> Signal {
        Signal::Failed
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let fault = Self::FAULTS.get(arrival.number as usize).copied().unwrap_or(Fault::TooMuchCurrent);
        let content = message(Picture::Icon(Icon::Warning), NO_POWER.of(language), why(fault).of(language));
        let action = Some(Action::press(common::OPEN.of(language)));
        to.view("notice.power", &View { action, ..View::new(Name(words::POWER.of(language)), content) });
    }

    fn opens(&self, _: &Arrival) -> Option<Spot> {
        Some(Spot::new("pins"))
    }
}

impl Posed for LostPower {
    fn scene(&'static self) -> Arrival {
        Arrival::new(self)
    }
}
