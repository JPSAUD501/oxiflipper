// SPDX-License-Identifier: GPL-3.0-only
let compareArray = function (a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (!$isSame(a[i], b[i])) return false;
  return true;
};
let assert_compareArray = function (actual, expected, message) {
  if (!compareArray(actual, expected)) print("FAIL", actual, "is not", expected, message);
};
