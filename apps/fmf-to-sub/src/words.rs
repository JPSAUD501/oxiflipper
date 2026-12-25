// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub song: &'static str,
    pub open: &'static str,
    pub frequency: &'static str,
    pub modulation: &'static str,
    /// The keys of a FlipBoard, and the file that they send.
    pub keys: &'static str,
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
        song: "Convert a song",
        open: "Choose",
        frequency: "Frequency",
        modulation: "Modulation",
        keys: "Save as",
        change: "Change",
        help: "How it works",
        read: "Read",
        which: "Which song?",
        no_songs: "Put songs in apps_data/ music_player",
        converting: "Converting",
        stops: "Stops",
        is_there: "It is there already",
        keep: "Keep the old one",
        replace: "Replace it",
        saved: "Saved",
        saved_body: ["Send it with Sub-GHz. It goes out at ", " MHz"],
        another: "Another",
        silent: "There are no notes",
        silent_body: "Nothing was saved",
        text: "It turns a song, .fmf or .txt, into a signal that is saved in the subghz folder.\n\
            Send it with Sub-GHz. Another Flipper hears it in Read RAW, with the sound on and the same frequency and \
            modulation.\n\
            Flip1 to Flip15 are the names that the FlipBoard Signal app sends. The numbers after them are the keys to \
            press on a FlipBoard.",
    },
    portuguese: Words {
        title: "Música em Sub-GHz",
        song: "Converter música",
        open: "Escolher",
        frequency: "Frequência",
        modulation: "Modulação",
        keys: "Salvar em",
        change: "Mudar",
        help: "Como funciona",
        read: "Ler",
        which: "Qual música?",
        no_songs: "Ponha músicas em apps_data/ music_player",
        converting: "Convertendo",
        stops: "Para",
        is_there: "Já existe",
        keep: "Manter o antigo",
        replace: "Substituir",
        saved: "Salva",
        saved_body: ["Envie pelo Sub-GHz. Ela sai em ", " MHz"],
        another: "Outra",
        silent: "Não há notas",
        silent_body: "Nada foi salvo",
        text: "Transforma uma música, .fmf ou .txt, num sinal salvo na pasta subghz.\n\
            Envie pelo Sub-GHz. Outro Flipper escuta em Ler RAW, com o som ligado e a mesma frequência e \
            modulação.\n\
            Flip1 a Flip15 são os nomes que o app FlipBoard Signal envia. Os números depois deles são as teclas a \
            apertar num FlipBoard.",
    },
};
