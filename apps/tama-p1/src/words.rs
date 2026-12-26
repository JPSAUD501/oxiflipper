// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

use crate::{
    draw::Layout,
    toy::{ICONS, Speed},
};

pub struct Words {
    pub title: &'static str,
    /// For whoever does not see which icon is on.
    pub icons: [&'static str; ICONS],
    pub no_rom: &'static str,
    pub no_rom_body: &'static str,
    pub choose: &'static str,
    /// Over the list of files, and when it has none.
    pub files: &'static str,
    pub no_files: &'static str,
    pub wrong: &'static str,
    pub wrong_size: &'static str,
    pub wrong_content: &'static str,
    pub broken: &'static str,
    pub broken_body: &'static str,
    pub stopped: &'static str,
    pub stopped_body: &'static str,
    pub open_again: &'static str,
    pub try_again: &'static str,
    pub paused: &'static str,
    pub go_on: &'static str,
    pub speed: &'static str,
    pub screen: &'static str,
    layouts: [&'static str; Layout::ALL.len()],
    pub change: &'static str,
    pub save: &'static str,
    pub not_saved: &'static str,
    pub leaves: &'static str,
    pub keys: &'static str,
    pub all_keys: &'static str,
    pub keys_left: &'static str,
    pub keys_right: &'static str,
    pub new_egg: &'static str,
    pub start_over: &'static str,
    pub keep: &'static str,
}

impl Words {
    pub const fn layout(&self, layout: Layout) -> &'static str {
        self.layouts[layout as usize]
    }
}

pub const fn times(speed: Speed) -> &'static str {
    match speed {
        Speed::Normal => "1x",
        Speed::Double => "2x",
        Speed::Fourfold => "4x",
    }
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Tamagotchi",
        icons: ["food", "light", "game", "medicine", "bathroom", "health", "discipline", "it calls"],
        no_rom: "The program is missing",
        no_rom_body: "Copy rom.bin to apps_data/tama_p1, or choose it here",
        choose: "Choose",
        files: "Program of the toy",
        no_files: "Copy the program of the toy, a .bin file, to the SD card",
        wrong: "Not the program",
        wrong_size: "It has to be 12,288 bytes long",
        wrong_content: "The size is right, but not what is in it",
        broken: "The saved pet does not open",
        broken_body: "A new egg keeps it as save-old.bin",
        stopped: "The program stopped",
        stopped_body: "The pet is still as it was last saved",
        open_again: "Open",
        try_again: "Retry",
        paused: "Paused",
        go_on: "Go on",
        speed: "Speed",
        screen: "Screen",
        layouts: ["Small", "Big", "Full", "Turned left", "Turned right"],
        change: "Change",
        save: "Save",
        not_saved: "Not saved",
        leaves: "Leave",
        keys: "Keys",
        all_keys: "Left is A: go to the next icon.\nDown or OK is B: do it.\nRight is C: go back.\nUp is A and C at \
            once: sound on or off, or set the time while the clock is there.\nBack stops the time. Once more, and the \
            pet is saved and the app closes.",
        keys_left: "Turn the device so that Left is on top.\nDown is A: go to the next icon.\nRight or OK is B: do \
            it.\nUp is C: go back.\nLeft is A and C at once: sound on or off, or set the time while the clock is \
            there.\nBack stops the time. Once more, and the pet is saved and the app closes.",
        keys_right: "Turn the device so that Right is on top.\nUp is A: go to the next icon.\nLeft or OK is B: do \
            it.\nDown is C: go back.\nRight is A and C at once: sound on or off, or set the time while the clock is \
            there.\nBack stops the time. Once more, and the pet is saved and the app closes.",
        new_egg: "New egg",
        start_over: "Start over?",
        keep: "Keep it",
    },
    portuguese: Words {
        title: "Tamagotchi",
        icons: ["comida", "luz", "jogo", "remédio", "banheiro", "saúde", "disciplina", "está chamando"],
        no_rom: "Falta o programa",
        no_rom_body: "Copie o rom.bin para a pasta apps_data/tama_p1 ou escolha aqui",
        choose: "Escolher",
        files: "Programa do brinquedo",
        no_files: "Copie o programa do brinquedo, um arquivo .bin, para o cartão SD",
        wrong: "Não é o programa",
        wrong_size: "Ele precisa ter 12.288 bytes",
        wrong_content: "O tamanho está certo, mas o conteúdo não",
        broken: "O bichinho salvo não abre",
        broken_body: "Um novo ovo guarda ele em save-old.bin",
        stopped: "O programa parou",
        stopped_body: "O bichinho continua como foi salvo",
        open_again: "Abrir",
        try_again: "Tentar",
        paused: "Em pausa",
        go_on: "Continuar",
        speed: "Velocidade",
        screen: "Tela",
        layouts: ["Pequena", "Grande", "Cheia", "À esquerda", "À direita"],
        change: "Mudar",
        save: "Salvar",
        not_saved: "Não salvo",
        leaves: "Sair",
        keys: "Teclas",
        all_keys: "Esquerda é A: vai para o próximo ícone.\nBaixo ou OK é B: confirma.\nDireita é C: volta.\nCima é A \
            e C juntas: liga ou desliga o som, ou acerta a hora enquanto o relógio aparece.\nVoltar para o tempo. Mais \
            uma vez, e o bichinho é salvo e o app fecha.",
        keys_left: "Vire o aparelho para a Esquerda ficar em cima.\nBaixo é A: vai para o próximo ícone.\nDireita ou OK \
            é B: confirma.\nCima é C: volta.\nEsquerda é A e C juntas: liga ou desliga o som, ou acerta a hora enquanto \
            o relógio aparece.\nVoltar para o tempo. Mais uma vez, e o bichinho é salvo e o app fecha.",
        keys_right: "Vire o aparelho para a Direita ficar em cima.\nCima é A: vai para o próximo ícone.\nEsquerda ou OK \
            é B: confirma.\nBaixo é C: volta.\nDireita é A e C juntas: liga ou desliga o som, ou acerta a hora enquanto \
            o relógio aparece.\nVoltar para o tempo. Mais uma vez, e o bichinho é salvo e o app fecha.",
        new_egg: "Novo ovo",
        start_over: "Começar de novo?",
        keep: "Manter",
    },
};
