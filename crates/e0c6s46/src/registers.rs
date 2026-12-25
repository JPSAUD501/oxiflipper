// SPDX-License-Identifier: GPL-3.0-only

//! What is around the processor, as its program sees it: the registers from F00 to F7F, and the time that goes by.

use crate::{
    CLOCK,
    buzzer::Tone,
    chip::Chip,
    state::{Interrupt, Source},
};

/// The buzzer does not sound on its own while this bit of F54 is set.
const QUIET: u8 = 8;
const ENVELOPE: u8 = 1;
const SLOW: u8 = 2;

impl Chip {
    /// What an input has nothing connected to reads as 0: K10 to K13, and the ports P. The battery is always good.
    pub(crate) fn read_register(&mut self, at: u8) -> u8 {
        let kept = self.state.registers[usize::from(at)];
        match at {
            0x00..=0x05 => self.of_register(at).map_or(0, |interrupt| core::mem::take(&mut interrupt.factor)),
            0x10..=0x15 => self.of_register(at).map_or(0, |interrupt| interrupt.mask),
            0x20 => self.clock_count() & 0xF,
            0x21 => self.clock_count() >> 4,
            0x24 => self.state.timer & 0xF,
            0x25 => self.state.timer >> 4,
            0x26 => self.state.reload & 0xF,
            0x27 => self.state.reload >> 4,
            0x40 => self.keys,
            0x73 => kept & 7,
            0x75 => kept & (SLOW | ENVELOPE) | u8::from(self.buzzer.is_shooting()) << 3,
            0x78 => u8::from(self.state.is_counting),
            0x30 | 0x31 | 0x41 | 0x50..=0x54 | 0x70..=0x72 | 0x74 | 0x79 | 0x7A | 0x7B => kept,
            _ => 0,
        }
    }

    pub(crate) fn write_register(&mut self, at: u8, value: u8) {
        let before = core::mem::replace(&mut self.state.registers[usize::from(at)], value);
        let now = self.state.cycles;
        match at {
            0x10..=0x15 => {
                if let Some(source) = Source::of_register(at & 0xF) {
                    let interrupt = self.state.interrupt(source);
                    *interrupt = source.fit(Interrupt { mask: value, ..*interrupt });
                }
            }
            0x26 => self.state.reload = self.state.reload & 0xF0 | value,
            0x27 => self.state.reload = self.state.reload & 0xF | value << 4,
            // What the envelope does as the buzzer comes on is not in the manual. Here it begins again.
            0x54 if before & QUIET != 0 && value & QUIET == 0 => self.buzzer.restart(now),
            0x75 => {
                if value & 4 != 0 || value & ENVELOPE != 0 && before & ENVELOPE == 0 {
                    self.buzzer.restart(now);
                }
                if value & 8 != 0 && self.is_quiet() {
                    self.buzzer.shoot(now, self.state.registers[0x74] & 8 != 0);
                }
            }
            0x76 if value & 2 != 0 => self.state.second = now,
            0x78 => {
                if value & 2 != 0 {
                    self.state.timer = self.state.reload;
                }
                let is_counting = value & 1 != 0;
                if is_counting && !self.state.is_counting {
                    self.state.counted = now;
                }
                self.state.is_counting = is_counting;
            }
            _ => {}
        }
    }

    fn of_register(&mut self, at: u8) -> Option<&mut Interrupt> {
        Source::of_register(at & 0xF).map(|source| self.state.interrupt(source))
    }

    fn is_quiet(&self) -> bool {
        self.state.registers[0x54] & QUIET != 0
    }

    /// What is heard now.
    pub fn tone(&self) -> Option<Tone> {
        let [pitch, shape] = [self.state.registers[0x74], self.state.registers[0x75]];
        let is_heard = !self.is_quiet() || self.buzzer.is_shooting();
        is_heard.then(|| self.buzzer.tone(pitch, !self.is_quiet() && shape & ENVELOPE != 0))
    }

    /// 256 to a second.
    fn clock_count(&self) -> u8 {
        (self.state.cycles.wrapping_sub(self.state.second) / (CLOCK / 256)) as u8
    }

    /// Time goes by. It is at most a second at once.
    pub(crate) fn pass(&mut self, cycles: u32) {
        let from = self.state.cycles.wrapping_sub(self.state.second);
        let to = from + cycles;
        self.state.cycles = self.state.cycles.wrapping_add(cycles);
        // 32, 8, 2 and 1 in a second.
        for (bit, period) in [CLOCK / 32, CLOCK / 8, CLOCK / 2, CLOCK].into_iter().enumerate() {
            if to / period != from / period {
                self.state.interrupt(Source::Clock).factor |= 1 << bit;
            }
        }
        if to >= CLOCK {
            self.state.second = self.state.second.wrapping_add(CLOCK);
        }
        self.run_timer();
        self.buzzer.pass(self.state.cycles, self.state.registers[0x75] & SLOW != 0);
    }

    /// How many cycles the programmable timer takes for one count. With 0 and 1 it counts what comes in at K03. Nothing
    /// is connected there, and 256 in a second is what the program of a toy gets in Momentum whatever it chooses, so
    /// that is what a saved one goes on with.
    fn timer_period(&self) -> u32 {
        match self.state.registers[0x79] & 7 {
            0 | 1 => CLOCK / 256,
            choice => CLOCK / (256 << (choice - 2)),
        }
    }

    fn run_timer(&mut self) {
        let period = self.timer_period();
        while self.state.is_counting && self.state.cycles.wrapping_sub(self.state.counted) >= period {
            self.state.counted = self.state.counted.wrapping_add(period);
            self.state.timer = self.state.timer.wrapping_sub(1);
            if self.state.timer == 0 {
                self.state.timer = self.state.reload;
                self.state.interrupt(Source::Timer).factor = 1;
            }
        }
    }

    /// Puts the times of a state from elsewhere where one of ours could be.
    pub(crate) fn mend_times(&mut self) {
        let state = &mut self.state;
        state.second = state.cycles.wrapping_sub(state.cycles.wrapping_sub(state.second) % CLOCK);
        if state.cycles.wrapping_sub(state.counted) > CLOCK / 256 {
            state.counted = state.cycles;
        }
    }

    /// The four inputs K00 to K03 from here on, one to a bit. The program is called when those that it asked for
    /// stop being what it compares them with.
    pub fn set_keys(&mut self, keys: u8) {
        let (compared, mask) = (self.state.registers[0x41], self.state.interrupt(Source::Keys).mask);
        let is_same = |keys: u8| (keys ^ compared) & mask == 0;
        if is_same(self.keys) && !is_same(keys & 0xF) {
            self.state.interrupt(Source::Keys).factor = 1;
        }
        self.keys = keys & 0xF;
    }

    /// Whether the display shows a dot, of the 40 columns and 16 rows that the chip can drive.
    pub fn is_dark(&self, column: usize, row: usize) -> bool {
        let choice = self.state.registers[0x71];
        if choice & 4 != 0 {
            return true;
        }
        let at = row / 8 * 0x50 + column * 2 + row % 8 / 4;
        choice & 8 == 0 && self.display.get(at).is_some_and(|digit| digit >> (row % 4) & 1 != 0)
    }
}
