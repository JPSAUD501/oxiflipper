// SPDX-License-Identifier: GPL-3.0-only

//! What to think about when the work is stuck, and what to do with a break.

use oxiflipper_kit::{Both, Language};

use crate::stage::Kind;

pub const COUNT: usize = 22;

const FOCUS: [Both<&str>; COUNT] = [
    Both {
        english: "Can you say in one sentence what is wrong?",
        portuguese: "Dá para dizer em uma frase o que está errado?",
    },
    Both { english: "What should happen, and what happens?", portuguese: "O que deveria acontecer, e o que acontece?" },
    Both { english: "Can you cut it into smaller parts?", portuguese: "Dá para cortar em partes menores?" },
    Both { english: "Follow it step by step, from the start", portuguese: "Siga passo a passo, desde o começo" },
    Both {
        english: "Read the error again, to its last word", portuguese: "Leia o erro de novo, até a última palavra"
    },
    Both { english: "What have you tried already?", portuguese: "O que você já tentou?" },
    Both { english: "Is there a test for this?", portuguese: "Existe um teste para isso?" },
    Both { english: "How does this part meet the others?", portuguese: "Como esta parte encontra as outras?" },
    Both { english: "What else does this change touch?", portuguese: "Em que mais essa mudança mexe?" },
    Both { english: "What are you sure of without a look?", portuguese: "Do que você tem certeza sem ter olhado?" },
    Both { english: "What if it is empty, or far too large?", portuguese: "E se estiver vazio, ou for grande demais?" },
    Both { english: "Try this part alone", portuguese: "Teste só esta parte, sozinha" },
    Both { english: "Can you make it fail every time?", portuguese: "Dá para fazer falhar toda vez?" },
    Both { english: "What was the state right before?", portuguese: "Qual era o estado logo antes?" },
    Both {
        english: "Somebody may have asked this online",
        portuguese: "Alguém já deve ter perguntado isso na internet",
    },
    Both { english: "What would a second way look like?", portuguese: "Como seria um segundo caminho?" },
    Both {
        english: "Stuck? A short walk also counts as work",
        portuguese: "Travou? Uma volta curta também é trabalho",
    },
    Both { english: "Which part do you trust the least?", portuguese: "Em qual parte você confia menos?" },
    Both { english: "What changed since it last worked?", portuguese: "O que mudou desde que funcionava?" },
    Both { english: "Take a piece out. Is it still wrong?", portuguese: "Tire um pedaço. Continua errado?" },
    Both { english: "Does one place do too many things?", portuguese: "Algum lugar faz coisas demais?" },
    Both { english: "Look at it as if a friend had made it", portuguese: "Olhe como se um amigo tivesse feito" },
];

const BREAK: [Both<&str>; COUNT] = [
    Both { english: "Reach for the ceiling, and hold it", portuguese: "Estique os braços até o teto e segure" },
    Both { english: "Go and drink a glass of water", portuguese: "Vá beber um copo de água" },
    Both { english: "Blink slowly, twenty times", portuguese: "Pisque devagar, vinte vezes" },
    Both { english: "Dance. Nobody is looking", portuguese: "Dance. Ninguém está olhando" },
    Both { english: "Turn to each side in your chair", portuguese: "Gire o corpo na cadeira, para cada lado" },
    Both { english: "Find the farthest thing out of the window", portuguese: "Ache a coisa mais longe pela janela" },
    Both { english: "Time to look at a photo of an otter", portuguese: "Hora de ver a foto de uma lontra" },
    Both {
        english: "What does a dolphin do on a break? Nothing, on porpoise",
        portuguese: "O que o golfinho faz na pausa? Nada",
    },
    Both {
        english: "Why was the clock hungry? It went back four seconds",
        portuguese: "O que o relógio disse à parede? Espere um minuto",
    },
    Both { english: "Sing the chorus you have in your head", portuguese: "Cante o refrão que está na sua cabeça" },
    Both { english: "Put three things back in their place", portuguese: "Guarde três coisas no lugar" },
    Both { english: "Air guitar solo, now", portuguese: "Solo de guitarra imaginária, já" },
    Both { english: "Draw your day in five lines", portuguese: "Desenhe seu dia com cinco traços" },
    Both { english: "Hands on your hips. You are a hero", portuguese: "Mãos na cintura. Você é um herói" },
    Both { english: "Get out of an invisible box", portuguese: "Saia de uma caixa invisível" },
    Both { english: "Juggle whatever is soft", portuguese: "Faça malabarismo com algo macio" },
    Both { english: "Name one thing you did well today", portuguese: "Diga uma coisa que você fez bem hoje" },
    Both {
        english: "Close your eyes and breathe for half a minute",
        portuguese: "Feche os olhos e respire por meio minuto",
    },
    Both { english: "Walk until you see no display", portuguese: "Ande até não ver nenhuma tela" },
    Both { english: "Listen. Which three sounds are there?", portuguese: "Escute. Quais são os três sons?" },
    Both { english: "Picture it finished. How does it look?", portuguese: "Imagine tudo pronto. Como ficou?" },
    Both { english: "Shake your hands until they feel light", portuguese: "Balance as mãos até ficarem leves" },
];

pub fn hint(kind: Kind, at: usize, language: Language) -> &'static str {
    let hints = if kind == Kind::Focus { &FOCUS } else { &BREAK };
    hints[at % COUNT].of(language)
}
