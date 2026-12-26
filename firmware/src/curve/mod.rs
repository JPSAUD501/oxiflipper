// SPDX-License-Identifier: GPL-3.0-only

//! What a security key needs of the curve P-256: the public key of a private one, and a signature.
//!
//! The arithmetic is that of P256-Cortex-M4, in assembly, and what joins it here follows its C. Its notice is in
//! `p256.s`. Nothing here branches on a secret or looks something up with one, so a computer that measures how long an
//! answer takes learns nothing from that.
//!
//! The work gives way to the other tasks between the 32 steps of a multiplication, before it and after it, because who
//! asks for it hashes a lot on both sides. What is not cut are the two inversions, of less than a millisecond each.

mod table;

use core::arch::global_asm;

use embassy_futures::yield_now;
use table::MULTIPLES;

global_asm!(include_str!("p256.s"), options(raw));

/// 256 bits, the lowest first.
type Number = [u32; 8];

/// x, y and z, where the point is (x / z², y / z³), all three in Montgomery form.
type Point = [Number; 3];

/// 1 in Montgomery form.
const ONE: Number = [1, 0, 0, 0xffff_ffff, 0xffff_ffff, 0xffff_ffff, 0xffff_fffe, 0];

/// A number with its sign apart: all ones when the value counts as negative.
#[repr(C)]
#[derive(Clone, Copy)]
struct Signed<const WORDS: usize> {
    sign: u32,
    value: [u32; WORDS],
}

unsafe extern "C" {
    #[link_name = "P256_order"]
    safe static ORDER: [u32; 9];
    #[link_name = "P256_check_range_n"]
    fn is_below_order(number: *const Number) -> u32;
    #[link_name = "P256_reduce_mod_n_32bytes"]
    fn reduce(out: *mut Number, number: *const Number);
    #[link_name = "P256_add_mod_n"]
    fn add(out: *mut Number, one: *const Number, other: *const Number);
    #[link_name = "P256_mul_mod_n"]
    fn multiply(out: *mut Number, one: *const Number, other: *const Number);
    #[link_name = "P256_negate_mod_n_if"]
    fn negate_if(out: *mut Number, number: *const Number, is_wanted: u32);
    #[link_name = "P256_divsteps2_31"]
    fn divide_steps(delta: i32, f: u32, g: u32, matrix: *mut [u32; 4]) -> i32;
    #[link_name = "P256_matrix_mul_fg_9"]
    fn combine(a: u32, b: u32, from: *const [Signed<9>; 2], out: *mut Signed<9>);
    #[link_name = "P256_matrix_mul_mod_n"]
    fn combine_below_order(a: u32, b: u32, from: *const [Signed<8>; 2], out: *mut Signed<8>);

    #[link_name = "P256_select_point"]
    fn select(out: *mut Number, table: *const Number, coordinates: u32, index: u32);
    #[link_name = "P256_negate_mod_p_if"]
    fn negate_coordinate_if(out: *mut Number, number: *const Number, is_wanted: u32);
    #[link_name = "P256_double_j"]
    fn double(out: *mut Point, point: *const Point);
    #[link_name = "P256_add_sub_j"]
    fn add_point(sum: *mut Point, other: *const Number, is_minus: u32, is_flat: u32);
    #[link_name = "P256_jacobian_to_affine"]
    fn flatten(x: *mut Number, y: *mut Number, point: *const Point);
    #[link_name = "P256_from_montgomery"]
    fn plain(out: *mut Number, number: *const Number);
}

/// A key that can sign: neither zero nor above what the curve has.
pub struct PrivateKey(Number);

impl PrivateKey {
    /// All numbers here are 32 bytes with the highest first.
    pub fn new(bytes: &[u8; 32]) -> Option<Self> {
        usable(bytes).map(Self)
    }

    /// x and then y.
    pub async fn public_key(&self) -> [u8; 64] {
        let [x, y] = multiple(&self.0).await;
        joined(&x, &y)
    }

    /// A signature of this SHA-256, as r and then s. `number` has to be another for each digest and a secret, because
    /// who knows it knows the key. In the rare case that it cannot sign there is nothing, and another one is needed.
    pub async fn sign(&self, digest: &[u8; 32], number: &[u8; 32]) -> Option<[u8; 64]> {
        let number = usable(number)?;
        let [x, _] = multiple(&number).await;
        let digest = from_bytes(digest);
        let (mut r, mut s) = ([0; 8], [0; 8]);
        // SAFETY: each reads and writes whole numbers that live until it is back, and may write where it reads.
        unsafe {
            reduce(&raw mut r, &raw const x);
            multiply(&raw mut s, &raw const r, &raw const self.0);
            add(&raw mut s, &raw const s, &raw const digest);
        }
        yield_now().await;
        let inverse = inverse(&number);
        // SAFETY: as above.
        unsafe { multiply(&raw mut s, &raw const s, &raw const inverse) };
        yield_now().await;
        (r != [0; 8] && s != [0; 8]).then(|| joined(&r, &s))
    }
}

fn usable(bytes: &[u8; 32]) -> Option<Number> {
    let number = from_bytes(bytes);
    // SAFETY: it reads one whole number.
    let is_usable = unsafe { is_below_order(&raw const number) } != 0;
    is_usable.then_some(number)
}

fn from_bytes(bytes: &[u8; 32]) -> Number {
    let words = bytes.as_chunks::<4>().0;
    core::array::from_fn(|at| u32::from_be_bytes(words[7 - at]))
}

fn joined(first: &Number, second: &Number) -> [u8; 64] {
    let mut bytes = [0; 64];
    let words = first.iter().rev().chain(second.iter().rev());
    bytes.as_chunks_mut::<4>().0.iter_mut().zip(words).for_each(|(place, word)| *place = word.to_be_bytes());
    bytes
}

const fn bit(number: &Number, at: usize) -> u32 {
    number[at / 32] >> (at % 32) & 1
}

/// This many times the base point, as x and y.
///
/// An odd number is a sum of 256 powers of two, each added or taken away: the one at `i` is added when bit `i + 1` is
/// set, and the highest always. Four of them that are 64 apart are one point of a table, and the second table has what
/// is 32 further up. So 31 doublings and 63 additions make any number.
async fn multiple(number: &Number) -> [Number; 2] {
    let is_even = !number[0] & 1;
    let mut odd = [0; 8];
    // SAFETY: it reads one whole number and writes the other.
    unsafe { negate_if(&raw mut odd, number, is_even) };

    let mut sum = [[0; 8], [0; 8], ONE];
    // SAFETY: the table has eight points of two coordinates, the index is below eight, and the sum has room for one.
    unsafe { select(sum.as_mut_ptr(), MULTIPLES[1].as_ptr().cast(), 2, column(&odd, 63)) };
    yield_now().await;
    add_multiple(&mut sum, &odd, 31);
    for step in (0..31).rev() {
        yield_now().await;
        let point = &raw mut sum;
        // SAFETY: it may write the point where it reads it.
        unsafe { double(point, point) };
        add_multiple(&mut sum, &odd, step + 32);
        add_multiple(&mut sum, &odd, step);
    }
    yield_now().await;

    let (mut x, mut y) = ([0; 8], [0; 8]);
    // SAFETY: each reads and writes whole numbers, and all but the first may write where they read.
    unsafe {
        flatten(&raw mut x, &raw mut y, &raw const sum);
        let (x, y) = (&raw mut x, &raw mut y);
        negate_coordinate_if(y, y, is_even);
        plain(x, x);
        plain(y, y);
    }
    [x, y]
}

/// The signs of the three lower powers of a column, one bit each.
const fn column(odd: &Number, power: usize) -> u32 {
    bit(odd, power + 1) | bit(odd, power + 65) << 1 | bit(odd, power + 129) << 2
}

/// Adds the four powers of a column, or takes them away: the table has only those where the highest is added.
fn add_multiple(sum: &mut Point, odd: &Number, power: usize) {
    let is_minus = bit(odd, power + 193) ^ 1;
    let index = (column(odd, power) ^ is_minus.wrapping_neg()) & 7;
    let mut point = [[0; 8]; 2];
    // SAFETY: the table has eight points of two coordinates, the index is below eight, and the point has room for one.
    // The negation may write where it reads, and the sum and the point are apart.
    unsafe {
        select(point.as_mut_ptr(), MULTIPLES[power / 32].as_ptr().cast(), 2, index);
        let y = &raw mut point[1];
        negate_coordinate_if(y, y, is_minus);
        add_point(sum, point.as_ptr(), 0, 1);
    }
}

/// One divided by this number, both below the order of the curve. As in section 12.1 of
/// <https://gcd.cr.yp.to/safegcd-20190413.pdf>, with 24 rounds of 31 steps, where 741 steps are enough for any number.
fn inverse(number: &Number) -> Number {
    let mut wide = [0; 9];
    wide[..8].copy_from_slice(number);
    let mut fg = [Signed { sign: 0, value: ORDER }, Signed { sign: 0, value: wide }];
    // The steps leave a factor of 2^744 and the rounds take one of 2^768 away.
    let mut xy = [Signed { sign: 0, value: [0; 8] }, Signed { sign: 0, value: [1 << 24, 0, 0, 0, 0, 0, 0, 0] }];
    let mut delta = 1;
    for _ in 0..24 {
        let [f, g] = fg.map(|number| (number.value[0] ^ number.sign).wrapping_sub(number.sign));
        let (mut matrix, fg_before, xy_before) = ([0; 4], fg, xy);
        // SAFETY: each reads what was before and writes one whole number or matrix that is apart from it.
        unsafe {
            delta = divide_steps(delta, f, g, &raw mut matrix);
            let [a, b, c, d] = matrix;
            combine(a, b, &raw const fg_before, &raw mut fg[0]);
            combine(c, d, &raw const fg_before, &raw mut fg[1]);
            combine_below_order(a, b, &raw const xy_before, &raw mut xy[0]);
            combine_below_order(c, d, &raw const xy_before, &raw mut xy[1]);
        }
    }
    let is_negative = (xy[0].sign ^ fg[0].sign ^ fg[0].value[8]) & 1;
    let mut inverse = [0; 8];
    // SAFETY: it reads one whole number and writes the other.
    unsafe { negate_if(&raw mut inverse, &raw const xy[0].value, is_negative) };
    inverse
}
