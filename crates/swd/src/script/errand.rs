// SPDX-License-Identifier: GPL-3.0-only

use super::run::Why;
use crate::cortex::{Core, Trouble};
use crate::memory::Want;
use crate::probe::{Event, Job, Probe, Work};
use crate::pulses::Next;

/// What a command does with the memory of the chip.
#[derive(Clone, Debug)]
pub enum Errand {
    Read(u32),
    Write {
        address: u32,
        value: u32,
    },
    /// Keeps the bits of the mask.
    Modify {
        address: u32,
        value: u32,
        mask: u32,
    },
    Core(Core),
}

/// An [`Errand`] through one access port, which begins anew when the wire fails.
#[derive(Clone, Debug)]
pub struct Running {
    errand: Errand,
    /// As it was, to begin anew.
    whole: Errand,
    port: u8,
    /// How many words were asked for.
    step: u8,
    work: Option<Work>,
    word: u32,
    tries: u16,
}

impl Running {
    pub fn new(errand: Errand, port: u8, tries: u16) -> Self {
        Self { whole: errand.clone(), errand, port, step: 0, work: None, word: 0, tries }
    }

    pub fn next(&mut self, probe: &mut Probe, heard: u64) -> Next<Result<u32, Why>> {
        let mut heard = heard;
        loop {
            if let Some(work) = &mut self.work {
                match work.next(probe, heard) {
                    Event::Pulses(pulses) => return Next::Pulses(pulses),
                    Event::Word(_) => continue,
                    Event::Done(Ok(word)) => self.word = word,
                    Event::Done(Err(trouble)) => {
                        self.tries -= 1;
                        if self.tries == 0 {
                            self.work = None;
                            return Next::Done(Err(Why::Wire(trouble)));
                        }
                        self.errand = self.whole.clone();
                        self.step = 0;
                    }
                }
            }
            heard = 0;
            let job = match self.want() {
                Want::Read(address) => Job::ReadWord { port: self.port, address },
                Want::Write { address, value } => Job::WriteWord { port: self.port, address, value },
                Want::Done(result) => {
                    self.work = None;
                    return Next::Done(result.map_err(Why::Core));
                }
            };
            self.step += 1;
            self.work = Some(Work::new(job));
        }
    }

    fn want(&mut self) -> Want<Result<u32, Trouble>> {
        match (&mut self.errand, self.step) {
            (Errand::Read(address) | Errand::Modify { address, .. }, 0) => Want::Read(*address),
            (Errand::Write { address, value }, 0) => Want::Write { address: *address, value: *value },
            (Errand::Modify { address, value, mask }, 1) => {
                Want::Write { address: *address, value: self.word & *mask | *value }
            }
            (Errand::Read(_) | Errand::Write { .. } | Errand::Modify { .. }, _) => Want::Done(Ok(self.word)),
            (Errand::Core(core), _) => core.next(self.word),
        }
    }
}
