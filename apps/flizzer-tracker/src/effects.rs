// SPDX-License-Identifier: GPL-3.0-only

//! What the effects are called. A command is the number of the effect, and then a value of two digits. Those of the
//! family E have only one digit for the value.

use oxiflipper_kit::{Both, Language};

use crate::song::program;

pub struct Effect {
    /// With the value at 0.
    pub code: u16,
    pub name: Both<&'static str>,
}

/// The last ones are only for programs.
const IN_PROGRAMS: usize = 5;

const fn effect(code: u16, english: &'static str, portuguese: &'static str) -> Effect {
    Effect { code, name: Both { english, portuguese } }
}

const EFFECTS: [Effect; 51] = [
    effect(0x0000, "Arpeggio", "Arpejo"),
    effect(0x0100, "Pitch up", "Tom sobe"),
    effect(0x0200, "Pitch down", "Tom desce"),
    effect(0x0300, "Slide to note", "Desliza"),
    effect(0x0400, "Vibrato", "Vibrato"),
    effect(0x0500, "Pulse sway", "Pulso oscila"),
    effect(0x0600, "Pulse width", "Pulso"),
    effect(0x0700, "Pulse down", "Pulso desce"),
    effect(0x0800, "Pulse up", "Pulso sobe"),
    effect(0x0900, "Cutoff", "Corte"),
    effect(0x0a00, "Volume fade", "Volume muda"),
    effect(0x0b00, "Waves", "Ondas"),
    effect(0x0c00, "Volume", "Volume"),
    effect(0x0d00, "Next pattern", "Pula padrão"),
    effect(0x0e00, "Filter on", "Liga filtro"),
    effect(0x0e10, "Pitch + fine", "Tom + fino"),
    effect(0x0e20, "Pitch − fine", "Tom − fino"),
    effect(0x0e30, "Filter type", "Tipo filtro"),
    effect(0x0e60, "Loop rows", "Repete linhas"),
    effect(0x0e90, "Play again", "Toca de novo"),
    effect(0x0ea0, "Vol. − fine", "Vol. − fino"),
    effect(0x0eb0, "Vol. + fine", "Vol. + fino"),
    effect(0x0ec0, "Cut note", "Corta nota"),
    effect(0x0ed0, "Delay note", "Atrasa nota"),
    effect(0x0ef0, "Restart wave", "Onda do zero"),
    effect(0x0f00, "Speed", "Velocidade"),
    effect(0x1000, "Cutoff up", "Corte sobe"),
    effect(0x1100, "Cutoff down", "Corte desce"),
    effect(0x1200, "Resonance", "Ressonância"),
    effect(0x1300, "Reson. up", "Resson. +"),
    effect(0x1400, "Reson. down", "Resson. −"),
    effect(0x1500, "Attack", "Ataque"),
    effect(0x1600, "Decay", "Decaimento"),
    effect(0x1700, "Sustain", "Sustentação"),
    effect(0x1800, "Release", "Soltura"),
    effect(0x1900, "Restart prog.", "Prog. do zero"),
    effect(0x1a00, "Ticks per s", "Tiques por s"),
    effect(0x1b00, "Ring source", "Fonte do anel"),
    effect(0x1c00, "Sync source", "Fonte sincr."),
    effect(0x1d00, "Semitones up", "Semitons +"),
    effect(0x1e00, "Semitones dn.", "Semitons −"),
    effect(0x1f00, "Detune", "Desafina"),
    effect(0x2100, "Legato", "Legato"),
    effect(0x2200, "Fixed note", "Nota fixa"),
    effect(0x2300, "Release at", "Solta em"),
    // There is nothing for W, and Momentum's app lets a person choose it.
    effect(0x2000, "Nothing (W)", "Nada (W)"),
    effect(program::NOTHING, "Nothing", "Nada"),
    effect(program::LOOP, "Loop starts", "Início loop"),
    effect(program::LOOP_END, "Loop ends", "Fim loop"),
    effect(program::JUMP, "Go to step", "Vai ao passo"),
    effect(program::END, "End", "Fim"),
];

/// Which of a command is the effect, and which is the value.
const fn mask(command: u16) -> u16 {
    match command & 0x7fff {
        program::NOTHING | program::END => 0x7fff,
        0x0e00..=0x0eff => 0x7ff0,
        _ => 0x7f00,
    }
}

pub fn all(is_program: bool) -> &'static [Effect] {
    if is_program { &EFFECTS } else { &EFFECTS[..EFFECTS.len() - IN_PROGRAMS] }
}

/// Where this command is among them. Some codes of a file are for nothing.
pub fn find(command: u16) -> Option<usize> {
    let code = command & mask(command);
    EFFECTS.iter().position(|effect| effect.code == code)
}

pub fn name(command: u16, language: Language) -> Option<&'static str> {
    find(command).map(|at| *EFFECTS[at].name.of(language))
}

/// How much the value can be, and none for an effect that has no value.
pub const fn most(command: u16) -> Option<u8> {
    match command & 0x7fff {
        program::NOTHING | program::END => None,
        program::JUMP.. => Some(0xf),
        0x0e00..=0x0eff => Some(0xf),
        _ => Some(0xff),
    }
}

pub fn value(command: u16) -> u8 {
    (command & !mask(command)) as u8
}

/// The same effect with another value. The bit that is over all commands stays.
pub fn with_value(command: u16, value: u8) -> u16 {
    let mask = mask(command) | 0x8000;
    command & mask | u16::from(value) & !mask
}

/// Another effect, with as much of the value as it can have.
pub fn with_effect(command: u16, at: usize) -> u16 {
    let code = EFFECTS.get(at).map_or(0, |effect| effect.code);
    let value = value(command).min(most(code).unwrap_or(0));
    with_value(command & 0x8000 | code, value)
}

/// 0 to 9 and then A to Z, for the number of an effect, an instrument or a volume.
pub const fn digit(number: u8) -> u8 {
    match number {
        0..=9 => b'0' + number,
        10..=35 => b'A' + number - 10,
        _ => b'?',
    }
}

/// The three signs of a command, as Momentum's app shows them.
pub fn signs(command: u16) -> [u8; 3] {
    let command = command & 0x7fff;
    let first = match command & 0x7f00 {
        program::LOOP => b'<',
        program::LOOP_END => b'>',
        program::JUMP if command == program::NOTHING => return *b"---",
        program::JUMP if command == program::END => return *b"END",
        program::JUMP => b'^',
        other => digit((other >> 8) as u8),
    };
    [first, digit(command as u8 >> 4), digit(command as u8 & 0xf)]
}
