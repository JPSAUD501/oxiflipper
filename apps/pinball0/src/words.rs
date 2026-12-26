// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub play: &'static str,
    pub from_card: &'static str,
    pub none_yet: &'static str,
    pub settings: &'static str,
    pub help: &'static str,
    /// What the keys do, the rules, and how to get tables.
    pub about: &'static str,

    /// Before the ball is free, beside the OK that sets it free.
    pub launch: &'static str,
    pub tilt: &'static str,
    pub paused: &'static str,
    pub over: &'static str,
    pub new_best: &'static str,
    pub go_on: &'static str,
    pub new_game: &'static str,
    pub other_table: &'static str,
    pub points: &'static str,
    pub best: &'static str,
    pub balls: &'static str,
    pub not_saved: &'static str,

    /// Another table takes the place of a game that is paused.
    pub end_it: &'static str,
    pub keep: &'static str,
    pub end: &'static str,

    pub sound: &'static str,
    pub light: &'static str,
    pub vibration: &'static str,
    pub test_mode: &'static str,
    pub change: &'static str,

    pub unreadable: &'static str,
    pub too_long: &'static str,
    /// Around the number of a line.
    pub mistake: [&'static str; 2],
    pub too_large: [&'static str; 2],
    pub too_many_balls: [&'static str; 2],
    pub no_ball: &'static str,
    /// Around the number of a signal.
    pub nobody_waits: [&'static str; 2],
    pub nobody_sends: [&'static str; 2],
    pub left_out: &'static str,
    pub left_out_body: [&'static str; 2],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        play: "Play",
        from_card: "SD card",
        none_yet: "Put tables as .json files in apps_data/pinball0/tables",
        settings: "Settings",
        help: "How to play",
        about: "Left and Right hold up the flippers.\n\
                OK launches the ball.\n\
                Up pushes the table, and lifts the ball a little. It works once a second. The third push of a ball \
                tilts the table: then nothing counts until the ball is lost.\n\
                Back pauses.\n\
                \n\
                Bumper: 500\n\
                Letter: 400\n\
                Portal: 200\n\
                Flipper: 50\n\
                \n\
                A table is a .json file of up to 8191 bytes, in apps_data/pinball0/tables on the SD card. Those made \
                for Pinball0 work here.\n\
                \n\
                With Tests on, the list has five more tables, and the arrows move the ball before OK.",
        launch: "launch",
        tilt: "TILT",
        paused: "Paused",
        over: "Game over",
        new_best: "New best",
        go_on: "Go on",
        new_game: "New game",
        other_table: "Other table",
        points: "Points",
        best: "Best",
        balls: "Balls",
        not_saved: "Not saved",
        end_it: "End this game?",
        keep: "Keep it",
        end: "End it",
        sound: "Sound",
        light: "Light",
        vibration: "Vibration",
        test_mode: "Tests",
        change: "Change",
        unreadable: "It cannot be played",
        too_long: "A table has up to 8191 bytes, and this one has more",
        mistake: ["Line ", " is not valid JSON"],
        too_large: ["The number in line ", " is too large"],
        too_many_balls: ["A table has up to 16 balls. The one in line ", " is too many"],
        no_ball: "It has no ball with a \"position\"",
        nobody_waits: ["Signal ", " is sent, and nothing waits for it"],
        nobody_sends: ["Something waits for signal ", ", and nothing sends it"],
        left_out: "Not all of it is there",
        left_out_body: ["What line ", " says was left out"],
    },
    portuguese: Words {
        play: "Jogar",
        from_card: "Cartão SD",
        none_yet: "Coloque mesas como arquivos .json em apps_data/pinball0/tables",
        settings: "Ajustes",
        help: "Como jogar",
        about: "Esquerda e direita levantam as palhetas.\n\
                OK lança a bola.\n\
                Para cima empurra a mesa e levanta um pouco a bola. Funciona uma vez por segundo. O terceiro empurrão \
                da mesma bola trava a mesa: aí nada conta até a bola cair.\n\
                Voltar pausa.\n\
                \n\
                Rebatedor: 500\n\
                Letra: 400\n\
                Portal: 200\n\
                Palheta: 50\n\
                \n\
                Uma mesa é um arquivo .json de até 8191 bytes, em apps_data/pinball0/tables no cartão SD. As feitas \
                para o Pinball0 funcionam aqui.\n\
                \n\
                Com Testes ligado a lista tem mais cinco mesas, e as setas movem a bola antes do OK.",
        launch: "lança",
        tilt: "TILT",
        paused: "Em pausa",
        over: "Fim de jogo",
        new_best: "Novo recorde",
        go_on: "Continuar",
        new_game: "Novo jogo",
        other_table: "Outra mesa",
        points: "Pontos",
        best: "Melhor",
        balls: "Bolas",
        not_saved: "Não salvo",
        end_it: "Acabar o jogo?",
        keep: "Manter",
        end: "Acabar",
        sound: "Som",
        light: "Luz",
        vibration: "Vibração",
        test_mode: "Testes",
        change: "Mudar",
        unreadable: "Não dá para jogar",
        too_long: "Uma mesa tem até 8191 bytes, e esta tem mais",
        mistake: ["A linha ", " não é JSON válido"],
        too_large: ["O número na linha ", " é grande demais"],
        too_many_balls: ["Uma mesa tem até 16 bolas. A da linha ", " é demais"],
        no_ball: "Não tem bola com \"position\"",
        nobody_waits: ["O sinal ", " é enviado, e nada espera por ele"],
        nobody_sends: ["Algo espera o sinal ", ", e nada o envia"],
        left_out: "Falta uma parte",
        left_out_body: ["O que a linha ", " diz ficou de fora"],
    },
};
