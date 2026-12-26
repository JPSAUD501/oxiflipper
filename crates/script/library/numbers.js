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
