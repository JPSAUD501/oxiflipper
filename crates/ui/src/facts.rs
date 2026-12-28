// SPDX-License-Identifier: GPL-3.0-only

//! What a menu in the style that the person chose says of the device beside its rows. The main menu and the menu of a
//! script have the same.

use oxiflipper_design::{About, Line, Text};

use crate::{
    Beside, Sight,
    words::{Both, Language},
};

const ON: Both = Both("On", "Sim");
const OFF: Both = Both("Off", "Não");

pub struct MenuFacts {
    level: Line,
    time: Text<16>,
    memory: Text<32>,
}

impl MenuFacts {
    pub fn of<O>(sight: &Sight<'_, O>) -> Self {
        let condition = sight.condition();
        let time = condition.map_or_else(Text::default, |condition| match condition.half() {
            "" => Text::of(condition.time.as_str()),
            half => Text::from_format(format_args!("{} {half}", condition.time.as_str())),
        });
        let free = condition.and_then(|condition| condition.free_memory);
        let memory = free.map_or_else(Text::default, |bytes| match sight.language() {
            Language::English => Text::from_format(format_args!("{bytes} bytes free")),
            Language::Portuguese => Text::from_format(format_args!("{bytes} bytes livres")),
        });
        Self { level: say_level(sight.language(), sight.home().dolphin.level()), time, memory }
    }

    pub fn about<'a, O>(&'a self, sight: &Sight<'a, O>) -> About<'a> {
        let name = sight.condition().map(|condition| condition.name.as_str()).filter(|name| !name.is_empty());
        let marks = sight.marks();
        About {
            name: name.unwrap_or("Oxiflipper"),
            level: self.level.as_str(),
            time: self.time.as_str(),
            battery: sight.status(&marks).map(|status| status.battery).unwrap_or_default(),
            power: sight.say(if sight.is_on(Beside::FiveVolts) { ON } else { OFF }),
            memory: self.memory.as_str(),
        }
    }
}

pub fn say_level(language: Language, level: u8) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("Level {level}")),
        Language::Portuguese => Line::from_format(format_args!("Nível {level}")),
    }
}
