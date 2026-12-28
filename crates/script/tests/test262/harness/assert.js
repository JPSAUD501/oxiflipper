// SPDX-License-Identifier: GPL-3.0-only
// In the language that the engine has had from the start. A division by nothing gives no number there.
let $isSame = function (a, b) {
  if (a !== b) return a !== a && b !== b;
  return a !== 0 || 1 / a === 1 / b || 1 / a !== 1 / a;
};
let isPrimitive = function (value) {
  return !value || (typeof value !== "object" && typeof value !== "function");
};
var assert = function (value, message) {
  if (value !== true) print("FAIL", message);
};
let assert_sameValue = function (actual, expected, message) {
  if (!$isSame(actual, expected)) print("FAIL", actual, "is not", expected, message);
};
let assert_notSameValue = function (actual, unexpected, message) {
  if ($isSame(actual, unexpected)) print("FAIL", actual, message);
};
