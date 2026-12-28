// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Icon, Line};
use oxiflipper_ui::{Both, Choice, Language, Stays, settings::Units};

/// How the person has the names that we have words for.
#[derive(Clone, Copy)]
pub struct Reader {
    pub language: Language,
    pub units: Units,
}

impl Reader {
    /// Remotes and files have degrees Celsius.
    pub const fn degrees(self, celsius: u8) -> u16 {
        // One of the summer has no room in a byte once it is multiplied.
        let celsius = celsius as u16;
        match self.units {
            Units::Metric => celsius,
            Units::Imperial => (celsius * 9 + 2) / 5 + 32,
        }
    }
}

/// A button that many remotes have, so that we know what to call it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Button {
    Power,
    VolumeUp,
    VolumeDown,
    Mute,
    ChannelUp,
    ChannelDown,
    Ok,
    Up,
    Down,
    Left,
    Right,
    Menu,
    Back,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    Forward,
    Rewind,
    Input,
    Exit,
    Eject,
    Subtitles,
    TurnOn,
    TurnOff,
    /// Of an air conditioner, whose remote has another name for it.
    Off,
    LightUp,
    LightDown,
    Red,
    Green,
    Blue,
    White,
    SpeedUp,
    SpeedDown,
    Swing,
    Mode,
    Timer,
    Coldest,
    Cool,
    Hottest,
    Heat,
    Dry,
}

impl Button {
    /// Those of a TV come first, in the order that upstream asks for them.
    pub const ALL: [Self; 43] = [
        Self::Power,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::Mute,
        Self::ChannelUp,
        Self::ChannelDown,
        Self::Ok,
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Menu,
        Self::Back,
        Self::Play,
        Self::Pause,
        Self::Stop,
        Self::Next,
        Self::Previous,
        Self::Forward,
        Self::Rewind,
        Self::Input,
        Self::Exit,
        Self::Eject,
        Self::Subtitles,
        Self::TurnOn,
        Self::TurnOff,
        Self::Off,
        Self::LightUp,
        Self::LightDown,
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::White,
        Self::SpeedUp,
        Self::SpeedDown,
        Self::Swing,
        Self::Mode,
        Self::Timer,
        Self::Coldest,
        Self::Cool,
        Self::Hottest,
        Self::Heat,
        Self::Dry,
    ];
    /// How many of them a TV has, which is the most that any [`Kind`] asks for.
    pub const OF_TV: usize = 24;

    pub const ARROWS: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    /// The names that files have for it, which are those of upstream and of the libraries that people share. The first is
    /// the one that we save.
    const fn names(self) -> &'static [&'static str] {
        match self {
            Self::Power => &["Power"],
            Self::VolumeUp => &["Vol_up", "Vol+"],
            Self::VolumeDown => &["Vol_dn", "Vol-"],
            Self::Mute => &["Mute"],
            Self::ChannelUp => &["Ch_next", "Ch_up", "Channel_up", "Ch+"],
            Self::ChannelDown => &["Ch_prev", "Ch_dn", "Channel_dn", "Ch-"],
            Self::Ok => &["Ok", "Select"],
            Self::Up => &["Up"],
            Self::Down => &["Down"],
            Self::Left => &["Left"],
            Self::Right => &["Right"],
            Self::Menu => &["Menu"],
            Self::Back => &["Back", "Return"],
            Self::Play => &["Play"],
            Self::Pause => &["Pause"],
            Self::Stop => &["Stop"],
            Self::Next => &["Next"],
            Self::Previous => &["Prev"],
            Self::Forward => &["Fast_fo", "FF", "Forward"],
            Self::Rewind => &["Fast_ba", "Rew", "Rewind"],
            Self::Input => &["Input", "Source"],
            Self::Exit => &["Exit"],
            Self::Eject => &["Eject"],
            Self::Subtitles => &["Subtitle"],
            Self::TurnOn => &["Power_on"],
            Self::TurnOff => &["Power_off"],
            Self::Off => &["Off"],
            Self::LightUp => &["Brightness_up"],
            Self::LightDown => &["Brightness_dn"],
            Self::Red => &["Red"],
            Self::Green => &["Green"],
            Self::Blue => &["Blue"],
            Self::White => &["White"],
            Self::SpeedUp => &["Speed_up"],
            Self::SpeedDown => &["Speed_dn"],
            Self::Swing => &["Rotate"],
            Self::Mode => &["Mode"],
            Self::Timer => &["Timer"],
            Self::Coldest => &["Cool_hi"],
            Self::Cool => &["Cool_lo"],
            Self::Hottest => &["Heat_hi"],
            Self::Heat => &["Heat_lo"],
            Self::Dry => &["Dh"],
        }
    }

    pub const fn name(self) -> &'static str {
        self.names()[0]
    }

    pub const fn words(self) -> Both {
        match self {
            Self::Power => Both("Power", "Liga/desl."),
            Self::VolumeUp => Both("Volume +", "Volume +"),
            Self::VolumeDown => Both("Volume −", "Volume −"),
            Self::Mute => Both("Mute", "Mudo"),
            Self::ChannelUp => Both("CH +", "Canal +"),
            Self::ChannelDown => Both("CH −", "Canal −"),
            Self::Ok => Both("OK", "OK"),
            Self::Up => Both("Up", "Cima"),
            Self::Down => Both("Down", "Baixo"),
            Self::Left => Both("Left", "Esquerda"),
            Self::Right => Both("Right", "Direita"),
            Self::Menu => Both("Menu", "Menu"),
            Self::Back => Both("Back", "Voltar"),
            Self::Play => Both("Play", "Tocar"),
            Self::Pause => Both("Pause", "Pausar"),
            Self::Stop => Both("Stop", "Parar"),
            Self::Next => Both("Next", "Próxima"),
            Self::Previous => Both("Previous", "Anterior"),
            Self::Forward => Both("Forward", "Avançar"),
            Self::Rewind => Both("Rewind", "Rebobinar"),
            Self::Input => Both("Input", "Fonte"),
            Self::Exit => Both("Exit", "Sair"),
            Self::Eject => Both("Eject", "Ejetar"),
            Self::Subtitles => Both("Subtitles", "Legenda"),
            Self::TurnOn => Both("Turn on", "Ligar"),
            Self::TurnOff | Self::Off => Both("Turn off", "Desligar"),
            Self::LightUp => Both("Light +", "Luz +"),
            Self::LightDown => Both("Light −", "Luz −"),
            Self::Red => Both("Red", "Vermelho"),
            Self::Green => Both("Green", "Verde"),
            Self::Blue => Both("Blue", "Azul"),
            Self::White => Both("White", "Branco"),
            Self::SpeedUp => Both("Speed +", "Veloc. +"),
            Self::SpeedDown => Both("Speed −", "Veloc. −"),
            Self::Swing => Both("Swing", "Girar"),
            Self::Mode => Both("Mode", "Modo"),
            Self::Timer => Both("Timer", "Timer"),
            Self::Coldest => Both("Coldest", "Frio máx."),
            Self::Cool => Both("Cool", "Frio"),
            Self::Hottest => Both("Hottest", "Calor máx."),
            Self::Heat => Both("Heat", "Calor"),
            Self::Dry => Both("Dry", "Seco"),
        }
    }

    /// Its words, with the temperature when it is for one.
    pub fn say(self, reader: Reader) -> Line {
        let words = self.words().of(reader.language);
        match self {
            // The one that these names are for in the libraries of upstream.
            Self::Cool | Self::Heat => Line::from_format(format_args!("{words} {}°", reader.degrees(23))),
            _ => Line::of(words),
        }
    }

    /// Whether it turns an air conditioner on or off. None when nobody can say.
    pub const fn turns_on(self) -> Option<bool> {
        match self {
            Self::Off | Self::TurnOff => Some(false),
            Self::TurnOn | Self::Coldest | Self::Cool | Self::Hottest | Self::Heat | Self::Dry => Some(true),
            _ => None,
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|button| button.names().iter().any(|own| own.eq_ignore_ascii_case(name)))
    }
}

/// Some of the buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Buttons(u64);

impl Buttons {
    pub const fn with(self, button: Button) -> Self {
        Self(self.0 | 1 << button as u32)
    }

    pub const fn has(self, button: Button) -> bool {
        self.0 & 1 << button as u32 != 0
    }

    const fn shared(self, other: Self) -> u32 {
        (self.0 & other.0).count_ones()
    }
}

/// What an air conditioner is told to do. Each signal of its remote says all of it, so each one is a button.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Climate {
    pub mode: Mode,
    /// In degrees Celsius, as remotes have them.
    pub degrees: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Mode {
    Cool,
    Heat,
    Dry,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Cool, Self::Heat, Self::Dry];

    const fn name(self) -> &'static str {
        match self {
            Self::Cool => "Cool",
            Self::Heat => "Heat",
            Self::Dry => "Dry",
        }
    }

    pub const fn words(self) -> Both {
        match self {
            Self::Cool => Both("Cool", "Frio"),
            Self::Heat => Both("Heat", "Quente"),
            Self::Dry => Both("Dry", "Seco"),
        }
    }
}

impl Climate {
    /// Reads "Cool_19".
    pub fn named(name: &str) -> Option<Self> {
        let (mode, degrees) = name.split_once('_')?;
        let mode = Mode::ALL.into_iter().find(|own| own.name().eq_ignore_ascii_case(mode))?;
        let degrees = degrees.parse().ok().filter(|degrees| (1..=31).contains(degrees))?;
        Some(Self { mode, degrees })
    }

    pub fn name(self) -> Line {
        Line::from_format(format_args!("{}_{}", self.mode.name(), self.degrees))
    }

    pub fn say(self, reader: Reader) -> Line {
        let mode = match self.mode {
            Mode::Cool => Both("Cool", "Frio"),
            Mode::Heat => Both("Heat", "Calor"),
            Mode::Dry => Both("Dry", "Seco"),
        };
        Line::from_format(format_args!("{} {}°", mode.of(reader.language), reader.degrees(self.degrees)))
    }
}

/// Some of the climates.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Climates([u32; Mode::ALL.len()]);

impl Climates {
    pub fn add(&mut self, climate: Climate) {
        self.0[climate.mode as usize] |= 1 << climate.degrees;
    }

    pub const fn has(&self, climate: Climate) -> bool {
        self.0[climate.mode as usize] & 1 << climate.degrees != 0
    }

    /// Those that a person would teach next: one degree away from what is there. 23° is what the first ones ask for.
    pub fn next(self) -> impl Iterator<Item = Climate> {
        let [cool, heat, _] = self.0;
        [(Mode::Cool, cool), (Mode::Heat, heat)].into_iter().flat_map(|(mode, there)| {
            let near = there | 1 << 23;
            let free = (near << 1 | near >> 1 | 1 << 23) & !there;
            (16..=31).filter(move |degrees| free >> degrees & 1 != 0).map(move |degrees| Climate { mode, degrees })
        })
    }
}

/// What a remote is for, which says the buttons that it should have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Kind {
    Tv,
    Sound,
    Air,
    Lights,
    Fan,
    Player,
    Projector,
    Any,
}

impl Choice for Kind {
    const ALL: &'static [Self] =
        &[Self::Tv, Self::Sound, Self::Air, Self::Lights, Self::Fan, Self::Player, Self::Projector, Self::Any];

    fn key(self) -> &'static str {
        match self {
            Self::Tv => "tv",
            Self::Sound => "sound",
            Self::Air => "air",
            Self::Lights => "lights",
            Self::Fan => "fan",
            Self::Player => "player",
            Self::Projector => "projector",
            Self::Any => "any",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Tv => Both("TV", "TV"),
            Self::Sound => Both("Sound", "Som"),
            Self::Air => Both("Air cond.", "Ar-condic."),
            Self::Lights => Both("LED lights", "Luz LED"),
            Self::Fan => Both("Fan", "Ventilador"),
            Self::Player => Both("Blu-ray/DVD", "Blu-ray/DVD"),
            Self::Projector => Both("Projector", "Projetor"),
            Self::Any => Both("Any remote", "Qualquer"),
        }
    }
}

impl Kind {
    pub const fn asks_for(self) -> &'static [Button] {
        use Button::*;
        match self {
            Self::Tv => Button::ALL.split_at(Button::OF_TV).0,
            Self::Sound => &[Power, VolumeUp, VolumeDown, Mute, Play, Pause, Next, Previous, Input],
            Self::Air => &[Off, Coldest, Cool, Hottest, Heat, Dry],
            Self::Lights => &[TurnOn, TurnOff, LightUp, LightDown, Red, Green, Blue, White],
            Self::Fan => &[Power, SpeedUp, SpeedDown, Swing, Mode, Timer],
            Self::Player => &[Power, Eject, Play, Pause, Forward, Rewind, Up, Down, Left, Right, Ok, Subtitles],
            Self::Projector => {
                &[Power, VolumeUp, VolumeDown, Mute, Play, Pause, Input, Menu, Up, Down, Left, Right, Ok]
            }
            Self::Any => &[],
        }
    }

    /// The one that these buttons are most like, or none of them.
    pub fn like(buttons: Buttons) -> Self {
        let shared = |kind: Self| {
            let asked = kind.asks_for().iter().fold(Buttons::default(), |all, button| all.with(*button));
            // Of two that have as many of them, the one that asks for less.
            (asked.shared(buttons), usize::MAX - kind.asks_for().len())
        };
        let best = Self::ALL.iter().copied().max_by_key(|kind| shared(*kind));
        best.filter(|kind| shared(*kind).0 > 0).unwrap_or(Self::Any)
    }

    pub const fn icon(self) -> Icon {
        match self {
            Self::Tv | Self::Projector => Icon::Tv,
            Self::Sound => Icon::Sound,
            Self::Air | Self::Fan => Icon::Air,
            Self::Lights => Icon::Light,
            Self::Player => Icon::Play,
            Self::Any => Icon::Remote,
        }
    }

    /// What the name of a new file begins with, so only what a card takes.
    pub const fn file(self) -> Both {
        match self {
            Self::Tv => Both("TV", "TV"),
            Self::Sound => Both("Sound", "Som"),
            Self::Air => Both("Air", "Ar"),
            Self::Lights => Both("LED", "LED"),
            Self::Fan => Both("Fan", "Ventilador"),
            Self::Player => Both("Blu-ray", "Blu-ray"),
            Self::Projector => Both("Projector", "Projetor"),
            Self::Any => Both("Remote", "Controle"),
        }
    }
}
