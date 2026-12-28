// SPDX-License-Identifier: GPL-3.0-only

//! The keys that each program for meetings has, on each system.

use oxiflipper_hid::{Key, Modifiers};
use oxiflipper_ui::{Both, Choice, Stays};

use crate::{
    settings::System,
    work::{Held, Press},
};

pub const PROGRAM: Both = Both("Program", "Programa");
/// It goes for every program, after what that one needs.
pub const HELP: Both = Both(
    "Hold OK to talk and let go to stop. Up turns the microphone on or off and leaves it so. The computer does not tell \
     this device how the microphone is, so the top line goes by your presses. If it is wrong, press Down and then \
     Left. The window of the program has to be in front, except with \"global\".",
    "Segure OK para falar e solte para parar. Cima liga ou desliga o microfone e deixa assim. O computador não conta \
     para este aparelho como está o microfone, então a linha de cima segue o que você aperta. Se estiver errada, \
     aperte Baixo e depois Esq. A janela do programa tem que estar na frente, menos com \"global\".",
);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Program {
    /// The person did not say it yet.
    Unknown,
    GoogleMeet,
    MeetGlobal,
    Hangouts,
    Discord,
    FaceTime,
    Gather,
    Jamulus,
    Signal,
    Skype,
    SlackCall,
    SlackHuddle,
    TeamSpeak,
    Teams,
    Zoom,
    ZoomGlobal,
    Webex,
}

impl Choice for Program {
    const ALL: &'static [Self] = &[
        Self::Unknown,
        Self::GoogleMeet,
        Self::MeetGlobal,
        Self::Hangouts,
        Self::Discord,
        Self::FaceTime,
        Self::Gather,
        Self::Jamulus,
        Self::Signal,
        Self::Skype,
        Self::SlackCall,
        Self::SlackHuddle,
        Self::TeamSpeak,
        Self::Teams,
        Self::Zoom,
        Self::ZoomGlobal,
        Self::Webex,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::GoogleMeet => "google_meet",
            Self::MeetGlobal => "meet_global",
            Self::Hangouts => "hangouts",
            Self::Discord => "discord",
            Self::FaceTime => "facetime",
            Self::Gather => "gather",
            Self::Jamulus => "jamulus",
            Self::Signal => "signal",
            Self::Skype => "skype",
            Self::SlackCall => "slack_call",
            Self::SlackHuddle => "slack_huddle",
            Self::TeamSpeak => "teamspeak",
            Self::Teams => "teams",
            Self::Zoom => "zoom",
            Self::ZoomGlobal => "zoom_global",
            Self::Webex => "webex",
        }
    }

    fn words(self) -> Both {
        const fn name(name: &'static str) -> Both {
            Both(name, name)
        }
        match self {
            Self::Unknown => Both("Not chosen", "Não escolhido"),
            Self::GoogleMeet => name("Google Meet"),
            Self::MeetGlobal => name("Meet, global"),
            Self::Hangouts => name("Hangouts"),
            Self::Discord => name("Discord"),
            Self::FaceTime => name("FaceTime"),
            Self::Gather => name("Gather"),
            Self::Jamulus => name("Jamulus"),
            Self::Signal => name("Signal"),
            Self::Skype => name("Skype"),
            Self::SlackCall => name("Slack call"),
            Self::SlackHuddle => name("Slack huddle"),
            Self::TeamSpeak => name("TeamSpeak"),
            Self::Teams => name("Teams"),
            Self::Zoom => name("Zoom"),
            Self::ZoomGlobal => name("Zoom, global"),
            Self::Webex => name("Webex"),
        }
    }
}

/// What a program can be told.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Keys {
    Talk,
    Microphone,
    Camera,
    Hand,
}

type Chord = (Modifiers, Key);

/// What one program has on one system.
struct Has {
    /// None is for one whose microphone is only turned on and off: it is told twice, before and after.
    talk: Option<Chord>,
    microphone: Chord,
    camera: Option<Chord>,
    hand: Option<Chord>,
}

const NONE: Modifiers = Modifiers::NONE;

const fn both(one: Modifiers, other: Modifiers) -> Modifiers {
    Modifiers::new(one.bits() | other.bits())
}

const CTRL: Modifiers = Modifiers::LEFT_CTRL;
const SHIFT: Modifiers = Modifiers::LEFT_SHIFT;
const ALT: Modifiers = Modifiers::LEFT_ALT;
const COMMAND: Modifiers = Modifiers::LEFT_GUI;

const fn letter(letter: u8) -> Key {
    match Key::new(Key::A.usage() + letter - b'A') {
        Some(key) => key,
        None => Key::A,
    }
}

/// Of the row over the letters, 1 to 9.
const fn digit(digit: u8) -> Key {
    match Key::new(0x1E + digit - 1) {
        Some(key) => key,
        None => Key::A,
    }
}

/// None where the program has no keys. What goes up is always what went down, because both come from here.
fn has(program: Program, system: System) -> Option<Has> {
    let is_mac = system == System::Mac;
    // Many have Command on a Mac where the others have Ctrl.
    let main = if is_mac { COMMAND } else { CTRL };
    let shift = both(main, SHIFT);
    // Nobody presses all of these by hand, so no other program has them.
    let sides = |shift| {
        let two = if is_mac { both(COMMAND, Modifiers::RIGHT_GUI) } else { both(CTRL, Modifiers::RIGHT_CTRL) };
        both(both(two, Modifiers::RIGHT_ALT), shift)
    };
    let only = |microphone| Has { talk: None, microphone, camera: None, hand: None };
    Some(match program {
        Program::Unknown => return None,
        Program::GoogleMeet => Has {
            talk: Some((NONE, Key::SPACE)),
            microphone: (main, letter(b'D')),
            camera: Some((main, letter(b'E'))),
            hand: Some((both(main, if is_mac { CTRL } else { ALT }), letter(b'H'))),
        },
        Program::MeetGlobal if is_mac => {
            let global = both(COMMAND, CTRL);
            Has { camera: Some((global, digit(8))), hand: Some((global, digit(9))), ..only((global, digit(7))) }
        }
        Program::Hangouts => Has { camera: Some((main, letter(b'E'))), ..only((main, letter(b'D'))) },
        Program::Discord => Has { talk: Some((sides(SHIFT), letter(b'P'))), ..only((sides(SHIFT), letter(b'M'))) },
        Program::FaceTime if is_mac => only((shift, letter(b'M'))),
        Program::Gather => {
            Has { camera: Some((shift, letter(b'V'))), hand: Some((NONE, letter(b'H'))), ..only((shift, letter(b'A'))) }
        }
        Program::Jamulus => only((ALT, letter(b'M'))),
        Program::Signal => Has { camera: Some((SHIFT, letter(b'V'))), ..only((SHIFT, letter(b'M'))) },
        Program::Skype => {
            Has { camera: Some((shift, letter(b'K'))), ..only((if is_mac { shift } else { CTRL }, letter(b'M'))) }
        }
        Program::SlackCall => Has { camera: Some((NONE, letter(b'V'))), ..only((NONE, letter(b'M'))) },
        Program::SlackHuddle => only((shift, Key::SPACE)),
        Program::TeamSpeak => {
            let sides = sides(Modifiers::RIGHT_SHIFT);
            Has { talk: Some((sides, letter(b'P'))), ..only((sides, letter(b'M'))) }
        }
        Program::Teams => Has {
            talk: Some((if is_mac { ALT } else { CTRL }, Key::SPACE)),
            microphone: (shift, letter(b'M')),
            camera: Some((shift, letter(b'O'))),
            hand: Some((shift, letter(b'K'))),
        },
        Program::Zoom => {
            let zoom = if is_mac { shift } else { ALT };
            Has {
                talk: Some((NONE, Key::SPACE)),
                microphone: (zoom, letter(b'A')),
                camera: Some((zoom, letter(b'V'))),
                hand: Some((ALT, letter(b'Y'))),
            }
        }
        Program::ZoomGlobal if is_mac => {
            let global = both(both(COMMAND, Modifiers::RIGHT_ALT), SHIFT);
            Has {
                camera: Some((global, letter(b'U'))),
                hand: Some((global, letter(b'Y'))),
                ..only((global, letter(b'M')))
            }
        }
        Program::Webex => Has {
            camera: Some((both(CTRL, SHIFT), letter(b'V'))),
            hand: Some((both(main, Modifiers::RIGHT_SHIFT), letter(b'R'))),
            ..only((if is_mac { shift } else { CTRL }, letter(b'M')))
        },
        Program::MeetGlobal | Program::FaceTime | Program::ZoomGlobal => return None,
    })
}

impl Program {
    /// Those that have keys on this system.
    pub fn on(system: System) -> impl Iterator<Item = Self> + Clone {
        Self::ALL.iter().copied().filter(move |program| has(*program, system).is_some())
    }

    pub fn is_on(self, system: System) -> bool {
        has(self, system).is_some()
    }

    /// What tells the program this, and how. There is none for what it does not have.
    pub fn press(self, keys: Keys, system: System) -> Option<(Press, Held)> {
        let has = has(self, system)?;
        let (chord, how) = match keys {
            Keys::Talk => has.talk.map_or((has.microphone, Held::Twice), |talk| (talk, Held::Down)),
            Keys::Microphone => (has.microphone, Held::Down),
            Keys::Camera => (has.camera?, Held::Down),
            Keys::Hand => (has.hand?, Held::Down),
        };
        Some((Press::Keys(chord.0, chord.1), how))
    }

    /// What has to be done in the program before its keys work.
    pub const fn help(self) -> Option<Both> {
        Some(match self {
            Self::GoogleMeet => Both(
                "In a call: More options, Settings, Audio, turn on Push to talk. If a screen reader is on in Windows, \
                 Space does something else.",
                "Na chamada: Mais opções, Configurações, Áudio, ligue Aperte para falar. Com um leitor de tela no \
                 Windows, o Espaço faz outra coisa.",
            ),
            Self::MeetGlobal => Both(
                "1. In Chrome, install the extension \"Google Meet - Global Shortcuts\".\n2. Open \
                 chrome://extensions/shortcuts.\n3. Microphone: Cmd+Ctrl+7. Camera: Cmd+Ctrl+8. Hand: Cmd+Ctrl+9. \
                 Choose Global for each.",
                "1. No Chrome, instale a extensão \"Google Meet - Global Shortcuts\".\n2. Abra \
                 chrome://extensions/shortcuts.\n3. Microfone: Cmd+Ctrl+7. Câmera: Cmd+Ctrl+8. Mão: Cmd+Ctrl+9. \
                 Escolha Global em cada um.",
            ),
            Self::Discord => Both(
                "1. User settings, Voice and video, Input mode: Push to talk.\n2. Under Shortcut, record it, and hold \
                 OK here.\n3. Under Keybinds, add Toggle mute, and press Up here.",
                "1. Configurações de usuário, Voz e vídeo, Modo de entrada: Aperte para falar.\n2. Em Atalho, grave e \
                 segure OK aqui.\n3. Em Teclas de atalho, adicione Silenciar e aperte Cima aqui.",
            ),
            Self::TeamSpeak => Both(
                "In the settings of TeamSpeak, under Hotkeys, add Push to talk and hold OK here. Then add Toggle mute \
                 and press Up here.",
                "Nas configurações do TeamSpeak, em Teclas de atalho, adicione Aperte para falar e segure OK aqui. \
                 Depois adicione Silenciar e aperte Cima aqui.",
            ),
            Self::Teams => Both(
                "Settings, Privacy: turn on Keyboard shortcut to unmute.",
                "Configurações, Privacidade: ligue o Atalho de teclado para ativar o som.",
            ),
            Self::ZoomGlobal => Both(
                "1. Settings, Keyboard shortcuts.\n2. Mute: choose Edit, and press Up here.\n3. Mark Global.\n4. Do \
                 the same for video with Right, and for the hand with Left.",
                "1. Configurações, Atalhos de teclado.\n2. Mudo: escolha Editar e aperte Cima aqui.\n3. Marque \
                 Global.\n4. Faça o mesmo para o vídeo com Dir. e para a mão com Esq.",
            ),
            _ => return None,
        })
    }
}
