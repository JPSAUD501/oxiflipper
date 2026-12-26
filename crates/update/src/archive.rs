// SPDX-License-Identifier: GPL-3.0-only

use crate::{Event, Files, Reason, Tar, Unpacker, Workspace};

/// What is done with an archive as it is read.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Sink<F: Files> {
    async fn take(&mut self, files: &mut F, event: Event<'_>) -> Result<(), Reason>;

    /// So much of 100 of the archive was read.
    fn passed(&mut self, _percent: u8) {}
}

/// Reads an archive to its end, with everything that says whether it is whole.
pub async fn read_archive<F: Files>(
    files: &mut F,
    path: &str,
    work: &mut Workspace,
    sink: &mut impl Sink<F>,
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
        sink.passed((at * 100 / file.size().max(1)) as u8);
    }
    unpacker.finish().and_then(|()| tar.finish()).map_err(|_| Reason::Damaged)
}
