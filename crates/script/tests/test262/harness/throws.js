// SPDX-License-Identifier: GPL-3.0-only
let assert_throws = function (expected, run, message) {
  try {
    run();
  } catch (error) {
    if (error.constructor !== expected) print("FAIL", error, message);
    return;
  }
  print("FAIL nothing was thrown", message);
};
