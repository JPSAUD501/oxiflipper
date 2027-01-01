// SPDX-License-Identifier: GPL-3.0-only

//! What the screens say, and the names of the colors.

use oxiflipper_design::Commands;
use oxiflipper_ui::{Both, Language, options::Rgb};

use crate::Why;

pub(crate) const LOOK: Both = Both("Look", "Visual");
pub(crate) const THEME: Both = Both("Theme", "Tema");
pub(crate) const ORIGINAL: Both = Both("Original", "Original");
pub(crate) const MENU: Both = Both("Menu", "Menu");
pub(crate) const ANIMATIONS: Both = Both("Animations", "Animações");
pub(crate) const DOLPHIN: Both = Both("Dolphin", "Golfinho");
pub(crate) const TOP_BAR: Both = Both("Top bar", "Barra do topo");
pub(crate) const LIGHT: Both = Both("Color light", "Cor da luz");
pub(crate) const NO_ROOM: Both = Both("No room for more", "Não cabem mais");
pub(crate) const HUNDRED: Both = Both("100 favorites are the most", "O máximo são 100 favoritos");

pub(crate) const READING: Both = Both("Reading the card", "Lendo o cartão");
pub(crate) const ADD: Both = Both("Add", "Adicionar");
pub(crate) const PUT_IT: Both = Both("Put it on the card", "Ponha no cartão");
pub(crate) const IN_FOLDER: Both =
    Both("On a computer, copy the theme to asset_packs", "No computador, copie o tema para\nasset_packs");
pub(crate) const GOT_IT: Both = Both("Got it", "Entendi");
pub(crate) const THEMES_ON_IT: Both = Both("Themes come on it", "Os temas vêm nele");

pub(crate) const GETTING_READY: Both = Both("Getting ready", "Preparando");
pub(crate) const LOOKING: Both = Both("Checking", "Conferindo");
pub(crate) const IN_USE: Both = Both("In use", "Em uso");
pub(crate) const NOT_USED: Both = Both("Not used", "Não deu para usar");
pub(crate) const NOT_READ: Both = Both("Not read", "Não leu");
pub(crate) const NOTHING: Both = Both("It is not a theme", "Não é um tema");
pub(crate) const GONE: Both = Both("It is not on the card any more", "Ele saiu do cartão");
pub(crate) const DAMAGED: Both = Both("A file of it is damaged", "Tem defeito");
pub(crate) const NOT_KEPT: Both = Both("The device did not keep it", "Não guardou");
pub(crate) const CARD_IN_USE: Both = Both("Card in use", "Cartão em uso");
/// What puts it in use is one of the pieces of the firmware.
pub(crate) const PART_MISSING: Both = Both("A part is not on the SD card", "Falta uma parte no cartão SD");

pub(crate) const UNUSED: Both = Both("Unused", "Sem uso");
pub(crate) const MORE_LEFT: Both = Both("And more", "E mais");
pub(crate) const LETTERS: Both = Both("Letters", "Letras");
pub(crate) const ICONS: Both = Both("Icons", "Ícones");

pub(crate) const SPEED: Both = Both("Speed", "Velocidade");
pub(crate) const NEXT: Both = Both("Change", "Trocar");
pub(crate) const SHOW_ALL: Both = Both("Show all", "Mostrar todas");

pub(crate) const INSTALLED: Both = Both("Installed", "Instalada");
pub(crate) const ALL_THREE: Both = Both("All three", "As três");
pub(crate) const EACH: [Both; 3] = [Both("Light 1", "Luz 1"), Both("Light 2", "Luz 2"), Both("Light 3", "Luz 3")];
pub(crate) const DIFFERENT: Both = Both("Different", "Diferentes");
pub(crate) const RAINBOW: Both = Both("Rainbow", "Arco-íris");
pub(crate) const STEP: Both = Both("Step", "Passo");
pub(crate) const REVERSED: Both = Both("Reverse", "Inverter");
pub(crate) const EVERY: Both = Both("Every", "A cada");
pub(crate) const STRENGTH: Both = Both("Strength", "Força");
pub(crate) const FROM_TO: Both = Both("From 1 to 255", "De 1 a 255");

pub(crate) const IS_IT_THERE: Both = Both("Is the board installed?", "A placa está instalada?");
pub(crate) const TAKES_PIN: Both = Both("With it, the device stops vibrating", "Com ela, o aparelho para de vibrar");
pub(crate) const TURN_ON: Both = Both("Turn on", "Ligar");

pub(crate) const COLOR: Both = Both("Color", "Cor");
pub(crate) const OTHER: Both = Both("Other", "Outra");
pub(crate) const CODE: Both = Both("Color, as RRGGBB", "Cor, em RRGGBB");

impl Why {
    pub(crate) const fn words(self) -> Both {
        match self {
            Self::TooBig => Both("Too big", "Não cabe"),
            Self::CutShort => Both("Cut short", "Incompleto"),
            Self::WrongSize => Both("Wrong size", "Tam. errado"),
            Self::Missing => Both("Missing", "Falta"),
            Self::NotAFont => Both("Not a font", "Não é fonte"),
            Self::Damaged => Both("Damaged", "Com defeito"),
        }
    }
}

pub(crate) const fn commands(language: Language) -> Commands<'static> {
    Commands {
        save: Both("Save", "Salvar").of(language),
        space: Both("Space", "Espaço").of(language),
        erase: Both("Delete", "Apagar").of(language),
        all: Both("All", "Tudo").of(language),
        taken: "",
    }
}

/// The colors of Momentum, in its order, each with its value there. Its "White" was the last one, which is a pink.
pub(crate) const COLORS: [(Rgb, Both); 20] = [
    (Rgb([0x00, 0x00, 0x00]), Both("Off", "Desligado")),
    (Rgb([0xFF, 0x45, 0x00]), Both("Orange", "Laranja")),
    (Rgb([0xFF, 0x00, 0x00]), Both("Red", "Vermelho")),
    (Rgb([0x80, 0x00, 0x00]), Both("Maroon", "Vinho")),
    (Rgb([0xFF, 0xFF, 0x00]), Both("Yellow", "Amarelo")),
    (Rgb([0x80, 0x80, 0x00]), Both("Olive", "Oliva")),
    (Rgb([0x00, 0xFF, 0x00]), Both("Lime", "Lima")),
    (Rgb([0x00, 0x80, 0x00]), Both("Green", "Verde")),
    (Rgb([0x00, 0xFF, 0x7F]), Both("Aqua", "Água")),
    (Rgb([0x00, 0xD2, 0xD2]), Both("Cyan", "Ciano")),
    (Rgb([0x00, 0x7F, 0xFF]), Both("Azure", "Celeste")),
    (Rgb([0x00, 0x80, 0x80]), Both("Teal", "Petróleo")),
    (Rgb([0x00, 0x00, 0xFF]), Both("Blue", "Azul")),
    (Rgb([0x00, 0x00, 0x80]), Both("Navy", "Marinho")),
    (Rgb([0x80, 0x00, 0x80]), Both("Purple", "Roxo")),
    (Rgb([0xFF, 0x00, 0xFF]), Both("Fuchsia", "Fúcsia")),
    (Rgb([0xAD, 0x1F, 0xAD]), Both("Pink", "Rosa")),
    (Rgb([0xA5, 0x2A, 0x2A]), Both("Brown", "Marrom")),
    (Rgb([0xFF, 0xFF, 0xFF]), Both("White", "Branco")),
    (Rgb([0xFF, 0xC0, 0xCB]), Both("Light pink", "Rosa claro")),
];
