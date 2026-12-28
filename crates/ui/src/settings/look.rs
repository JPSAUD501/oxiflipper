// SPDX-License-Identifier: GPL-3.0-only

//! How the device looks, which the home screen, the lock and the light of the display go by. The pages that change it are
//! those of the area `look`.

use oxiflipper_design::{Style, Text};

use super::same;
use crate::{
    options,
    options::{Choice, Number, Rgb},
    words::{Both, common},
};

options! {
    #[derive(Clone)]
    pub struct Look on "look" {
        /// The name of its folder, and empty for the original. It has to be prepared before it counts, so a program asks for
        /// it with "look.use".
        pub theme: Text<64> = Text::default() => @person Both("Theme", "Tema"),
        pub menu: Menu = Menu::Tabs => Both("Menu", "Menu"),
        /// Of the animations, in percent.
        pub speed: Number<25, 300, 25> = Number::near(100) => Both("Speed", "Velocidade"),
        pub next: NextOne = NextOne::Due => Both("The next one", "A próxima"),
        /// Also the animations that are for another level and another mood.
        pub show_all: bool = false => Both("Show all", "Todas"),
        /// The person put a display with three color lights in the device. Without it the other ones do nothing.
        pub has_color: bool = false => Both("Color light", "Cor da luz"),
        pub light_1: Rgb = ORANGE => Both("Light 1", "Luz 1"),
        pub light_2: Rgb = ORANGE => Both("Light 2", "Luz 2"),
        pub light_3: Rgb = ORANGE => Both("Light 3", "Luz 3"),
        pub rainbow: Rainbow = Rainbow::Off => Both("Rainbow", "Arco-íris"),
        /// How far the rainbow goes at once, of a round of 256.
        pub step: Number<1, 25> = Number::near(5) => Both("Step", "Passo"),
        /// It goes through its colors, and along the three lights, the other way.
        pub reversed: bool = false => Both("Reverse", "Inverter"),
        pub every: Every = Every::Ms250 => Both("Every", "A cada"),
        /// Of the rainbow.
        pub strength: Number<1, 255> = Number::near(255) => Both("Strength", "Força"),
    }
}

/// The three lights begin with this one, as in Momentum.
const ORANGE: Rgb = Rgb([255, 69, 0]);

choices! {
    /// What the home screen leads to.
    Menu {
        /// Ours: the home screen has all of it. With each other one the home screen is the dolphin, and OK opens the menu.
        Tabs = "tabs" Both("Tabs", "Abas"),
        Dsi = "dsi" same("DSi"),
        List = "list" Both("List", "Lista"),
        Wii = "wii" same("Wii"),
        Ps4 = "ps4" same("PS4"),
        Vertical = "vertical" same("Vertical"),
        C64 = "c64" same("C64"),
        Compact = "compact" Both("Compact", "Compacto"),
        Mntm = "mntm" same("MNTM"),
        CoverFlow = "cover_flow" same("CoverFlow"),
    }

    /// When another animation takes the place of the one that plays.
    NextOne {
        /// After the time that its author gave it.
        Due = "due" Both("When it is due", "Na hora dela"),
        Never = "never" common::NEVER,
        Seconds15 = "15s" Both("In 15 s", "Em 15 s"),
        Seconds30 = "30s" Both("In 30 s", "Em 30 s"),
        Minute = "1min" Both("In 1 min", "Em 1 min"),
        Minutes2 = "2min" Both("In 2 min", "Em 2 min"),
        Minutes5 = "5min" Both("In 5 min", "Em 5 min"),
        Minutes10 = "10min" Both("In 10 min", "Em 10 min"),
        Minutes15 = "15min" Both("In 15 min", "Em 15 min"),
        Minutes30 = "30min" Both("In 30 min", "Em 30 min"),
        Hour = "1h" Both("In 1 h", "Em 1 h"),
        Hours2 = "2h" Both("In 2 h", "Em 2 h"),
        Hours6 = "6h" Both("In 6 h", "Em 6 h"),
        Hours12 = "12h" Both("In 12 h", "Em 12 h"),
        Hours24 = "24h" Both("In 24 h", "Em 24 h"),
    }

    Rainbow {
        Off = "off" Both("Off", "Desligado"),
        /// Each light is a part of the way ahead of the one before.
        Wave = "wave" Both("Wave", "Onda"),
        OneColor = "one_color" Both("One color", "Uma cor"),
    }

    /// How long the rainbow stays on a color.
    Every {
        Ms100 = "100ms" Both("0.1 s", "0,1 s"),
        Ms200 = "200ms" Both("0.2 s", "0,2 s"),
        Ms250 = "250ms" Both("0.25 s", "0,25 s"),
        Ms500 = "500ms" Both("0.5 s", "0,5 s"),
        Ms750 = "750ms" Both("0.75 s", "0,75 s"),
        Ms1000 = "1s" same("1 s"),
        Ms1250 = "1250ms" Both("1.25 s", "1,25 s"),
        Ms1500 = "1500ms" Both("1.5 s", "1,5 s"),
        Ms1750 = "1750ms" Both("1.75 s", "1,75 s"),
        Ms2000 = "2s" same("2 s"),
        Ms2500 = "2500ms" Both("2.5 s", "2,5 s"),
        Ms3000 = "3s" same("3 s"),
        Ms4000 = "4s" same("4 s"),
        Ms5000 = "5s" same("5 s"),
    }
}

impl Menu {
    /// There is none for who has the tabs.
    pub const fn style(self) -> Option<Style> {
        Some(match self {
            Self::Tabs => return None,
            Self::Dsi => Style::Dsi,
            Self::List => Style::List,
            Self::Wii => Style::Wii,
            Self::Ps4 => Style::Ps4,
            Self::Vertical => Style::Vertical,
            Self::C64 => Style::C64,
            Self::Compact => Style::Compact,
            Self::Mntm => Style::Mntm,
            Self::CoverFlow => Style::CoverFlow,
        })
    }
}

impl NextOne {
    /// There is none when the animation says it itself, or when it stays.
    pub const fn seconds(self) -> Option<u32> {
        Some(match self {
            Self::Due | Self::Never => return None,
            Self::Seconds15 => 15,
            Self::Seconds30 => 30,
            Self::Minute => 60,
            Self::Minutes2 => 2 * 60,
            Self::Minutes5 => 5 * 60,
            Self::Minutes10 => 10 * 60,
            Self::Minutes15 => 15 * 60,
            Self::Minutes30 => 30 * 60,
            Self::Hour => 3600,
            Self::Hours2 => 2 * 3600,
            Self::Hours6 => 6 * 3600,
            Self::Hours12 => 12 * 3600,
            Self::Hours24 => 24 * 3600,
        })
    }
}

impl Every {
    pub const fn milliseconds(self) -> u32 {
        match self {
            Self::Ms100 => 100,
            Self::Ms200 => 200,
            Self::Ms250 => 250,
            Self::Ms500 => 500,
            Self::Ms750 => 750,
            Self::Ms1000 => 1000,
            Self::Ms1250 => 1250,
            Self::Ms1500 => 1500,
            Self::Ms1750 => 1750,
            Self::Ms2000 => 2000,
            Self::Ms2500 => 2500,
            Self::Ms3000 => 3000,
            Self::Ms4000 => 4000,
            Self::Ms5000 => 5000,
        }
    }
}

impl Look {
    pub const fn lights(&self) -> [Rgb; 3] {
        [self.light_1, self.light_2, self.light_3]
    }

    pub const fn set_lights(&mut self, [one, two, three]: [Rgb; 3]) {
        (self.light_1, self.light_2, self.light_3) = (one, two, three);
    }
}
