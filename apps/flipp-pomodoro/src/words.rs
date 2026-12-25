// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::Both;

use crate::{
    settings::Call,
    stage::{BLOCKS, Kind, Stage},
};

pub struct Words {
    /// In the order of [`Kind`].
    pub kinds: [&'static str; 3],
    /// The same inside of a sentence.
    then: [&'static str; 3],
    pub next: &'static str,
    pub now: &'static str,
    pub start: &'static str,
    pub pause: &'static str,
    pub go_on: &'static str,
    pub menu: &'static str,
    pub hint: &'static str,
    pub another: &'static str,
    pub today: &'static str,
    pub timer: &'static str,
    pub skip: &'static str,
    pub settings: &'static str,
    pub how: &'static str,
    pub again: &'static str,
    pub open: &'static str,
    pub change: &'static str,
    pub at_the_end: &'static str,
    /// In the order of [`Call::ALL`].
    calls: [&'static str; 7],
    pub skip_question: &'static str,
    pub again_question: &'static str,
    pub keep: &'static str,
    pub about: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        kinds: ["Focus", "Short break", "Long break"],
        then: ["focus", "short break", "long break"],
        next: "Next:",
        now: "Now:",
        start: "Start",
        pause: "Pause",
        go_on: "Go on",
        menu: "Menu",
        hint: "Hint",
        another: "Another",
        today: "Finished today:",
        timer: "Timer",
        skip: "Skip",
        settings: "Settings",
        how: "Help",
        again: "Start over",
        open: "Open",
        change: "Change",
        at_the_end: "At the end",
        calls: ["Goes on", "One call", "Four calls", "Light", "Vibration", "Soft beep", "Loud beep"],
        skip_question: "Skip this block?",
        again_question: "Start over?",
        keep: "Keep going",
        about: "Work on one thing until the time is up, then rest. After four blocks there is a long break.\n\n\
            OK starts, pauses and goes on. Right skips to the next stage, and Left opens the settings. A block that you \
            skip does not count.\n\n\
            At the end of a stage:\n\
            Goes on: the next one begins by itself. With all others it waits for you.\n\
            One call, Four calls: a tune, once or four times.\n\
            Light, Vibration, Soft beep, Loud beep: again and again until you press a key.\n\n\
            New times are for the stages to come. The one that runs keeps its own.\n\n\
            You can leave at any time. The app opens where you were, and a new day begins with the first block.",
    },
    portuguese: Words {
        kinds: ["Foco", "Pausa curta", "Pausa longa"],
        then: ["foco", "pausa curta", "pausa longa"],
        next: "Depois:",
        now: "Agora:",
        start: "Iniciar",
        pause: "Parar",
        go_on: "Continuar",
        menu: "Menu",
        hint: "Dica",
        another: "Outra",
        today: "Prontos hoje:",
        timer: "Tempo",
        skip: "Pular",
        settings: "Ajustes",
        how: "Ajuda",
        again: "Recomeçar",
        open: "Abrir",
        change: "Mudar",
        at_the_end: "No fim",
        calls: ["Segue", "Um aviso", "Quatro avisos", "Luz", "Vibração", "Bipe baixo", "Bipe alto"],
        skip_question: "Pular este bloco?",
        again_question: "Recomeçar?",
        keep: "Seguir",
        about: "Trabalhe em uma coisa até o tempo acabar e depois descanse. Após quatro blocos vem uma pausa longa.\n\n\
            OK inicia, para e continua. A direita pula para a próxima etapa, e a esquerda abre os ajustes. Um bloco \
            pulado não conta.\n\n\
            No fim de uma etapa:\n\
            Segue: a próxima começa sozinha. Com os outros, ela espera por você.\n\
            Um aviso, Quatro avisos: uma melodia, uma ou quatro vezes.\n\
            Luz, Vibração, Bipe baixo, Bipe alto: sem parar, até você apertar uma tecla.\n\n\
            Tempos novos valem para as próximas etapas. A que está correndo fica com o dela.\n\n\
            Você pode sair quando quiser. O app abre onde você estava, e um novo dia começa pelo primeiro bloco.",
    },
};

impl Words {
    /// "Focus 2/4", or "Short break".
    pub fn stage(&self, stage: Stage) -> Line {
        let kind = self.kinds[stage.kind() as usize];
        match stage.kind() {
            Kind::Focus => Line::from_format(format_args!("{kind} {}/{BLOCKS}", stage.block())),
            _ => Line::from_format(format_args!("{kind}")),
        }
    }

    /// "Next: short break"
    pub fn about(&self, before: &str, stage: Stage) -> Line {
        Line::from_format(format_args!("{before} {}", self.then[stage.kind() as usize]))
    }

    pub const fn call(&self, call: Call) -> &'static str {
        self.calls[call as usize]
    }
}
