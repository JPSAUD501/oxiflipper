// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_archive::Archive;

use crate::{Event, Files, Reason, Workspace};

/// What is done with an archive as it is read.
pub trait Sink {
    fn take(&mut self, files: &mut dyn Files, event: Event<'_>) -> Result<(), Reason>;
}

/// Reads an archive to its end, with everything that says whether it is whole.
#[inline(never)]
pub fn read_archive(
    files: &mut dyn Files,
    path: &str,
    work: &mut Workspace,
    sink: &mut dyn Sink,
) -> Result<(), Reason> {
    let mut file = files.open(path).map_err(Reason::reading)?;
    let mut archive = Archive::new();
    archive.begin(path);
    let (input, window) = work.parts();
    let mut at = 0;
    loop {
        let count = files.read(&mut file, at, input).map_err(Reason::reading)?;
        if count == 0 {
            break;
        }
        at += count as u64;
        let mut packed = &input[..count];
        while let Some(event) = archive.next(&mut packed, window).map_err(|_| Reason::Damaged)? {
            sink.take(files, event)?;
        }
    }
    archive.finish().map_err(|_| Reason::Damaged)
}
