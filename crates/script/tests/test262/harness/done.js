// SPDX-License-Identifier: GPL-3.0-only
let $DONE = function (error) {
  if (error) print("FAIL", error);
  else print("Test262:AsyncTestComplete");
};
