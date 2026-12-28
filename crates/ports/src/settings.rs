// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_files::{Field, Line, Reader, Writer, header};

/// Keeps the settings, each area's under its own name. It is on the device and not on the card, so they are there
/// without one.
///
/// Neither call waits. What is kept counts at once, and the store writes it down when it has the time.
pub trait Store {
    /// Shows what has this name, in one piece or in several. When there is none, it shows nothing.
    fn show(&self, name: &str, text: &mut dyn FnMut(&[u8]));

    /// Keeps something under this name, in the place of the one before. `fill` writes what comes next at the start of what
    /// it gets, and says how much, until it is none. When all of it does not fit, the one before stays.
    fn keep(&self, name: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept>;

    /// How many bytes nobody uses, beside all that is kept here.
    fn free(&self) -> usize;

    /// Something is kept here that could not be written down, so it counts only until the device turns off.
    fn is_failing(&self) -> bool;
}

/// The name that the store has for what the person set, all of it in one value.
pub const CHOSEN: &str = "settings";

/// Whoever stands between what the person set and the store, for a copy of it on the card.
pub trait Chosen {
    /// The store gets now what was set a moment ago, and not only when nobody is at the keys any more.
    fn keep_now(&self);

    /// Whether the store has it. Before that it says that it will wake whoever asked.
    fn poll_kept(&self, cx: &mut Context<'_>) -> Poll<()>;

    /// The files of the settings on the card are those of a copy now, and are to count here.
    fn restored(&self);
}

/// Why something is not kept. What was there before stays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unkept {
    /// Others are to be written down first, which takes a moment. Later there is room for it.
    NotYet,
    /// It is longer than what has this name may be, or nothing has this name.
    Never,
}

/// The settings of an area. What a person never changed is what `Default` says.
pub trait Stored: Default {
    /// The name of the area.
    const NAME: &str;

    /// Takes a field that it knows. One that it does not know, or whose value makes no sense, changes nothing: another
    /// version of the firmware wrote it.
    fn read(&mut self, field: Field<'_>);

    fn lines(&self) -> impl Iterator<Item = Line<'_>>;
}

/// The settings that are kept.
#[derive(Clone, Copy)]
pub struct Settings<'p> {
    store: &'p dyn Store,
}

impl<'p> Settings<'p> {
    const KIND: &'static str = "Oxiflipper settings";

    pub const fn new(store: &'p dyn Store) -> Self {
        Self { store }
    }

    pub fn load<S: Stored>(&self) -> S {
        let mut settings = S::default();
        let mut reader = Reader::<256>::new();
        self.store.show(S::NAME, &mut |mut text| {
            while let Some(part) = reader.next(&mut text) {
                part.field.into_iter().for_each(|field| settings.read(field));
            }
        });
        if let Some(field) = reader.finish().and_then(|part| part.field) {
            settings.read(field);
        }
        settings
    }

    pub fn keep<S: Stored>(&self, settings: &S) -> Result<(), Unkept> {
        let mut writer = Writer::new(header(Self::KIND, 1).into_iter().chain(settings.lines()));
        self.store.keep(S::NAME, &mut |room| writer.fill(room))
    }
}
