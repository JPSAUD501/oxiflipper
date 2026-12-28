// SPDX-License-Identifier: GPL-3.0-only

//! Makes a program of an app: its first instruction, and the calls to the firmware. All that needs `unsafe` on the app's
//! side is here, so an app has none. `firmware` trusts nothing of it.
//!
//! With `every`, all apps of `crates/apps` are in it. `cargo apps` makes one static library of that and links each app from
//! there by its own name, so nothing of another app is in a package, and the slow half of the work is done once.

#![no_std]
#![allow(unsafe_code)]

mod memory;

use core::{arch::asm, cell::UnsafeCell, mem::MaybeUninit, panic::PanicInfo};

use oxiflipper_calls::{Call, DESK, Firmware, TooMuch};
use oxiflipper_kit::Origin;
use oxiflipper_modules::callers;

#[doc(hidden)]
pub use oxiflipper_calls::{Inside, Written};
#[doc(hidden)]
pub use oxiflipper_kit::App;

/// Memory that only the app and the firmware know, and never both at a time.
#[doc(hidden)]
#[repr(C, align(8))]
pub struct Own<T>(UnsafeCell<MaybeUninit<T>>);

// SAFETY: an app has one thread, and the firmware only looks while that waits for it.
unsafe impl<T> Sync for Own<T> {}

impl<T> Own<T> {
    pub const fn new(what: T) -> Self {
        Self(UnsafeCell::new(MaybeUninit::new(what)))
    }

    const fn anything() -> Self {
        Self(UnsafeCell::new(MaybeUninit::uninit()))
    }

    pub const fn zeros() -> Self {
        Self(UnsafeCell::new(MaybeUninit::zeroed()))
    }
}

/// The firmware finds it right behind the stack.
#[used]
#[unsafe(link_section = ".bss.app_desk")]
static DESK_MEMORY: Own<[u8; DESK]> = Own::anything();

struct Outside {
    desk: &'static mut [u8; DESK],
}

impl Firmware for Outside {
    fn desk(&mut self) -> &mut [u8; DESK] {
        self.desk
    }

    fn ask(&mut self, length: usize) -> usize {
        call(Call::Ask, length)
    }
}

/// Lets the firmware have what is on the desk, and comes back with how long its answer is.
fn call(call: Call, length: usize) -> usize {
    let mut answer = call.number() as usize;
    // SAFETY: the firmware changes nothing but the desk and this register.
    unsafe { asm!("svc 0", inout("r0") answer, in("r1") length) };
    answer
}

/// All that a program does. `length` is that of the first message.
#[doc(hidden)]
pub fn run<A: App, const ROOM: usize>(
    length: usize,
    inside: &'static Own<Inside<A>>,
    room: &'static Own<[u8; ROOM]>,
) -> ! {
    // SAFETY: this is called once, when the program begins, so nobody else has any of them. Two have a value from the start,
    // and the desk has a message, or zeros, and both are bytes.
    let (inside, room, desk) = unsafe {
        let desk = (*DESK_MEMORY.0.get()).assume_init_mut();
        ((*inside.0.get()).assume_init_mut(), (*room.0.get()).assume_init_mut(), desk)
    };
    let mut outside = Outside { desk };
    let mut length = length;
    loop {
        length = match inside.answer(length, room, &mut outside) {
            Ok(said) => call(Call::Next, said),
            Err(TooMuch) => fail(Call::TooMuch, 0),
        };
    }
}

/// Whoever reads the `PanicInfo` brings the path of every file with a panic into the package.
#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    let stack: *const u32;
    // SAFETY: it only reads where the stack is.
    unsafe { asm!("mov {}, sp", out(reg) stack, options(nomem, nostack, preserves_flags)) };
    fail(Call::Fail, place(stack))
}

/// Where in the code of the app somebody called what panics. 0 when that is not on the stack.
#[inline(never)] // Or what is on the stack here is part of what it looks at.
fn place(stack: *const u32) -> usize {
    // From app.x.
    unsafe extern "C" {
        static _first: u8;
        static _cold_end: u8;
        static _text_end: u8;
    }
    let first = (&raw const _first).addr();
    let code = (&raw const _cold_end).addr() + 4..=(&raw const _text_end).addr();
    let end = DESK_MEMORY.0.get().addr();
    // SAFETY: the stack ends where the desk starts, and all of it can be read.
    let words = (stack.addr()..end).step_by(4).map(|at| unsafe { (at as *const u32).read_volatile() });
    let before = |address: u32| {
        let is_code = code.contains(&(address as usize));
        // SAFETY: the app can read its code.
        is_code.then(|| [4, 2].map(|back| unsafe { ((address - back) as *const u16).read_volatile() }))
    };
    // The call is right before where it would have gone on.
    callers(words, before).next().map_or(0, |caller| (caller & !1) as usize - 2 - first)
}

/// The app never comes back from this.
fn fail(why: Call, at: usize) -> ! {
    call(why, at);
    loop {
        core::hint::spin_loop();
    }
}

/// The notice that has to go with an app, or nothing.
#[doc(hidden)]
pub const fn notice<A: App>() -> &'static str {
    match A::ABOUT.origin {
        Origin::Follows { notice, .. } => notice,
        Origin::Behavior { .. } => "",
    }
}

#[doc(hidden)]
pub const fn bytes<const LENGTH: usize>(text: &str) -> [u8; LENGTH] {
    let mut bytes = [0; LENGTH];
    bytes.copy_from_slice(text.as_bytes());
    bytes
}

/// How long [`shipped`] is.
#[doc(hidden)]
pub const fn shipped_length<A: App>() -> usize {
    let (mut at, mut length) = (0, 0);
    while at < A::FILES.len() {
        length += 8 + A::FILES[at].name.len() + A::FILES[at].bytes.len();
        at += 1;
    }
    length
}

/// The files that come with an app, for the packer: how long the name and the file are, and then both.
#[doc(hidden)]
pub const fn shipped<A: App, const LENGTH: usize>() -> [u8; LENGTH] {
    let mut all = [0; LENGTH];
    let mut rest: &mut [u8] = &mut all;
    let mut at = 0;
    while at < A::FILES.len() {
        let (name, bytes) = (A::FILES[at].name.as_bytes(), A::FILES[at].bytes);
        rest = put(rest, &(name.len() as u32).to_le_bytes());
        rest = put(rest, &(bytes.len() as u32).to_le_bytes());
        rest = put(rest, name);
        rest = put(rest, bytes);
        at += 1;
    }
    all
}

const fn put<'a>(into: &'a mut [u8], bytes: &[u8]) -> &'a mut [u8] {
    let (place, rest) = into.split_at_mut(bytes.len());
    place.copy_from_slice(bytes);
    rest
}

/// Makes a program of the app of this type. The name is what `cargo apps` calls it until it has read its card, and nothing
/// else in the library ends with `.app`. How much stack it gets is not said here, because that is counted in what the
/// compiler made of it.
#[macro_export]
macro_rules! app {
    ($name:ident, $app:ty) => {
        const _: () = {
            #[used]
            #[unsafe(link_section = concat!(".app_card.", stringify!($name)))]
            static CARD: $crate::Written =
                $crate::Written::of::<$app>(env!("CARGO_PKG_VERSION"), env!("CARGO_PKG_AUTHORS"));

            #[used]
            #[unsafe(link_section = concat!(".app_notice.", stringify!($name)))]
            static NOTICE: [u8; $crate::notice::<$app>().len()] = $crate::bytes($crate::notice::<$app>());

            #[used]
            #[unsafe(link_section = concat!(".app_files.", stringify!($name)))]
            static FILES: [u8; $crate::shipped_length::<$app>()] = $crate::shipped::<$app, _>();

            static INSIDE: $crate::Own<$crate::Inside<$app>> = $crate::Own::new($crate::Inside::new());
            #[unsafe(link_section = ".bss.app_room")]
            static ROOM: $crate::Own<[u8; <$app as $crate::App>::ROOM]> = $crate::Own::zeros();

            #[unsafe(naked)]
            #[unsafe(export_name = concat!(stringify!($name), ".app"))]
            #[unsafe(link_section = concat!(".head.", stringify!($name)))]
            extern "C" fn begins() -> ! {
        core::arch::naked_asm!("b.w {run}", run = sym run)
            }

            extern "C" fn run(length: usize) -> ! {
                $crate::run(length, &INSIDE, &ROOM)
            }
        };
    };
}

/// Where the desk is, which is where the stack ends. Only an app that is up to no good needs to know.
#[doc(hidden)]
pub fn desk() -> usize {
    (&raw const DESK_MEMORY).addr()
}

#[cfg(feature = "every")]
mod every {
    macro_rules! programs {
        ($($name:ident, $app:ty;)+) => {
            $(crate::app!($name, $app);)+
        };
    }
    oxiflipper_apps::every_app!(programs);
}
