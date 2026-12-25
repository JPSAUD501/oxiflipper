// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_storage::{Blocks, Storage};

use crate::{Event, Reason, Tar, Unpacker, Workspace};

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
    let (mut unpacker, mut tar) = (Unpacker::new(path), Tar::new());
    let (input, window, inflate) = work.parts();
    let mut at = 0;
    loop {
        let count = files.read(&mut file, at, input).await.map_err(Reason::reading)?;
        if count == 0 {
            break;
        }
        at += count as u64;
        let mut packed = &input[..count];
        loop {
            let mut bytes = unpacker.next(&mut packed, window, inflate).map_err(|_| Reason::Damaged)?;
            if bytes.is_empty() {
                break;
            }
            while let Some(event) = tar.next(&mut bytes).map_err(|_| Reason::Damaged)? {
                sink.take(files, event).await?;
            }
        }
    }
    unpacker.finish().and_then(|()| tar.finish()).map_err(|_| Reason::Damaged)
}
