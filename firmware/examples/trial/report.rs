// SPDX-License-Identifier: GPL-3.0-only

//! What a program on trial found, where scripts/emulator/trial.py looks for it.

use core::{
    cell::UnsafeCell,
    hint::black_box,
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
    checks: UnsafeCell<[Check; 64]>,
}

/// Apart, because it is large, and most programs keep none.
#[repr(C)]
struct Pictures {
    mark: [u8; 16],
    all: UnsafeCell<[[u8; 1024]; 6]>,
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
// SAFETY: as above.
unsafe impl Sync for Pictures {}

static REPORT: Report = Report {
    mark: *b"oxi trial report",
    is_over: AtomicU32::new(0),
    check_count: AtomicU32::new(0),
    picture_count: AtomicU32::new(0),
    checks: UnsafeCell::new([Check { what: [0; _], got: 0, wanted: 0 }; _]),
};

static PICTURES: Pictures = Pictures { mark: *b"oxi trial images", all: UnsafeCell::new([[0; _]; _]) };

/// There is one in each program.
pub struct Findings;

impl Findings {
    pub fn check(&mut self, what: &str, got: u32, wanted: u32) {
        let at = REPORT.check_count.load(Relaxed);
        // SAFETY: there is one `Findings`, and it is borrowed for as long.
        let check = unsafe { &mut (&mut *REPORT.checks.get())[at as usize] };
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
        // SAFETY: as above.
        let kept = unsafe { &mut (&mut *PICTURES.all.get())[at as usize] };
        let places = kept.as_chunks_mut().0;
        places.iter_mut().zip(picture.strips()).for_each(|(place, strip)| *place = *strip);
        // Only the script reads them, so the compiler would leave them out.
        black_box(&PICTURES);
        REPORT.picture_count.store(at + 1, Relaxed);
    }

    /// It has found all there is.
    pub fn end(self) {
        REPORT.is_over.store(1, Relaxed);
    }
}
