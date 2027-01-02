// SPDX-License-Identifier: GPL-3.0-only

/// Where the core goes on after a call, from everything on a stack: the addresses in the code with a call right before
/// them, the last call first. Some may be left over from calls that had ended. `before` gives the two halves of the four
/// bytes before an address in the code, and nothing for any other.
pub fn callers(
    stack: impl Iterator<Item = u32>,
    before: impl Fn(u32) -> Option<[u16; 2]>,
) -> impl Iterator<Item = u32> {
    stack.filter(move |word| {
        word & 1 == 1
            && before(word & !1).is_some_and(|[first, second]| {
                // BL, or BLX with a register, or a short call of the firmware: SVC, UDF, and what is no instruction.
                first & 0xf800 == 0xf000 && second & 0xd000 == 0xd000
                    || second & 0xff87 == 0x4780
                    || matches!(second, 0xde00..=0xdfff | 0xb700..=0xb8ff)
            })
    })
}

#[cfg(test)]
mod tests {
    use super::callers;

    /// `bl` is 0xf7ff 0xfffe with nothing filled in, `blx r3` is 0x4798, and `svc 7` is 0xdf07, as an assembler makes them.
    #[test]
    fn only_what_follows_a_call_is_a_caller() {
        let code = |address| match address {
            0x0800_0100 => Some([0xf7ff, 0xfffe]),
            0x0800_0200 => Some([0x0000, 0x4798]),
            0x0800_0300 => Some([0x4604, 0x2000]),
            0x0800_0400 => Some([0x4604, 0xdf07]),
            _ => None,
        };
        let stack = [0x0800_0101, 7, 0x0800_0301, 0x0800_0200, 0x2000_0001, 0x0800_0201, 0x0800_0401];
        assert!(callers(stack.into_iter(), code).eq([0x0800_0101, 0x0800_0201, 0x0800_0401]));
    }
}
