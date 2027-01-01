// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    oxi::{Operation, Request},
    wire::Reader,
};

impl<'a> Request<'a> {
    /// One whose fields nobody read yet.
    pub const fn unread(operation: Operation, bytes: &'a [u8]) -> Self {
        Self::Unread(operation, bytes, Reader::HERE)
    }
}

/// Whoever reads some of the requests and writes their answers. The code for the others is not there.
pub trait Knows {
    const KNOWN: Operations;
}

/// Some of the operations.
#[derive(Clone, Copy)]
pub struct Operations([u32; Operations::WORDS]);

impl Operations {
    const WORDS: usize = Operation::ALL.len().div_ceil(u32::BITS as usize);
    pub const NONE: Self = Self([0; Self::WORDS]);
    pub const ALL: Self = Self::of(Operation::ALL);

    pub const fn of(operations: &[Operation]) -> Self {
        Self::NONE.and_all(operations)
    }

    #[must_use]
    pub const fn and_all(mut self, operations: &[Operation]) -> Self {
        let mut at = 0;
        while at < operations.len() {
            self = self.and(operations[at]);
            at += 1;
        }
        self
    }

    #[must_use]
    pub const fn and(mut self, operation: Operation) -> Self {
        let (word, bit) = Self::place(operation);
        self.0[word] |= bit;
        self
    }

    pub const fn has(self, operation: Operation) -> bool {
        let (word, bit) = Self::place(operation);
        self.0[word] & bit != 0
    }

    const fn place(operation: Operation) -> (usize, u32) {
        let number = operation as usize;
        (number / u32::BITS as usize, 1 << (number % u32::BITS as usize))
    }
}

/// All of them, for a computer that plays all the parts.
pub struct Everyone;

impl Knows for Everyone {
    const KNOWN: Operations = Operations::ALL;
}
