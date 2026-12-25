// SPDX-License-Identifier: GPL-3.0-only

//! Calls all that the crates of the device offer, so that `cargo budget` can say what they take.
//!
//! None of it ever does something: it is linked and measured. The linker keeps only what is called, and the compiler
//! folds away what it can work out. So each file here gives the compiler the address of every function of its crate
//! that nobody inside of it calls, and the compiler has to keep these whole, as if anyone could call them with anything.
//! What is generic is named with the types that the device is expected to use.
//!
//! `cargo budget` says when a function is missing. These it cannot say, so they have to be thought of: a table of
//! constants that only the firmware reads, what a `derive` writes, and the other types of what is generic or comes from
//! a macro that is used many times, once one of them is called.
//!
//! A new crate has a dependency in Cargo.toml, a file of its name, and a line in [`CRATES`].

#![no_std]
#![forbid(unsafe_code)]

use core::task::Poll;

/// Keeps functions whole. A generic one that takes a closure is called from a function here, which is kept instead.
macro_rules! keep {
    ($($function:expr),+ $(,)?) => {
        $(core::hint::black_box($function as *const ());)+
    };
}

/// Takes the static memory of something that is there for as long as the device is on. What an area needs while it is
/// open comes from the arena, and is not said here.
macro_rules! resident {
    ($type:ty) => {{
        static ROOM: [core::sync::atomic::AtomicU8; size_of::<$type>()] =
            [const { core::sync::atomic::AtomicU8::new(0) }; size_of::<$type>()];
        core::hint::black_box(&ROOM);
    }};
}

/// Keeps what an iterator does when it is asked for the next one. The call that makes it is another function.
fn iterator<I: Iterator>(iterator: I) {
    keep![I::next];
    core::hint::black_box(&iterator);
}

/// The same for what a future does when it is asked to go on.
fn future<F: Future>(future: F) {
    keep![F::poll];
    core::hint::black_box(&future);
}

/// Takes the place of the hardware: it can take any time, and nothing is known of what comes back.
async fn wait<T>(answer: T) -> T {
    core::future::poll_fn(|_| if core::hint::black_box(true) { Poll::Ready(()) } else { Poll::Pending }).await;
    core::hint::black_box(answer)
}

mod app;
mod badusb;
mod bluetooth;
mod cc1101;
mod design;
mod expansion;
mod files;
mod findmy;
mod gps;
mod hash;
mod hid;
mod infrared;
mod link;
mod modules;
mod nfc;
mod parts;
mod ports;
mod protocol;
mod script;
mod signal;
mod st25r3916;
mod storage;
mod subghz;
mod turns;
mod u2f;
mod ui;

/// Each by the name of its crate, without `oxiflipper`.
pub const CRATES: &[(&str, fn())] = &[
    ("app", app::call),
    ("badusb", badusb::call),
    ("bluetooth", bluetooth::call),
    ("cc1101", cc1101::call),
    ("design", design::call),
    ("expansion", expansion::call),
    ("files", files::call),
    ("findmy", findmy::call),
    ("gps", gps::call),
    ("hash", hash::call),
    ("hid", hid::call),
    ("infrared", infrared::call),
    ("link", link::call),
    ("modules", modules::call),
    ("nfc", nfc::call),
    ("parts", parts::call),
    ("ports", ports::call),
    ("protocol", protocol::call),
    ("script", script::call),
    ("signal", signal::call),
    ("st25r3916", st25r3916::call),
    ("storage", storage::call),
    ("subghz", subghz::call),
    ("turns", turns::call),
    ("u2f", u2f::call),
    ("ui", ui::call),
];

/// What calls one crate, found while compiling so that nothing of the others is in the program.
pub const fn only(name: &str) -> fn() {
    let mut at = 0;
    while at < CRATES.len() {
        if is_same(CRATES[at].0.as_bytes(), name.as_bytes()) {
            return CRATES[at].1;
        }
        at += 1;
    }
    assert!(name.is_empty(), "this crate has no line in CRATES");
    || {}
}

pub fn all() {
    for (_, call) in CRATES {
        // Called where the compiler cannot see it, so that its own size is known and not counted.
        core::hint::black_box(call)();
    }
}

const fn is_same(one: &[u8], other: &[u8]) -> bool {
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == one.len() && at == other.len()
}
