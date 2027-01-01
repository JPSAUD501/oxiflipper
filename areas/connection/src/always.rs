// SPDX-License-Identifier: GPL-3.0-only

//! What comes by itself says this, whether there is a card or not. So these words are in the firmware, and
//! [the others](crate::words) come with the pages.

use oxiflipper_design::Text;
use oxiflipper_ui::{
    Both, Language,
    words::{Spoken, common},
};

oxiflipper_ui::words! {
    pub(crate) enum Always {
        KEEP = common::KEEP,
        STOP = common::STOP,
        NO = common::NO,
        ALLOW = common::ALLOW,
        ALLOWED = common::ALLOWED,
        OPEN = common::OPEN,
        CLOSE = common::CLOSE,
        GOT_IT = common::GOT_IT,
        NEW_DEVICE = Both("New device", "Novo aparelho"),
        TYPE_IT = Both("Type it there", "Digite lá"),
        ON_THE_PHONE = Both("On the phone or PC", "No celular ou PC"),
        CANCEL = Both("Cancel", "Cancelar"),
        SAME_DIGITS = Both("Does it show this?", "Ele mostra isto?"),
        PAIR = Both("Pair", "Parear"),
        /// The same digits have to be on both displays, so this comes before what the yes gives.
        FOR_GOOD = Both("Does it show this? It may always act for you", "Ele mostra isto? Poderá sempre agir por você"),
        IN_ITS_PLACE = Both("Does it show this? It replaces the old one", "Ele mostra isto? Fica no lugar do antigo"),
        UNTIL_UNPLUGGED = Both(
            "Let this PC use the Flipper until you unplug it?",
            "Deixar este PC usar o Flipper até tirar o cabo?",
        ),
        PAIRED = Both("Paired", "Pareado"),
        HOW_TO_STOP = Both("Back stops it at any time", "Voltar interrompe tudo"),
        NOT_PAIRED = Both("Not paired", "Não pareou"),
        TRY_AGAIN_THERE = Both("Try again on the phone or PC", "Tente de novo no celular ou PC"),
        NO_ROOM = Both("No room for it", "Não cabe mais"),
        FORGET_ONE = Both("Forget one in Connection", "Esqueça um em Conexão"),
        LOST = Both("The pairings were lost", "Os pareados sumiram"),
        PAIR_AGAIN = Both("Pair each one again", "Pareie cada um de novo"),
        CONNECTED = Both("Connected", "Conectado"),
        WAITING = Both("Waiting for a command", "Esperando um comando"),
        USING_NFC = Both("Using the NFC", "Usando o NFC"),
        CONNECTION_LOST = Both("Connection lost", "Conexão perdida"),
        BLUETOOTH = Both("Bluetooth", "Bluetooth"),
        BY_CABLE = Both("By cable", "Pelo cabo"),
        /// For whatever is on the cable and cannot say who it is.
        COMPUTER = Both("Computer", "Computador"),
        FORGET = Both("Forget", "Esquecer"),
        FORGET_IT = Both("Forget it?", "Esquecer?"),
        FORGET_THEM = Both("Forget all?", "Esquecer todos?"),
        STOPPED = Both("Stopped", "Parado"),
        NOTHING_MORE = Both("", ""),
        ONE_PAIRED = Both("paired", "pareado"),
        MANY_PAIRED = Both("paired", "pareados"),
    }
}

/// What it calls itself, or our word for one that did not say it.
pub fn name_or(name: &str, ours: impl Spoken, language: Language) -> &str {
    if name.is_empty() { ours.within(language) } else { name }
}

/// How many "Forget all" is about, in the place of a name.
pub fn paired(count: usize, [one, many]: [impl Spoken; 2], language: Language) -> Text<24> {
    let words = if count == 1 { one } else { many };
    Text::from_format(format_args!("{count} {}", words.within(language)))
}
