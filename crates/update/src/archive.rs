// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_archive::Archive;
use oxiflipper_storage::{Blocks, Storage};

use crate::{Event, Reason, Workspace};

/// What is done with an archive as it is read.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Sink<B: Blocks> {
    async fn take(&mut self, files: &mut Storage<B>, event: Event<'_>) -> Result<(), Reason>;
}

/// Reads an archive to its end, with everything that says whether it is whole.
pub async fn read_archive<B: Blocks>(
    files: &mut Storage<B>,
    path: &str,
    work: &mut Workspace,
    sink: &mut impl Sink<B>,
) -> Result<(), Reason> {
    let mut file = files.open(path).await.map_err(Reason::reading)?;
    let mut archive = Archive::new(path);
    let Workspace { window, input, .. } = work;
    let mut at = 0;
    loop {
        let count = files.read(&mut file, at, input).await.map_err(Reason::reading)?;
        if count == 0 {
            break;
        }
        at += count as u64;
        let mut packed = &input[..count];
        while let Some(event) = archive.next(&mut packed, window).map_err(|_| Reason::Damaged)? {
            sink.take(files, event).await?;
        }
    }
    archive.finish().map_err(|_| Reason::Damaged)
}
