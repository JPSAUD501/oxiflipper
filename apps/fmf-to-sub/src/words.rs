// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub song: &'static str,
    pub open: &'static str,
    pub frequency: &'static str,
    pub modulation: &'static str,
    /// The keys of a FlipBoard that send it, or none.
    pub keys: &'static str,
    pub no_keys: &'static str,
    pub change: &'static str,
    pub help: &'static str,
    pub read: &'static str,
    /// Over the list of files.
    pub which: &'static str,
    pub no_songs: &'static str,
    pub converting: &'static str,
    pub stops: &'static str,
    pub is_there: &'static str,
    pub keep: &'static str,
    pub replace: &'static str,
    pub saved: &'static str,
    /// The frequency goes between them.
    pub saved_body: [&'static str; 2],
    pub another: &'static str,
    pub silent: &'static str,
    pub silent_body: &'static str,
    pub text: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Music to Sub-GHz",
        song: "Convert",
        open: "Choose",
        frequency: "Frequency",
        modulation: "Modulation",
        keys: "FlipBoard",
        no_keys: "None",
        change: "Change",
        help: "Help",
        read: "Read",
        which: "Which song?",
        no_songs: "Copy songs to the card",
        converting: "Converting",
        stops: "Stops",
        is_there: "It is there already",
        keep: "Keep it",
        replace: "Replace it",
        saved: "Saved",
        saved_body: ["Send it with Sub-GHz. It goes out at ", " MHz"],
        another: "Another",
        silent: "There are no notes",
        silent_body: "Nothing was saved",
        text: "It turns a song, .fmf or .txt, into a signal that is saved in the subghz folder.\n\
            Send it with Sub-GHz. Another Flipper hears it in Read RAW, with the sound on and the same frequency and \
            modulation.\n\
            With a FlipBoard, choose the keys that send it. Then its name is the one that the FlipBoard Signal app \
            looks for, Flip1 to Flip15, and not that of the song.",
    },
    portuguese: Words {
        title: "Música em Sub-GHz",
        song: "Converter",
        open: "Escolher",
        frequency: "Frequência",
        modulation: "Modulação",
        keys: "FlipBoard",
        no_keys: "Nenhuma",
        change: "Mudar",
        help: "Ajuda",
        read: "Ler",
        which: "Qual música?",
        no_songs: "Copie músicas para o cartão",
        converting: "Criando",
        stops: "Para",
        is_there: "Já existe",
        keep: "Manter",
        replace: "Substituir",
        saved: "Salva",
        saved_body: ["Envie pelo Sub-GHz. Ela sai em ", " MHz"],
        another: "Outra",
        silent: "Não há notas",
        silent_body: "Nada foi salvo",
        text: "Transforma uma música, .fmf ou .txt, num sinal salvo na pasta subghz.\n\
            Envie pelo Sub-GHz. Outro Flipper escuta em Ler RAW, com o som ligado e a mesma frequência e \
            modulação.\n\
            Com um FlipBoard, escolha as teclas que a enviam. Aí o nome é o que o app FlipBoard Signal procura, \
            Flip1 a Flip15, e não o da música.",
    },
};
