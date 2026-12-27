// SPDX-License-Identifier: GPL-3.0-only

//! Where the firmware and an area that is somewhere else meet: the one place in a module that the firmware knows.

#![allow(unsafe_code)]

use core::alloc::Layout;
use core::cell::Cell;
use core::convert::Infallible;
use core::future::Future;
use core::panic::{Location, PanicInfo};
use core::pin::Pin;
use core::ptr::NonNull;

use oxiflipper_script::{Curves, Expressions};

use crate::door::{Area, Desk, Door, Opened, live};
use crate::ports::Ports;
use crate::script::{Reader, Runner};

/// How an area is opened when its type is not known, whether it is in flash or in a module.
#[derive(Clone, Copy)]
pub struct Entry {
    /// The memory that it needs while it is open, for its screens, its work and all that they hold.
    pub room: Layout,
    open: unsafe fn(NonNull<u8>, Ports<'static>) -> NonNull<dyn Door>,
    close: unsafe fn(NonNull<u8>),
}

/// The start of a module, which is the start of its image too.
#[repr(C)]
pub struct Head {
    /// Whom it tells where it panicked. The firmware writes it before anything else. It gets no message, so that no module
    /// has the code that would put one together.
    panicked: Cell<Panicked>,
    pub brings: Brings,
}

/// What a module is for.
#[derive(Clone, Copy)]
pub enum Brings {
    Area(Entry),
    /// The two halves of the script engine.
    Reader(Reader),
    Runner(Runner),
    /// What the engine has beside them, for the scripts that use it.
    Expressions(Expressions),
    Curves(Curves),
}

pub type Panicked = fn(Option<&Location<'_>>) -> !;

// SAFETY: all our tasks run in one interrupt, and a module is only used from there.
unsafe impl Sync for Head {}

/// All that an open area has. What comes first refers to what comes after it, and is dropped before it.
struct Placed<A: Area, F: 'static> {
    door: Opened<'static, A, F>,
    live: F,
    held: A::Held,
    desk: Desk<A>,
}

type Live<A, F> = fn(&'static Desk<A>, &'static mut <A as Area>::Held, Ports<'static>) -> F;

impl Entry {
    pub const fn of<A: Area>() -> Self {
        /// Nobody can write down the type of a future, but the compiler can find it out.
        const fn with<A: Area, F: Future<Output = Infallible> + 'static>(_: Live<A, F>) -> Entry {
            Entry { room: Layout::new::<Placed<A, F>>(), open: open::<A>, close: close::<A, F> }
        }
        with(live::<A>)
    }

    /// # Safety
    /// `place` is as wide as [`room`](Self::room) asks, and nobody else uses it until [`close`](Self::close). What `ports`
    /// borrow, and the code that this entry leads to, stay for as long.
    pub unsafe fn open(&self, place: NonNull<u8>, ports: Ports<'_>) -> NonNull<dyn Door> {
        // SAFETY: only the lifetime is another one, and the caller sees to it.
        let ports = unsafe { core::mem::transmute::<Ports<'_>, Ports<'static>>(ports) };
        // SAFETY: as the caller promises.
        unsafe { (self.open)(place, ports) }
    }

    /// # Safety
    /// This entry opened an area at `place`, this is the first time that it is closed since, and nobody has its door.
    pub unsafe fn close(&self, place: NonNull<u8>) {
        // SAFETY: as the caller promises.
        unsafe { (self.close)(place) }
    }
}

unsafe fn open<A: Area>(place: NonNull<u8>, ports: Ports<'static>) -> NonNull<dyn Door> {
    // SAFETY: the same promise.
    unsafe { put(place, ports, live::<A>) }
}

unsafe fn put<A: Area, F: Future<Output = Infallible> + 'static>(
    place: NonNull<u8>,
    ports: Ports<'static>,
    live: Live<A, F>,
) -> NonNull<dyn Door> {
    let placed = place.cast::<Placed<A, F>>().as_ptr();
    // SAFETY: the place is wide enough and nobody else's. Each part is written before something refers to it, and none moves
    // until `close`.
    unsafe {
        let (desk, held, work) = (&raw mut (*placed).desk, &raw mut (*placed).held, &raw mut (*placed).live);
        desk.write(Desk::default());
        held.write(A::Held::default());
        work.write(live(&*desk, &mut *held, ports));
        let door = &raw mut (*placed).door;
        door.write(Opened { desk: &*desk, live: Pin::new_unchecked(&mut *work) });
        NonNull::new_unchecked(door as *mut dyn Door)
    }
}

unsafe fn close<A: Area, F: 'static>(place: NonNull<u8>) {
    // SAFETY: `put` wrote it.
    unsafe { place.cast::<Placed<A, F>>().drop_in_place() }
}

impl Head {
    #[doc(hidden)]
    pub const fn new(brings: Brings) -> Self {
        fn nobody(_: Option<&Location<'_>>) -> ! {
            loop {
                core::hint::spin_loop();
            }
        }
        Self { panicked: Cell::new(nobody), brings }
    }

    pub fn tell_panics_to(&self, whom: Panicked) {
        self.panicked.set(whom);
    }

    #[doc(hidden)]
    pub fn panic(&self, info: &PanicInfo<'_>) -> ! {
        self.panicked.get()(info.location())
    }
}

/// Makes a program a module that opens this area, or that brings something else.
#[macro_export]
macro_rules! module {
    ($area:ty) => {
        $crate::module!(brings $crate::entry::Brings::Area($crate::entry::Entry::of::<$area>()));
    };
    (brings $brings:expr) => {
        #[used]
        #[unsafe(no_mangle)]
        #[unsafe(link_section = ".head")]
        static HEAD: $crate::entry::Head = $crate::entry::Head::new($brings);

        $crate::borrow_from_the_firmware!();

        #[panic_handler]
        fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
            HEAD.panic(info)
        }
    };
}
