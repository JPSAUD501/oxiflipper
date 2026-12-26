// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ui::Stays;
use oxiflipper_ui::{Both, Choice};

/// A button that many remotes have, so that we know what to call it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
}

impl Button {
    /// In the order that upstream asks for them.
    pub const ALL: [Self; 24] = [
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
    ];

    pub const ARROWS: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    /// The names that files have for it, which are those of upstream and of the libraries that people share. The first is
    /// the one that we save.
    const fn names(self) -> &'static [&'static str] {
        match self {
            Self::Power => &["Power"],
            Self::VolumeUp => &["Vol_up"],
            Self::VolumeDown => &["Vol_dn"],
            Self::Mute => &["Mute"],
            Self::ChannelUp => &["Ch_next", "Ch_up", "Channel_up"],
            Self::ChannelDown => &["Ch_prev", "Ch_dn", "Channel_dn"],
            Self::Ok => &["Ok"],
            Self::Up => &["Up"],
            Self::Down => &["Down"],
            Self::Left => &["Left"],
            Self::Right => &["Right"],
            Self::Menu => &["Menu"],
            Self::Back => &["Back"],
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
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|button| button.names().iter().any(|own| own.eq_ignore_ascii_case(name)))
    }
}

/// What a remote is for, which says the buttons that it should have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Kind {
    Tv,
    Sound,
    Projector,
    Any,
}

impl Choice for Kind {
    const ALL: &'static [Self] = &[Self::Tv, Self::Sound, Self::Projector, Self::Any];

    fn key(self) -> &'static str {
        match self {
            Self::Tv => "tv",
            Self::Sound => "sound",
            Self::Projector => "projector",
            Self::Any => "any",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Tv => Both("TV", "TV"),
            Self::Sound => Both("Sound", "Som"),
            Self::Projector => Both("Projector", "Projetor"),
            Self::Any => Both("Any remote", "Qualquer"),
        }
    }
}

impl Kind {
    pub const fn asks_for(self) -> &'static [Button] {
        use Button::*;
        match self {
            Self::Tv => &Button::ALL,
            Self::Sound => &[Power, VolumeUp, VolumeDown, Mute, Play, Pause, Next, Previous, Input],
            Self::Projector => {
                &[Power, VolumeUp, VolumeDown, Mute, Play, Pause, Input, Menu, Up, Down, Left, Right, Ok]
            }
            Self::Any => &[],
        }
    }
}
