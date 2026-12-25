// SPDX-License-Identifier: GPL-3.0-only

//! What comes over any tool: something else has the pins, or 5 V does not start.

use oxiflipper_design::{Action, Content, Icon, Name, Picture, Question, View};
use oxiflipper_ui::{Both, Shown, Sight};

use crate::{
    naming::Naming,
    options::Options,
    tool::message,
    words,
    work::{Fault, Holder},
};

const IN_USE: Both = Both("In use", "Em uso");
const KEEP: Both = Both("Keep", "Manter");
const USE_HERE: Both = Both("Use here", "Usar aqui");

const NO_POWER: Both = Both("No 5 V on the pin", "Sem 5 V no pino");
const TOO_MUCH: Both =
    Both("What is plugged in asks for too much. Unplug it", "O que está ligado puxa demais. Desligue-o");
const BATTERY_LOW: Both = Both("The battery is too low", "A bateria está fraca");
const CHARGING: Both = Both("USB is charging. Unplug the cable", "O USB está carregando. Tire o cabo");

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the name in")]
pub(crate) enum Over {
    Taken(Taken),
    NoPower(Fault),
    Naming(Naming),
}

/// Something else has what the person wants to use.
pub(crate) struct Taken {
    /// It may have given no name.
    pub by: Holder,
    /// A program has the cable.
    pub is_cable: bool,
    /// The tool sends as soon as it has it.
    pub sends: bool,
    /// Another area asked, and hears the answer.
    pub is_errand: bool,
    pub is_yes: bool,
}

impl Taken {
    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let use_here = Action::press(sight.say(USE_HERE));
        let answers = [Action::press(sight.say(KEEP)), if self.sends { use_here.sends() } else { use_here }];
        let thing = Name(if self.by.as_str().is_empty() { sight.say(words::MODULE) } else { self.by.as_str() });
        let icon = if self.is_cable { Icon::Usb } else { Icon::Pins };
        let selected = usize::from(self.is_yes);
        let question = Question { icon, thing, words: "", by: "", answers: &answers, selected };
        let name = if self.is_cable { "serial.taken" } else { "taken" };
        to.view(name, &View::new(sight.say(IN_USE), Content::Question(question)));
    }
}

/// So the same fault is told in the same way as when it comes later, over any other screen.
pub(crate) fn show_no_power(fault: Fault, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
    let why = match fault {
        Fault::TooMuchCurrent => TOO_MUCH,
        Fault::BatteryLow => BATTERY_LOW,
        Fault::Charging => CHARGING,
    };
    let content = message(Picture::Icon(Icon::Warning), sight.say(NO_POWER), sight.say(why));
    let action = Some(Action::press(sight.say(words::TRY_AGAIN)).sends());
    to.view("power.failed", &View { action, ..View::new(Name(sight.say(words::POWER)), content) });
}
