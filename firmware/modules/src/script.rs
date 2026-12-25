// SPDX-License-Identifier: GPL-3.0-only

//! The two halves of the script engine, each a module of its own: one reads files, and the other runs what was read. They
//! take turns in one place of the memory, and what stays between them is the block of the script.
//!
//! So each half has one thing open at a time, and brings the place for it along, as memory that starts as zeros. Then the
//! list of the modules says how much a half needs, and nobody has to load it to find out.

#![allow(unsafe_code)]

use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::mem::{MaybeUninit, transmute};
use core::ptr::NonNull;

use oxiflipper_script::{Classes, Fault, File, FileDoor, Object, Script, ScriptDoor, prepare};

type OpenFile = unsafe fn(&'static mut [u8], &[u8], &'static mut [u8], Option<Object>) -> Option<NonNull<dyn FileDoor>>;
type OpenScript = unsafe fn(&'static mut [u8], &'static Classes) -> Option<NonNull<dyn ScriptDoor>>;

/// The half that reads.
#[derive(Clone, Copy)]
pub struct Reader {
    prepare: fn(&mut [u8]) -> Result<(), Fault>,
    open: OpenFile,
    close: unsafe fn(),
}

/// The half that runs.
#[derive(Clone, Copy)]
pub struct Runner {
    open: OpenScript,
    close: unsafe fn(),
}

/// What one of them has open. The script is put down when this is dropped.
pub struct Opened<'a, D: ?Sized> {
    door: NonNull<D>,
    close: unsafe fn(),
    _borrowed: PhantomData<&'a mut D>,
}

impl Reader {
    /// What the module says that this code is in.
    pub const HERE: Self = Self { prepare, open: open_file, close: close_file };

    /// Makes a new script in a block, for its first file.
    ///
    /// # Safety
    /// The code of the module is there.
    pub unsafe fn prepare(&self, block: &mut [u8]) -> Result<(), Fault> {
        (self.prepare)(block)
    }

    /// See [`File::open`].
    ///
    /// # Safety
    /// The code of the module stays for `'a`, and nothing else that this opened is still open.
    pub unsafe fn open<'a>(
        &self,
        block: &'a mut [u8],
        name: &[u8],
        scratch: &'a mut [u8],
        names: Option<Object>,
    ) -> Option<Opened<'a, dyn FileDoor + 'a>> {
        // SAFETY: only the lifetimes are others, and what is made of these is gone when `Opened` is, which has the right one.
        let door = unsafe { (self.open)(forever(block), name, forever(scratch), names)? };
        Some(Opened { door, close: self.close, _borrowed: PhantomData })
    }
}

impl Runner {
    /// What the module says that this code is in.
    pub const HERE: Self = Self { open: open_script, close: close_script };

    /// See [`Script::resume`].
    ///
    /// # Safety
    /// The code of the module stays for `'a`, and nothing else that this opened is still open.
    pub unsafe fn open<'a>(
        &self,
        block: &'a mut [u8],
        classes: &'a Classes,
    ) -> Option<Opened<'a, dyn ScriptDoor + 'a>> {
        // SAFETY: as in `Reader::open`.
        let door = unsafe { (self.open)(forever(block), transmute::<&Classes, &'static Classes>(classes))? };
        Some(Opened { door, close: self.close, _borrowed: PhantomData })
    }
}

/// # Safety
/// Nobody uses it for longer than the block is lent.
unsafe fn forever(block: &mut [u8]) -> &'static mut [u8] {
    // SAFETY: only the lifetime is another, and the caller keeps to the one that it had.
    unsafe { transmute::<&mut [u8], &'static mut [u8]>(block) }
}

impl<D: ?Sized> Opened<'_, D> {
    pub fn door(&mut self) -> &mut D {
        // SAFETY: the module made it, it stays until `close`, and it is only reached through here.
        unsafe { self.door.as_mut() }
    }
}

impl<D: ?Sized> Drop for Opened<'_, D> {
    fn drop(&mut self) {
        // SAFETY: this is what was opened last, and it is closed once.
        unsafe { (self.close)() }
    }
}

/// Where a module has what it opened.
struct Place<T>(UnsafeCell<MaybeUninit<T>>);

// SAFETY: all our tasks run in one interrupt, and a module is only used from there.
unsafe impl<T> Sync for Place<T> {}

impl<T> Place<T> {
    const fn new() -> Self {
        Self(UnsafeCell::new(MaybeUninit::uninit()))
    }

    /// # Safety
    /// Nobody has what was here before.
    unsafe fn put(&self, thing: T) -> NonNull<T> {
        // SAFETY: as the caller promises.
        NonNull::from(unsafe { &mut *self.0.get() }.write(thing))
    }

    /// # Safety
    /// Something was put here, was not taken since, and nobody has it any more.
    unsafe fn take(&self) -> T {
        // SAFETY: as the caller promises.
        unsafe { (*self.0.get()).assume_init_read() }
    }
}

static FILE: Place<File<'static, 'static>> = Place::new();
static SCRIPT: Place<Script<'static>> = Place::new();

unsafe fn open_file(
    block: &'static mut [u8],
    name: &[u8],
    scratch: &'static mut [u8],
    names: Option<Object>,
) -> Option<NonNull<dyn FileDoor>> {
    let file = File::open(block, name, scratch, names)?;
    // SAFETY: nothing else is open.
    let door: NonNull<dyn FileDoor> = unsafe { FILE.put(file) };
    Some(door)
}

unsafe fn close_file() {
    // SAFETY: a file is open, and whoever had it is done.
    unsafe { FILE.take() }.close();
}

unsafe fn open_script(block: &'static mut [u8], classes: &'static Classes) -> Option<NonNull<dyn ScriptDoor>> {
    let script = Script::resume(block, classes)?;
    // SAFETY: nothing else is open.
    let door: NonNull<dyn ScriptDoor> = unsafe { SCRIPT.put(script) };
    Some(door)
}

unsafe fn close_script() {
    // SAFETY: a script is open, and whoever had it is done.
    unsafe { SCRIPT.take() }.pause();
}
