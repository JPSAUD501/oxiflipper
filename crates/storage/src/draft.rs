// SPDX-License-Identifier: GPL-3.0-only

const START: &[u8] = b".oxiflip-";
const END: &[u8] = b".part";

/// The longest name that a draft has, in bytes.
pub const LONGEST_DRAFT: usize = 64;

/// Whether this is what the firmware calls a file until all of it is there: `.oxiflip-`, then what it is for, then
/// `.part`. Nothing else has such a name, so one that nobody writes any more can be deleted without a question. They are
/// in the root of the card, or in the folder of an app right in `apps_data`, and nobody looks for them anywhere else.
pub const fn is_draft(name: &str) -> bool {
    let name = name.as_bytes();
    let is_long_enough = name.len() > START.len() + END.len();
    is_long_enough && name.len() <= LONGEST_DRAFT && has(name, 0, START) && has(name, name.len() - END.len(), END)
}

const fn has(name: &[u8], from: usize, part: &[u8]) -> bool {
    let mut at = 0;
    while at < part.len() {
        if name[from + at] != part[at] {
            return false;
        }
        at += 1;
    }
    true
}
