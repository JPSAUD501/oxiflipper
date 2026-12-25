// SPDX-License-Identifier: GPL-3.0-only

//! Small programs, written from the manuals. The words are beside what they say.

use crate::{instruction::Instruction, *};

struct Machine {
    chip: Chip,
    rom: Rom,
}

const START: u16 = 0x100;
const NOTHING: u16 = 0xFFF;
/// Every key is up.
const UP: u8 = 7;

fn file(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

fn load(bytes: &[u8]) -> Result<Rom, RomFault<()>> {
    let mut rom = Rom::EMPTY;
    rom.load(|from, into| {
        let rest = &bytes[from as usize..];
        // An odd size, because a card gives what it likes.
        let count = rest.len().min(into.len()).min(37);
        into[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    })?;
    Ok(rom)
}

impl Machine {
    /// Each part is where it goes, and its words. All around them nothing happens.
    fn new(parts: &[(u16, &[u16])]) -> Self {
        let mut words = [NOTHING; Rom::WORDS];
        for (at, part) in parts {
            words[usize::from(*at)..][..part.len()].copy_from_slice(part);
        }
        Self { chip: Chip::new(UP), rom: load(&file(&words)).expect("it is a program") }
    }

    fn steps(&mut self, count: usize) -> &State {
        for _ in 0..count {
            self.chip.step(&self.rom).expect("it goes on");
        }
        self.chip.state()
    }

    /// Goes on for about this long.
    fn run(&mut self, cycles: u32) {
        let from = self.chip.state().cycles;
        while self.chip.state().cycles - from < cycles {
            self.steps(1);
        }
    }
}

#[test]
fn the_words_that_are_no_instruction_are_those_of_the_manual() {
    let mut unknown: Vec<u16> = Vec::new();
    for range in [0xE9C..=0xE9F, 0xEAC..=0xEAF, 0xEBC..=0xEBF, 0xED0..=0xEDF, 0xF20..=0xF27, 0xF30..=0xF37] {
        unknown.extend(range);
    }
    for range in [0xFCC..=0xFCF, 0xFDC..=0xFDD, 0xFE9..=0xFEF, 0xFF9..=0xFFA, 0xFFC..=0xFFE] {
        unknown.extend(range);
    }
    let found: Vec<u16> = (0..0x1000).filter(|word| Instruction::decode(*word).is_none()).collect();
    assert_eq!(found, unknown);
}

#[test]
fn a_file_that_is_no_program_says_why() {
    let mut words = vec![NOTHING; Rom::WORDS];
    assert_eq!(load(&file(&words)).err(), Some(RomFault::Blank));
    words[7] = 0x123;
    let rom = load(&file(&words)).expect("it is a program");
    assert_eq!(rom.bytes().collect::<Vec<u8>>(), file(&words));
    assert_eq!(load(&file(&words[1..])).err(), Some(RomFault::Size));
    let mut long = file(&words);
    long.push(0);
    assert_eq!(load(&long).err(), Some(RomFault::Size));
    words[7] = 0xFF9;
    assert_eq!(load(&file(&words)).err(), Some(RomFault::Unknown));
}

#[test]
fn a_call_comes_back_whatever_page_it_went_to() {
    let mut machine = Machine::new(&[
        // LD A,0; LD SPH,A; LD SPL,A; LD X,20; then CALL to page 3 of the same bank.
        (START, &[0xE00, 0xFE0, 0xFF0, 0xB20, 0xE43, 0x410]),
        // RETD 5A
        (0x310, &[0x15A]),
        // CALZ 40; skipped: LD A,1; LD B,2
        (0x106, &[0x540, 0xE01, 0xE12]),
        // RETS
        (0x040, &[0xFDE]),
    ]);
    machine.steps(6);
    assert_eq!((machine.chip.state().counter, machine.chip.state().stack), (0x310, 0xFD));
    // The return address, from the highest digit down.
    assert_eq!(machine.chip.state().memory[0xFD..0x100], [6, 0, 1]);
    let state = machine.steps(1);
    assert_eq!((state.counter, state.stack, state.x), (0x106, 0, 0x22));
    assert_eq!(state.memory[0x20..0x22], [0xA, 5]);
    let state = machine.steps(3);
    assert_eq!((state.counter, state.a, state.b), (0x109, 0, 2));
    // Five that load, CALL, RETD, CALZ, RETS and one that loads.
    assert_eq!(state.cycles, 5 * 5 + 7 + 12 + 7 + 12 + 5);
}

#[test]
fn a_jump_with_pset_goes_to_the_other_bank_and_the_next_one_stays_there() {
    let mut machine = Machine::new(&[
        // PSET 12; JP 34
        (START, &[0xE52, 0x034]),
        // JP 56
        (0x1234, &[0x056]),
        // SET C; JP NC,00; JP C,99
        (0x1256, &[0xF41, 0x300, 0x299]),
    ]);
    assert_eq!(machine.steps(2).counter, 0x1234);
    assert_eq!(machine.steps(1).counter, 0x1256);
    assert_eq!(machine.steps(3).counter, 0x1299);
}

#[test]
fn numbers_of_several_digits_are_added_and_taken_away_in_decimal() {
    // 0759 + 0263 = 1022, and 1022 - 0263 = 0759, with the lowest digit first at 10, 20 and 00.
    let mut machine = Machine::new(&[(
        START,
        &[
            // LBPX 59; LBPX 07 at 10, and 63; 02 at 20
            0xB10, 0x959, 0x907, 0xB20, 0x963, 0x902, // SDF; RCF; X=10; Y=20
            0xF44, 0xF5E, 0xB10, 0x820, // LDPY A,MY; ACPX MX,A, four times
            0xEF3, 0xF28, 0xEF3, 0xF28, 0xEF3, 0xF28, 0xEF3, 0xF28,
        ],
    )]);
    let state = machine.steps(18);
    assert_eq!(state.memory[0x10..0x14], [2, 2, 0, 1]);
    assert_eq!((state.x, state.y, state.flags), (0x14, 0x24, 4));

    let mut machine = Machine::new(&[(
        START,
        &[
            // The same with SCPX, where SBC sees the borrow of the one before.
            0xB10, 0x922, 0x910, 0xB20, 0x963, 0x902, 0xF44, 0xF5E, 0xB10, 0x820, 0xEF3, 0xF38, 0xEF3, 0xF38, 0xEF3,
            0xF38, 0xEF3, 0xF38,
        ],
    )]);
    let state = machine.steps(18);
    assert_eq!(state.memory[0x10..0x14], [9, 5, 7, 0]);
    // The last digit is zero.
    assert_eq!(state.flags, 4 | 2);
}

#[test]
fn a_rotation_goes_through_the_carry_and_leaves_zero_alone() {
    // LD A,3; SET C,Z; RLC A; RRC A; RRC A
    let mut machine = Machine::new(&[(START, &[0xE03, 0xF43, 0xAF0, 0xE8C, 0xE8C])]);
    let state = machine.steps(3);
    assert_eq!((state.a, state.flags), (7, 2));
    let state = machine.steps(1);
    assert_eq!((state.a, state.flags), (3, 3));
    let state = machine.steps(1);
    assert_eq!((state.a, state.flags), (9, 3));
}

#[test]
fn an_index_goes_round_without_its_highest_digit() {
    // X=2FF; INC X; ADC XL,F; ADC XH,0; CP XL,F
    let mut machine = Machine::new(&[(START, &[0xE02, 0xE80, 0xBFF, 0xEE0, 0xA1F, 0xA00, 0xA5F])]);
    assert_eq!(machine.steps(4).x, 0x200);
    let state = machine.steps(3);
    assert_eq!((state.x, state.flags), (0x20F, 2));
}

/// It wants the clock and the timer, and counts at M0 and M1 how often each called.
const CALLED: &[(u16, &[u16])] = &[
    // JP to the routine of each
    (0x102, &[0x040]),
    (0x10C, &[0x050]),
    // X=F00: read what the clock said; INC M0; EI; RET
    (0x140, &[0xE0F, 0xE80, 0xB00, 0xEC2, 0xF60, 0xF48, 0xFDF]),
    // The same with the timer at F02
    (0x150, &[0xE0F, 0xE80, 0xB02, 0xEC2, 0xF61, 0xF48, 0xFDF]),
];

fn with_calls(start: &[u16]) -> Machine {
    let parts: Vec<(u16, &[u16])> = CALLED.iter().copied().chain([(0x200, start)]).collect();
    let mut machine = Machine::new(&parts);
    let mut state = machine.chip.state().clone();
    (state.counter, state.next_page) = (0x200, 2);
    machine.chip.resume(state);
    machine
}

#[test]
fn a_halt_ends_with_the_call_of_the_clock() {
    // X=F10; LD MX,8 is once in a second; EI; HALT; INC M2; JP HALT
    let mut machine = with_calls(&[0xE0F, 0xE80, 0xB10, 0xE28, 0xF48, 0xFF8, 0xF62, 0x005]);
    machine.run(CLOCK * 10 + 100);
    assert_eq!(machine.chip.state().memory[..3], [10, 0, 10]);
}

#[test]
fn interrupts_come_one_at_a_time_and_after_the_return() {
    let mut machine = with_calls(&[
        0xE0F, 0xE80, 0xB10, 0xE2F, 0xB12, 0xE21, // both masks
        0xF48, 0xF63, 0xF64, // EI; INC M3; INC M4
    ]);
    machine.steps(6);
    let mut state = machine.chip.state().clone();
    state.interrupt(Source::Clock).factor = 1;
    state.interrupt(Source::Timer).factor = 1;
    machine.chip.resume(state);
    // The one after EI is still done.
    assert_eq!(machine.steps(2).memory[3], 1);
    assert_eq!(machine.steps(1).counter, 0x10C);
    assert_eq!(machine.chip.state().flags & 8, 0);
    // The whole routine of the timer, with its RET, and only then the clock.
    let state = machine.steps(8);
    assert_eq!((state.counter, state.memory[1], state.memory[0]), (0x208, 1, 0));
    assert_eq!(machine.steps(1).counter, 0x102);
    let state = machine.steps(9);
    assert_eq!((state.counter, state.memory[..5].to_vec()), (0x209, vec![1, 1, 0, 1, 1]));
}

#[test]
fn a_halt_that_lets_nothing_in_is_the_end() {
    let mut machine = Machine::new(&[(START, &[0xFF8])]);
    assert_eq!(machine.chip.step(&machine.rom), Err(Stop::Asleep));
    // PSET 18; JP 00, behind the last page of the program
    let mut machine = Machine::new(&[(START, &[0xE58, 0x000])]);
    machine.steps(2);
    assert_eq!(machine.chip.step(&machine.rom), Err(Stop::Outside));
}

#[test]
fn the_timer_counts_down_and_begins_again() {
    // Y=F26, 5 and 1: from 21; X=F79: 4, 1,024 in a second; X=F78: load and run
    let mut machine = Machine::new(&[(START, &[0xE0F, 0xE90, 0xE80, 0x826, 0xE75, 0xE71, 0xB79, 0xE24, 0xB78, 0xE23])]);
    let state = machine.steps(10);
    assert_eq!((state.timer, state.is_counting), (21, true));
    machine.run(20 * 32);
    assert_eq!((machine.chip.state().timer, machine.chip.state().is_pending(Source::Timer)), (1, false));
    machine.run(32);
    let state = machine.chip.state();
    assert_eq!((state.timer, state.interrupts[Source::Timer as usize].factor), (21, 1));
}

#[test]
fn the_buzzer_gets_weaker_with_its_envelope() {
    let mut machine = Machine::new(&[(
        START,
        // X=F74: LDPX 2, LD 1; X=F54: LD 7
        &[0xE0F, 0xE80, 0xB74, 0xE62, 0xE21, 0xB54, 0xE27],
    )]);
    machine.steps(6);
    assert_eq!(machine.chip.tone(), None);
    machine.steps(1);
    let tone = machine.chip.tone().expect("it is on");
    assert_eq!((tone.centihertz(), tone.duty()), (273_066, 500));
    machine.run(CLOCK / 16 + 10);
    assert_eq!(machine.chip.tone().map(Tone::duty), Some(11_000 / 24));
    machine.run(CLOCK);
    assert_eq!(machine.chip.tone().map(Tone::duty), Some(5_000 / 24));
}

#[test]
fn a_short_tone_ends_by_itself() {
    // X=F75: LD 8
    let mut machine = Machine::new(&[(START, &[0xE0F, 0xE80, 0xB75, 0xE28, 0xEC2, 0xB20])]);
    assert_eq!(machine.steps(5).a, 8);
    assert!(machine.chip.tone().is_some());
    machine.run(CLOCK / 32);
    assert_eq!(machine.chip.tone(), None);
}

#[test]
fn a_key_calls_as_it_leaves_what_it_is_compared_with() {
    // X=F41: LD 7; X=F14: LD 4
    let mut machine = Machine::new(&[(START, &[0xE0F, 0xE80, 0xB41, 0xE27, 0xB14, 0xE24])]);
    machine.steps(6);
    machine.chip.set_keys(UP & !1);
    assert!(!machine.chip.state().is_pending(Source::Keys));
    machine.chip.set_keys(UP & !4);
    assert!(machine.chip.state().is_pending(Source::Keys));
}

#[test]
fn a_dot_is_where_the_program_put_it() {
    // X=F71: LD 0; X=E8F: LD 2, which is column 7 and row 8 + 4 + 1
    let mut machine = Machine::new(&[(START, &[0xE0F, 0xE80, 0xB71, 0xE20, 0xE0E, 0xE80, 0xB8F, 0xE22])]);
    machine.steps(8);
    let dark = |chip: &Chip| {
        let dots = (0..16).flat_map(|row| (0..40).map(move |column| (column, row)));
        dots.filter(|(column, row)| chip.is_dark(*column, *row)).collect::<Vec<_>>()
    };
    assert_eq!(dark(&machine.chip), [(7, 13)]);
    let mut state = machine.chip.state().clone();
    state.registers[0x71] = 8;
    machine.chip.resume(state);
    assert_eq!(dark(&machine.chip), []);
}
