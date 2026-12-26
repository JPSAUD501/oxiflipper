// SPDX-License-Identifier: GPL-3.0-only

/// What a job on the memory of the chip wants next. Its `next` takes the word of the last read. A word that cannot be
/// read or written ends such a job, which is then dropped: whoever runs it knows why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Want<T> {
    /// The word at this address.
    Read(u32),
    Write {
        address: u32,
        value: u32,
    },
    Done(T),
}
