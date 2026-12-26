// SPDX-License-Identifier: GPL-3.0-only

//! What a program on trial found, where scripts/emulator/trial.py looks for it.

use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use oxiflipper_design::Frame;

/// The script finds it in the memory by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    is_over: AtomicU32,
    check_count: AtomicU32,
    picture_count: AtomicU32,
    more: UnsafeCell<More>,
}

#[repr(C)]
struct More {
    checks: [Check; 64],
    pictures: [[u8; 1024]; 6],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Check {
    what: [u8; 56],
    got: u32,
    wanted: u32,
}

// SAFETY: only `Findings` reaches what is not an atomic, and a program has the only one.
unsafe impl Sync for Report {}

static REPORT: Report = Report {
    mark: *b"oxi trial report",
    is_over: AtomicU32::new(0),
    check_count: AtomicU32::new(0),
    picture_count: AtomicU32::new(0),
    more: UnsafeCell::new(More { checks: [Check { what: [0; _], got: 0, wanted: 0 }; _], pictures: [[0; _]; _] }),
};

/// There is one in each program.
pub struct Findings;

impl Findings {
    fn more(&mut self) -> &mut More {
        // SAFETY: there is one `Findings`, and it is borrowed for as long.
        unsafe { &mut *REPORT.more.get() }
    }

    pub fn check(&mut self, what: &str, got: u32, wanted: u32) {
        let at = REPORT.check_count.load(Relaxed);
        let check = &mut self.more().checks[at as usize];
        check.what.iter_mut().zip(what.bytes()).for_each(|(place, letter)| *place = letter);
        (check.got, check.wanted) = (got, wanted);
        REPORT.check_count.store(at + 1, Relaxed);
    }

    pub fn is(&mut self, what: &str, holds: bool) {
        self.check(what, holds.into(), 1);
    }

    /// A number to know, which is neither right nor wrong.
    #[allow(dead_code, reason = "not every program measures something")]
    pub fn note(&mut self, what: &str, got: u32) {
        self.check(what, got, u32::MAX);
    }

    pub fn keep(&mut self, picture: &Frame) {
        let at = REPORT.picture_count.load(Relaxed);
        let places = self.more().pictures[at as usize].as_chunks_mut().0;
        places.iter_mut().zip(picture.strips()).for_each(|(place, strip)| *place = *strip);
        REPORT.picture_count.store(at + 1, Relaxed);
    }

    /// It has found all there is.
    pub fn end(self) {
        REPORT.is_over.store(1, Relaxed);
    }
}
