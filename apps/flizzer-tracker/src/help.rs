// SPDX-License-Identifier: GPL-3.0-only

//! How to use the app, in files of its package, because hardly anybody reads it twice.

use oxiflipper_design::Scroll;
use oxiflipper_kit::{Files, Trouble};

pub const ENGLISH: &str = "The song plays the order from top to bottom. Each position has a pattern for each of the four \
    channels.\n\n\
    In Patterns, arrows move. Hold them to go faster. Hold OK to play from there.\n\n\
    OK changes the step: Up and Down turn the value, Left and Right go to the next one, and OK ends it. \
    Hold OK for more: key up, silence, effects, and copying the pattern.\n\n\
    A step is note, octave, voice, volume, effect, and the effect's value.\n\n\
    While it plays, Left and Right choose a channel, Up mutes it, and Down leaves only that one.\n\n\
    A voice is an instrument. It has a program: up to 16 effects of its own, one after the other, each time that it \
    sounds.\n\n\
    The values of effects and voices are in hex, from 00 to FF.";

pub const PORTUGUESE: &str = "A música toca a ordem de cima para baixo. Cada posição tem um padrão para cada um dos quatro \
    canais.\n\n\
    Em Padrões, as setas andam. Segure para ir mais rápido. Segure OK para tocar dali.\n\n\
    OK muda o passo: Cima e Baixo giram o valor, Esquerda e Direita vão ao próximo, e OK termina. Segure \
    OK para mais: soltar a tecla, silêncio, efeitos, e copiar o padrão.\n\n\
    Um passo é nota, oitava, timbre, volume, efeito, e o valor do efeito.\n\n\
    Enquanto toca, Esquerda e Direita escolhem um canal, Cima deixa ele mudo, e Baixo deixa só ele.\n\n\
    Um timbre é um instrumento. Ele tem um programa: até 16 efeitos só dele, um depois do outro, cada vez que ele soa.\n\n\
    Os valores de efeitos e timbres são em hexadecimal, de 00 a FF.";

const LONGEST: usize = if ENGLISH.len() > PORTUGUESE.len() { ENGLISH.len() } else { PORTUGUESE.len() };

pub struct Help {
    text: [u8; LONGEST],
    pub scroll: Scroll,
}

impl Help {
    pub const fn new() -> Self {
        Self { text: [0; LONGEST], scroll: Scroll::down(0) }
    }

    pub fn read(&mut self, file: &str, files: &mut dyn Files) -> Result<(), Trouble> {
        *self = Self::new();
        let mut count = 0;
        while let rest @ [_, ..] = &mut self.text[count..]
            && let now @ 1.. = files.read(file, count as u32, rest)?
        {
            count += now;
        }
        Ok(())
    }

    pub fn text(&self) -> &str {
        let end = self.text.iter().position(|byte| *byte == 0).unwrap_or(LONGEST);
        str::from_utf8(&self.text[..end]).unwrap_or_default()
    }
}
