// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub go_on: &'static str,
    pub videos: &'static str,
    pub no_videos: &'static str,
    pub card: &'static str,
    pub nothing: &'static str,
    pub open: &'static str,
    pub help: &'static str,
    pub read: &'static str,
    pub how: &'static str,
    /// In portrait, for a video that is wider than the display.
    pub whole: &'static str,
    pub over: &'static str,
    pub again: &'static str,
    pub other: &'static str,
    pub not_video: [&'static str; 2],
    pub too_large: [&'static str; 2],
    pub empty: [&'static str; 2],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Video Player",
        go_on: "Go on",
        videos: "My videos",
        no_videos: "New video says how to get one",
        card: "SD card",
        nothing: "There is no .bnd file here",
        open: "Open",
        help: "New video",
        read: "Read",
        how: "A video plays here after a computer turned it into a .bnd file. The program for that is at \
              github.com/LTVA1/flipper_video_player.\n\
              Put the file on the SD card, in apps_data/video_player.\n\
              While it plays, OK stops it and goes on. Left and Right wind it. Up and Down set how loud it is.",
        whole: "Hold OK for\nfull size",
        over: "It is over",
        again: "Play again",
        other: "Another video",
        not_video: ["It is not a video", "New video says how to make one"],
        too_large: ["It is too large", "Make it again with 128 by 64 dots"],
        empty: ["It does not play", "It needs pictures and sound"],
    },
    portuguese: Words {
        title: "Tocador de vídeo",
        go_on: "Seguir",
        videos: "Vídeos",
        no_videos: "Novo vídeo diz como conseguir um",
        card: "Cartão SD",
        nothing: "Não há arquivo .bnd aqui",
        open: "Abrir",
        help: "Novo vídeo",
        read: "Ler",
        how: "Um vídeo toca aqui depois que um computador faz dele um arquivo .bnd. O programa para isso está em \
              github.com/LTVA1/flipper_video_player.\n\
              Coloque o arquivo no cartão SD, em apps_data/video_player.\n\
              Enquanto ele toca, OK para e continua. Esquerda e Direita avançam e voltam. Cima e Baixo mudam o volume.",
        whole: "Segure OK:\ntela cheia",
        over: "Acabou",
        again: "De novo",
        other: "Outro vídeo",
        not_video: ["Não é um vídeo", "Novo vídeo diz como fazer um"],
        too_large: ["Ele é grande demais", "Faça de novo com 128 por 64 pontos"],
        empty: ["Ele não toca", "Ele precisa de imagens e de som"],
    },
};
