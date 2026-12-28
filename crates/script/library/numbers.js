// SPDX-License-Identifier: GPL-3.0-only
// What `Number` has.

let EPSILON = 2 ** -52;
let MAX_SAFE_INTEGER = 2 ** 53 - 1;
let MIN_SAFE_INTEGER = -MAX_SAFE_INTEGER;
let MAX_VALUE = 1.7976931348623157e308;
let MIN_VALUE = 5e-324;
let NaN = 0 / 0;
let POSITIVE_INFINITY = 1 / 0;
let NEGATIVE_INFINITY = -POSITIVE_INFINITY;

const LETTERS = "0123456789abcdefghijklmnopqrstuvwxyz";

function isFinite(value) {
  return typeof value === "number" && value - value === 0;
}

function isInteger(value) {
  return isFinite(value) && value % 1 === 0;
}

function isNaN(value) {
  return typeof value === "number" && value !== value;
}

function isSafeInteger(value) {
  return isInteger(value) && value <= MAX_SAFE_INTEGER && value >= MIN_SAFE_INTEGER;
}

// The text of a number with a fraction in a base that is not 10. The engine calls it. The fraction ends where the number is
// told from its neighbors.
function $fill(base) {
  const size = this < 0 ? -this : this;
  let rest = size % 1;
  let before = size - rest;
  let unit = 1;
  while (unit > size) unit /= 2;
  while (unit * 2 <= size) unit *= 2;
  // Half the way to the next number, which grows with the digits.
  let gap = unit * 2 ** -53 || MIN_VALUE;
  const digits = [];
  base = +base;
  while (rest >= gap) {
    rest *= base;
    gap *= base;
    let digit = rest - (rest % 1);
    rest %= 1;
    if ((rest > 0.5 || (rest === 0.5 && digit % 2 === 1)) && rest + gap > 1) {
      digit++;
      while (digit === base && digits.length > 0) digit = digits.pop() + 1;
      if (digit === base) before++;
      else digits.push(digit);
      break;
    }
    digits.push(digit);
  }
  for (let i = 0; i < digits.length; i++) digits[i] = LETTERS[digits[i]];
  const after = digits.length > 0 ? `.${digits.join("")}` : "";
  return (this < 0 ? "-" : "") + before.toString(base) + after;
}
