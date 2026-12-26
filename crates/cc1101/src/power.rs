// SPDX-License-Identifier: GPL-3.0-only

//! How strong the chip sends. A level is a number that the chip only knows as a setting of its amplifier, and neither
//! its order nor its steps say anything: at 433 MHz 0x80 gives 6.3 dBm, 0x8F -4.6 and 0xCF 2. So what each one gives is a
//! table, and a band that allows less than the chip can do gets the levels that fit in it.
//!
//! What a law limits is what leaves the antenna, and nobody knows the antenna here. This is what goes into it.

use crate::Frequency;

/// In halves of a dBm.
type Halves = i16;

/// What a module's amplifier adds to the chip, in dB.
///
/// Assumed: Ebyte promises 19 to 21 dBm of its E07-433M20S and does not say what goes in, and the chip gives 10 at the
/// most there. An amplifier that is near its most adds more to a weak signal than to a strong one, and by how much is
/// written nowhere.
pub const AMPLIFIER_ADDS: i8 = 11;

/// The most of the chip, and of any level that the table does not have.
const MOST: Halves = 2 * 12;

/// Each level at 315, 433, 868 and 915 MHz, in halves of a dBm and rounded up. Typical, at 3.0 V and 25 degrees.
///
/// Read in TI's DN013 (SWRA151A), which has them all, measured with multi-layer inductors. With wire-wound ones the chip
/// gives up to 1.3 dB more at 868 MHz and 1.7 at 915 (tables 37 and 39 of the data sheet, SWRS061I). Which ones a device
/// has is not known, so here every level of those two has that much more. 0x61 to 0x6F are not here: the data sheet
/// forbids them.
#[rustfmt::skip]
const LEVELS: [(u8, [i8; 4]); 106] = [
    (0x00, [-127, -125, -116, -113]), (0x01, [-76, -73, -63, -62]), (0x02, [-69, -67, -60, -59]), (0x03, [-63, -62, -57, -56]),
    (0x04, [-59, -59, -55, -53]), (0x05, [-55, -55, -52, -51]), (0x06, [-52, -53, -50, -49]), (0x07, [-50, -50, -48, -47]),
    (0x08, [-48, -48, -46, -45]), (0x09, [-46, -46, -45, -43]), (0x0A, [-44, -45, -43, -42]), (0x0B, [-42, -43, -42, -40]),
    (0x0C, [-41, -42, -40, -39]), (0x0D, [-40, -40, -39, -38]), (0x0E, [-38, -39, -38, -37]), (0x0F, [-37, -38, -37, -36]),
    (0x10, [-82, -76, -65, -63]), (0x11, [-69, -67, -60, -59]), (0x12, [-59, -59, -55, -53]), (0x13, [-53, -53, -50, -49]),
    (0x14, [-48, -48, -46, -45]), (0x15, [-44, -45, -43, -42]), (0x16, [-41, -42, -40, -39]), (0x17, [-39, -39, -38, -37]),
    (0x18, [-37, -37, -36, -35]), (0x19, [-35, -35, -34, -33]), (0x1A, [-33, -34, -33, -31]), (0x1B, [-31, -32, -31, -30]),
    (0x1C, [-30, -31, -30, -28]), (0x1D, [-29, -29, -28, -27]), (0x1E, [-27, -28, -27, -26]), (0x1F, [-26, -27, -26, -25]),
    (0x20, [-82, -76, -65, -64]), (0x21, [-49, -49, -47, -45]), (0x22, [-37, -38, -36, -35]), (0x23, [-30, -31, -30, -29]),
    (0x24, [-26, -26, -26, -24]), (0x25, [-22, -22, -22, -21]), (0x26, [-19, -19, -19, -18]), (0x27, [-17, -17, -17, -16]),
    (0x28, [-15, -15, -15, -14]), (0x29, [-13, -13, -13, -12]), (0x2A, [-11, -12, -12, -11]), (0x2B, [-9, -10, -10, -9]),
    (0x2C, [-8, -9, -9, -8]), (0x2D, [-7, -8, -8, -7]), (0x2E, [-6, -7, -7, -6]), (0x2F, [-5, -6, -6, -5]),
    (0x30, [-82, -76, -65, -64]), (0x31, [-42, -42, -41, -40]), (0x32, [-31, -31, -30, -29]), (0x33, [-24, -24, -24, -22]),
    (0x34, [-19, -20, -19, -18]), (0x35, [-16, -16, -16, -15]), (0x36, [-13, -13, -13, -12]), (0x37, [-10, -11, -11, -10]),
    (0x38, [-8, -9, -9, -8]), (0x39, [-6, -7, -7, -6]), (0x3A, [-5, -6, -6, -5]), (0x3B, [-4, -5, -5, -4]),
    (0x3C, [-3, -4, -4, -3]), (0x3D, [-2, -3, -3, -2]), (0x3E, [-2, -2, -3, -2]), (0x3F, [-1, -2, -2, -1]),
    (0x40, [0, -1, 0, 0]), (0x50, [2, 1, 2, 2]), (0x51, [1, 0, 1, 1]), (0x52, [-1, -1, 0, -1]),
    (0x53, [-2, -3, -2, -2]), (0x54, [-3, -4, -3, -3]), (0x55, [-4, -5, -4, -4]), (0x56, [-6, -6, -5, -6]),
    (0x57, [-7, -8, -7, -7]), (0x60, [1, 1, 2, 2]), (0x80, [14, 13, 13, 14]), (0x81, [13, 12, 13, 13]),
    (0x82, [12, 12, 13, 13]), (0x83, [12, 11, 12, 12]), (0x84, [11, 11, 12, 12]), (0x85, [10, 10, 11, 11]),
    (0x86, [10, 9, 10, 10]), (0x87, [9, 8, 10, 10]), (0x88, [8, 8, 9, 9]), (0x89, [7, 7, 8, 8]),
    (0x8A, [7, 6, 7, 7]), (0x8B, [6, 5, 6, 6]), (0x8C, [5, 4, 5, 6]), (0x8D, [4, 3, 4, 5]),
    (0x8E, [2, 1, 2, 3]), (0x8F, [-8, -9, -9, -8]), (0xC0, [22, 20, 24, 23]), (0xC1, [21, 19, 24, 22]),
    (0xC2, [20, 19, 23, 21]), (0xC3, [20, 18, 22, 20]), (0xC4, [19, 17, 21, 20]), (0xC5, [18, 17, 21, 19]),
    (0xC6, [17, 16, 20, 18]), (0xC7, [17, 15, 19, 18]), (0xC8, [16, 15, 19, 17]), (0xC9, [15, 14, 18, 16]),
    (0xCA, [15, 13, 17, 16]), (0xCB, [14, 13, 17, 15]), (0xCC, [14, 12, 16, 14]), (0xCD, [13, 11, 15, 14]),
    (0xCE, [12, 10, 14, 12]), (0xCF, [6, 4, 8, 7]),
];

fn measured(level: u8, column: usize) -> Halves {
    LEVELS.iter().find(|(other, _)| *other == level).map_or(MOST, |(_, halves)| Halves::from(halves[column]))
}

/// The levels as they are, or for each one that is above `limit` the strongest that is not. The limit is in dBm, at the
/// antenna's end of the amplifier if there is one. `None` when the chip has nothing as weak as that.
pub(crate) fn within(levels: &[u8; 8], limit: i8, has_amplifier: bool, frequency: Frequency) -> Option<[u8; 8]> {
    let added = if has_amplifier { AMPLIFIER_ADDS } else { 0 };
    let limit = 2 * (Halves::from(limit) - Halves::from(added));
    if limit >= MOST {
        return Some(*levels);
    }
    let column = match frequency.hertz() {
        ..=361_000_000 => 0,
        361_000_001..=481_000_000 => 1,
        481_000_001..=891_500_000 => 2,
        _ => 3,
    };
    let fits = LEVELS.iter().filter(|(_, halves)| Halves::from(halves[column]) <= limit);
    let (strongest, _) = fits.max_by_key(|(_, halves)| halves[column])?;
    Some(levels.map(|level| if measured(level, column) <= limit { level } else { *strongest }))
}
