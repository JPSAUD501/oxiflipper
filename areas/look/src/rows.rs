// SPDX-License-Identifier: GPL-3.0-only

//! The lists of settings: which rows there are, and what Left, Right and OK change on each.

use oxiflipper_design::{Key, Text};
use oxiflipper_ui::{
    Both, Choice, Target,
    options::{Number, Rgb},
    settings,
    settings::Rainbow,
    words::common,
};

use crate::words::{
    ALL_THREE, ANIMATIONS, COLORS, DOLPHIN, EACH, EVERY, INSTALLED, LIGHT, LOOK, MENU, NEXT, RAINBOW, REVERSED,
    SHOW_ALL, SPEED, STEP, STRENGTH, THEME, TOP_BAR,
};

/// A screen with settings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    First,
    Animations,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item {
    Theme,
    Menu,
    Animations,
    Dolphin,
    TopBar,
    Light,
    Speed,
    Next,
    ShowAll,
    Installed,
    Color(Which),
    Rainbow,
    Step,
    /// The rainbow goes the other way.
    Reversed,
    Every,
    Strength,
    Favorite,
}

impl Page {
    /// Its name, as an entry of the card and as a screen.
    pub const fn name(self) -> &'static str {
        match self {
            Self::First => "",
            Self::Animations => "animations",
            Self::Light => "light",
        }
    }

    pub const fn title(self) -> Both {
        match self {
            Self::First => LOOK,
            Self::Animations => ANIMATIONS,
            Self::Light => LIGHT,
        }
    }

    /// What its row "Favorite" marks.
    pub fn target(self) -> Target {
        Target::Place(Text::of(match self {
            Self::First => "look",
            Self::Animations => "look.animations",
            Self::Light => "look.light",
        }))
    }

    pub const fn items(self, look: &settings::Look) -> &'static [Item] {
        const LIGHT: [Item; 11] = [
            Item::Installed,
            Item::Color(Which::All),
            Item::Color(Which::One(0)),
            Item::Color(Which::One(1)),
            Item::Color(Which::One(2)),
            Item::Rainbow,
            Item::Step,
            Item::Reversed,
            Item::Every,
            Item::Strength,
            Item::Favorite,
        ];
        const STILL: [Item; 7] = [LIGHT[0], LIGHT[1], LIGHT[2], LIGHT[3], LIGHT[4], LIGHT[5], LIGHT[10]];
        match self {
            Self::First => &[
                Item::Theme,
                Item::Menu,
                Item::Animations,
                Item::Dolphin,
                Item::TopBar,
                Item::Light,
                Item::Favorite,
            ],
            Self::Animations => &[Item::Speed, Item::Next, Item::ShowAll, Item::Favorite],
            // Rows that do nothing are not there.
            Self::Light if !look.has_color => &[Item::Installed, Item::Favorite],
            Self::Light if matches!(look.rainbow, Rainbow::Off) => &STILL,
            Self::Light => &LIGHT,
        }
    }

    pub fn row(self, item: Item, look: &settings::Look) -> usize {
        self.items(look).iter().position(|other| *other == item).unwrap_or(0)
    }
}

impl Item {
    pub const fn words(self) -> Both {
        match self {
            Self::Theme => THEME,
            Self::Menu => MENU,
            Self::Animations => ANIMATIONS,
            Self::Dolphin => DOLPHIN,
            Self::TopBar => TOP_BAR,
            Self::Light => LIGHT,
            Self::Speed => SPEED,
            Self::Next => NEXT,
            Self::ShowAll => SHOW_ALL,
            Self::Installed => INSTALLED,
            Self::Color(Which::All) => ALL_THREE,
            Self::Color(Which::One(at)) => EACH[at],
            Self::Rainbow => RAINBOW,
            Self::Step => STEP,
            Self::Reversed => REVERSED,
            Self::Every => EVERY,
            Self::Strength => STRENGTH,
            Self::Favorite => common::IN_FAVORITES,
        }
    }

    /// The same where a row held upright has no room for more than one word beside its value.
    pub const fn short(self) -> Both {
        match self {
            Self::Favorite => common::FAVORITE,
            Self::ShowAll => Both("All", "Todas"),
            Self::TopBar => Both("Top bar", "Barra"),
            _ => self.words(),
        }
    }

    /// The next value to the side of this key. Says whether it has one there. `is_new` is whether the key went down now:
    /// then it goes round at the ends, and one that stays down stops there.
    pub fn turn(self, look: &mut settings::Look, key: Key, is_new: bool) -> bool {
        match self {
            Self::Speed => look.speed = near(look.speed, key, is_new),
            Self::Next => look.next = beside(look.next, key, is_new),
            Self::Rainbow => look.rainbow = beside(look.rainbow, key, is_new),
            Self::Step => look.step = near(look.step, key, is_new),
            Self::Every => look.every = beside(look.every, key, is_new),
            Self::Theme
            | Self::Menu
            | Self::Animations
            | Self::Dolphin
            | Self::TopBar
            | Self::Light
            | Self::ShowAll
            | Self::Installed
            | Self::Color(_)
            | Self::Reversed
            | Self::Strength
            | Self::Favorite => return false,
        }
        true
    }
}

fn beside<C: Choice>(now: C, key: Key, is_new: bool) -> C {
    let last = C::ALL.len() - 1;
    let at = C::ALL.iter().position(|choice| *choice == now).unwrap_or(0);
    C::ALL[match key {
        Key::Left if at == 0 => {
            if is_new {
                last
            } else {
                0
            }
        }
        Key::Left => at - 1,
        _ if at == last => {
            if is_new {
                0
            } else {
                last
            }
        }
        _ => at + 1,
    }]
}

fn near<const LEAST: i32, const MOST: i32, const STEP: i32>(
    now: Number<LEAST, MOST, STEP>,
    key: Key,
    is_new: bool,
) -> Number<LEAST, MOST, STEP> {
    let (steps, other_end) = if key == Key::Left { (-1, MOST) } else { (1, LEAST) };
    match now.step(steps) {
        next if next == now && is_new => Number::near(other_end),
        next => next,
    }
}

/// Which of the three lights a color is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Which {
    All,
    One(usize),
}

impl Which {
    /// There is none when they are not all the same.
    pub fn color(self, look: &settings::Look) -> Option<Rgb> {
        let lights = look.lights();
        match self {
            Self::All => lights.iter().all(|color| *color == lights[0]).then_some(lights[0]),
            Self::One(at) => lights.get(at).copied(),
        }
    }

    pub fn with(self, mut lights: [Rgb; 3], color: Rgb) -> [Rgb; 3] {
        match self {
            Self::All => lights = [color; 3],
            Self::One(at) => lights.iter_mut().skip(at).take(1).for_each(|light| *light = color),
        }
        lights
    }

    /// The row of the color that it has now, or that the first one has. One without a name is "Other", which comes last.
    pub fn row(self, look: &settings::Look) -> usize {
        let color = self.color(look).unwrap_or(look.light_1);
        COLORS.iter().position(|(other, _)| *other == color).unwrap_or(COLORS.len())
    }
}
