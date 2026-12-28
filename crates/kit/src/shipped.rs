// SPDX-License-Identifier: GPL-3.0-only

/// A file that comes with the app, for a table or a list that is too large to be in memory all the time.
///
/// It stays in the package of the app, so there is nothing to copy to the card and nothing that can be missing there. The
/// app reads it with [`Files`](crate::Files) as `/assets/` and its name, and nobody changes it.
#[derive(Clone, Copy, Debug)]
pub struct Shipped {
    /// Letters without accents, digits, `_`, `-`, `.` and spaces, and `/` between folders: `metro/lines.txt`.
    pub name: &'static str,
    pub bytes: &'static [u8],
}

impl Shipped {
    /// `Shipped::new("lines.txt", include_bytes!("../files/lines.txt"))`
    pub const fn new(name: &'static str, bytes: &'static [u8]) -> Self {
        Self { name, bytes }
    }
}

/// The name of a file that comes with the app, out of the one that [`Files`](crate::Files) takes. The folder of all of them
/// is "", and none is that it is a name on the card.
pub fn shipped_name(name: &str) -> Option<&str> {
    let rest = name.strip_prefix("/assets")?;
    if rest.is_empty() { Some(rest) } else { rest.strip_prefix('/') }
}
