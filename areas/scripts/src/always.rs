// SPDX-License-Identifier: GPL-3.0-only

//! What is said while a script has the memory. These words are in the firmware, as the code that says them, and
//! [the others](crate::words) come with the pages.

use oxiflipper_ui::{Both, words::common};

use crate::words;

oxiflipper_ui::always! {
    pub(crate) enum Always {
        OPEN = common::OPEN,
        OPENING = common::OPENING,
        DETAILS = common::DETAILS,
        STOP = common::STOP,
        NEEDS = Both("It needs", "Precisa de"),
        FROM = Both("", "De "),
        UP_TO = Both("to", "a"),
        PAUSED = words::PAUSED,
        TRY = words::TRY,
        ENDING = words::ENDING,
        FOR_A_NEWER = Both("Made for a newer Flipper", "É para um Flipper mais novo"),
        FOR_AN_OLDER = Both("Made for an older Flipper", "É para um Flipper antigo"),
        MAY_NOT_WORK = Both("It may not work here", "Talvez não funcione aqui"),
        RUN_ANYWAY = Both("Run anyway", "Rodar assim"),
        WANTS = Both("It wants", "Ele quer"),
        HERE = Both("Here", "Aqui"),
        LACKS = Both("Missing", "Falta"),
        RUNNING = words::RUNNING,
        SAYS_NOTHING = Both("It says nothing yet", "Ainda não disse nada"),
        END = words::END,
        PAUSE = Both("Pause", "Pausar"),
        NEW_BELOW = Both("New below", "Mais abaixo"),
        PLACE_KEPT = Both("Its place is kept", "O lugar fica guardado"),
        GO_ON = Both("Go on", "Continuar"),
        BEFORE = Both("Screen before", "Tela anterior"),
        CHOOSE = Both("Choose", "Escolher"),
        NONE_HERE = Both("None here", "Nenhum aqui"),
        NO_CHOICES = Both("The script gave no choices", "O script não deu opções"),
        SAVE = Both("Save", "Salvar"),
        SPACE = words::SPACE,
        ERASE = words::ERASE,
        CHOOSE_ALL = words::ALL,
        IT_WORKS = Both("It works", "Trabalhando"),
        CHOOSE_A_FILE = Both("Choose a file", "Escolha o arquivo"),
    }
}
