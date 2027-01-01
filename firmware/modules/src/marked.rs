// SPDX-License-Identifier: GPL-3.0-only

//! The values of an area on their way between the firmware and a part: where each is, and a [`Label`] that says what is
//! there. Both sides are built from the same sources, so the same label means the same type.

#![allow(unsafe_code)]

use core::{marker::PhantomData, ptr::NonNull};

use oxiflipper_ui::{Area, Cases, Label, Sort};

/// The [`Cases`] of the device.
pub enum Marked {}

#[derive(Clone, Copy)]
pub struct Seen<'a> {
    at: NonNull<u8>,
    /// None when nothing is there yet.
    label: Option<Label>,
    _value: PhantomData<&'a ()>,
}

pub struct Lent<'a> {
    at: NonNull<u8>,
    label: Label,
    /// For a place, whether its value is there.
    is_filled: Option<&'a mut bool>,
    _value: PhantomData<&'a mut ()>,
}

impl Seen<'_> {
    /// Copies it to a place for a value with this label, and says whether it is one.
    ///
    /// # Safety
    /// Nobody else has that place, and it is wide enough for such a value.
    pub unsafe fn copy_to(&self, place: NonNull<u8>, label: Label) -> bool {
        let is_one = self.label == Some(label);
        if is_one {
            let size = label.layout().map_or(0, |layout| layout.size());
            // SAFETY: a value with this label is there, and the place is as the caller promises. All values of an area `Stay`,
            // so their bytes are all that they are.
            unsafe { place.copy_from_nonoverlapping(self.at, size) };
        }
        is_one
    }

    /// A copy of the value. There is none when it is of something else.
    pub fn copy<A: Area, S: Sort>(self) -> Option<S::Of<A>> {
        // SAFETY: it `Stays`, so its bytes are all that it is, and nothing goes wrong when they are there twice.
        Marked::look::<A, S>(self).map(|value| unsafe { NonNull::from(value).read() })
    }

    /// # Safety
    /// The value that the label is of is there, and nobody changes it for as long as this is there.
    pub unsafe fn new(at: NonNull<u8>, label: Option<Label>) -> Self {
        Self { at, label, _value: PhantomData }
    }
}

impl<'a> Lent<'a> {
    /// # Safety
    /// There is a place for a value with this label, and nobody else has it for as long as this is there. The value is there
    /// when the flag says so, and whoever has the flag believes it.
    pub unsafe fn place(at: NonNull<u8>, label: Label, is_filled: &'a mut bool) -> Self {
        Self { at, label, is_filled: Some(is_filled), _value: PhantomData }
    }

    /// Puts a copy of that there, when it is what the place is for. Whoever does it needs to know nothing of the area.
    pub fn copy(self, value: Seen<'_>) {
        let Some(is_filled) = self.is_filled else { return };
        // SAFETY: the place has the size of the label, and nobody else has it. What was there before does not have to be
        // dropped, as it `Stays`.
        *is_filled |= unsafe { value.copy_to(self.at, self.label) };
    }
}

/// The one place where an address gets a type: it is of this value of this area, or there is none.
fn typed<A: Area, S: Sort>(at: NonNull<u8>, label: Label) -> Option<NonNull<S::Of<A>>> {
    is_one(label, const { Label::of::<A, S>() }).then_some(at.cast())
}

/// Apart, because every type would have it once more.
#[inline(never)]
fn is_one(label: Label, wanted: Label) -> bool {
    label == wanted
}

impl Cases for Marked {
    type Seen<'a> = Seen<'a>;
    type Lent<'a> = Lent<'a>;

    fn see<A: Area, S: Sort>(value: &S::Of<A>) -> Self::Seen<'_> {
        Seen { at: NonNull::from(value).cast(), label: Some(const { Label::of::<A, S>() }), _value: PhantomData }
    }

    fn look<A: Area, S: Sort>(seen: Self::Seen<'_>) -> Option<&S::Of<A>> {
        let value = typed::<A, S>(seen.at, seen.label?)?;
        // SAFETY: the label is only there with a value, which nobody changes for as long as `seen` is there.
        Some(unsafe { value.as_ref() })
    }

    fn lend<A: Area, S: Sort>(value: &mut S::Of<A>) -> Self::Lent<'_> {
        let at = NonNull::from(value).cast();
        Lent { at, label: const { Label::of::<A, S>() }, is_filled: None, _value: PhantomData }
    }

    fn open<A: Area, S: Sort>(lent: Self::Lent<'_>) -> Option<&mut S::Of<A>> {
        let mut value = typed::<A, S>(lent.at, lent.label)?;
        let is_there = lent.is_filled.is_none_or(|is_filled| *is_filled);
        // SAFETY: the value is there, and nobody else has it for as long as `lent` is there.
        if is_there { Some(unsafe { value.as_mut() }) } else { None }
    }

    /// Most values are written in place, but some are on the stack for a moment. So each type has a frame of its own.
    #[inline(never)]
    fn begin<A: Area, S: Sort>(place: Self::Lent<'_>)
    where
        S::Of<A>: Default,
    {
        let (Some(to), Some(is_filled)) = (typed::<A, S>(place.at, place.label), place.is_filled) else { return };
        // SAFETY: the place has the size and the alignment of the label, and nobody else has it. What was there before does
        // not have to be dropped, as it `Stays`.
        unsafe { to.write(<S::Of<A>>::default()) };
        *is_filled = true;
    }

    fn take<A: Area, S: Sort>(parcel: Self::Lent<'_>) -> Option<S::Of<A>> {
        // SAFETY: the value was only borrowed until here. It `Stays`, so it is plain bytes: nothing drops it, and nothing goes
        // wrong when they are there twice.
        Self::open::<A, S>(parcel).map(|value| unsafe { NonNull::from(value).read() })
    }

    fn give<A: Area, S: Sort>(mut value: S::Of<A>, to: &mut dyn FnMut(Self::Lent<'_>)) {
        to(Self::lend::<A, S>(&mut value));
    }

    fn peek<'a>(lent: &'a Self::Lent<'_>) -> Self::Seen<'a> {
        let is_there = lent.is_filled.as_ref().is_none_or(|is_filled| **is_filled);
        Seen { at: lent.at, label: is_there.then_some(lent.label), _value: PhantomData }
    }
}
