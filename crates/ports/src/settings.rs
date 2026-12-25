// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Field, Line, Reader, Writer, header};

/// Keeps the settings, each area's under its own name. It is on the device and not on the card, so they are there
/// without one.
///
/// Neither call waits. What is kept counts at once, and the store writes it down when it has the time.
pub trait Store {
    /// Shows the text that has this name, in one piece or in several. When there is none, it shows nothing.
    fn show(&self, name: &str, text: &mut dyn FnMut(&[u8]));

    /// Keeps a text under this name, in the place of the one before. `fill` writes what comes next at the start of what
    /// it gets, and says how much, until it is none. When all of it does not fit, the one before stays.
    fn keep(&self, name: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept>;
}

/// There is no room for the settings, so the ones from before are what the device starts with the next time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unkept;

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
