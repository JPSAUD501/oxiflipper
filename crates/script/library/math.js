// SPDX-License-Identifier: GPL-3.0-only
// What `Math` has beside the part that is always there. `$curve` is code for the chip in a file of its own, and its first
// argument says which function. The others are made from those.

const abs = Math.abs;
const sqrt = Math.sqrt;
let E = 2.718281828459045;
let LN10 = 2.302585092994046;
let LN2 = 0.6931471805599453;
let LOG10E = 0.4342944819032518;
let LOG2E = 1.4426950408889634;
let SQRT1_2 = 0.7071067811865476;
let SQRT2 = 1.4142135623730951;

function pow(x, y) {
  return x ** y;
}
function sin(x) {
  return $curve(1, x);
}
function cos(x) {
  return $curve(2, x);
}
function tan(x) {
  return $curve(3, x);
}
function asin(x) {
  return $curve(4, x);
}
function acos(x) {
  return $curve(5, x);
}
function atan(x) {
  return $curve(6, x);
}
function atan2(y, x) {
  return $curve(7, y, x);
}
function exp(x) {
  return $curve(8, x);
}
function log(x) {
  return $curve(9, x);
}
function log2(x) {
  return $curve(10, x);
}
function log10(x) {
  return $curve(11, x);
}
function expm1(x) {
  return $curve(12, x);
}
function log1p(x) {
  return $curve(13, x);
}
function fround(x) {
  return $curve(14, x);
}

function clz32(x) {
  let left = 32;
  for (x >>>= 0; x > 0; x >>>= 1) left--;
  return left;
}
function imul(a, b) {
  a |= 0;
  b |= 0;
  return ((((a >>> 16) * b) << 16) + (a & 65535) * b) | 0;
}

const signed = (value, x) => (x < 0 ? -value : value);
function cbrt(x) {
  x = +x;
  // Neither 0 nor what is no number of a size.
  if (!x || x - x !== 0) return x;
  const size = abs(x);
  const root = $curve(0, size, 1 / 3);
  // One step of Newton makes up for the third that is none.
  return signed(root - (root - size / root / root) / 3, x);
}
function hypot(a, b) {
  const all = arguments;
  let most = 0;
  let isNumber = true;
  for (let i = 0; i < all.length; i++) {
    const size = (all[i] = abs(all[i]));
    if (size !== size) isNumber = false;
    else if (size > most) most = size;
  }
  if (most === Infinity) return most;
  if (!isNumber) return NaN;
  if (most === 0) return 0;
  let sum = 0;
  // What the sum lost when it was rounded goes into the next part.
  let lost = 0;
  for (let i = 0; i < all.length; i++) {
    const part = all[i] / most;
    const more = part * part - lost;
    const next = sum + more;
    lost = next - sum - more;
    sum = next;
  }
  return sqrt(sum) * most;
}

// From here on each is worked out for the size of the number. Below this a curve through 0 is the number itself.
const LEAST = 1e-8;
function sinh(x) {
  x = +x;
  const size = abs(x);
  if (size > 709) {
    const half = $curve(8, size / 2);
    return signed((half / 2) * half, x);
  }
  if (!(size > LEAST)) return x;
  const more = $curve(12, size);
  return signed((size < 1 ? 2 * more - (more * more) / (more + 1) : more + more / (more + 1)) / 2, x);
}
function cosh(x) {
  const size = abs(x);
  if (size > 709) {
    const half = $curve(8, size / 2);
    return (half / 2) * half;
  }
  const grown = $curve(8, size);
  return (grown + 1 / grown) / 2;
}
function tanh(x) {
  x = +x;
  const size = abs(x);
  if (size > 22) return signed(1, x);
  if (!(size > LEAST)) return x;
  const more = $curve(12, size < 1 ? -2 * size : 2 * size);
  return signed(size < 1 ? -more / (more + 2) : 1 - 2 / (more + 2), x);
}
function asinh(x) {
  x = +x;
  const size = abs(x);
  if (!(size > LEAST) || size === Infinity) return x;
  const square = size * size;
  return signed(size > 1e8 ? $curve(9, size) + LN2 : $curve(13, size + square / (1 + sqrt(square + 1))), x);
}
function acosh(x) {
  x = +x;
  if (x > 1e8) return $curve(9, x) + LN2;
  const more = x - 1;
  return $curve(13, more + sqrt(2 * more + more * more));
}
function atanh(x) {
  x = +x;
  const size = abs(x);
  if (!(size > LEAST)) return x;
  const twice = size + size;
  return signed($curve(13, size < 0.5 ? twice + (twice * size) / (1 - size) : twice / (1 - size)) / 2, x);
}
