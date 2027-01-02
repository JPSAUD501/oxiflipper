// SPDX-License-Identifier: GPL-3.0-only

//! How a mod that opens comes to its memory. Nobody needs that while it is open, so a firmware can have the code for it
//! somewhere else.

use oxiflipper_ports::{Errands, PlainFiles, Stand, mods::Trouble};

use super::{file::Stored, opening::Opening, path};
use crate::{cage::Placed, errand, package::Loading};

/// How much of an app is read before whoever else waits for the same stack gets it, in bytes.
const AT_ONCE: u32 = 8 * 1024;

impl Opening<'_> {
    /// Puts it in memory, of which this is all and `base` the address.
    pub async fn load<E: Errands>(&self, errands: &E, into: &mut [u8], base: u32) -> Result<Placed, Trouble> {
        let (mut coming, mut done) = (None, Ok(None));
        while let Ok(None) = done {
            errand(errands, &mut |here| done = self.load_on(here, &mut coming, into, base)).await;
        }
        done?.ok_or(Trouble::Failed)
    }

    fn load_on(
        &self,
        here: Stand<'_>,
        coming: &mut Option<(Stored, Loading)>,
        into: &mut [u8],
        base: u32,
    ) -> Result<Option<Placed>, Trouble> {
        let files = PlainFiles::new(self.card, here);
        if let Some((stored, loading)) = coming {
            return Ok(loading.go_on(&mut stored.on(files), into, AT_ONCE)?);
        }
        let mut stored = Stored::open(files, path(self.ready.path.as_str())?)?;
        let loading = Loading::begin(&mut stored.on(files), &self.ready.allowed, into, base)?;
        *coming = Some((stored, loading));
        Ok(None)
    }
}
