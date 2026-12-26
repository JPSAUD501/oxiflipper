// SPDX-License-Identifier: GPL-3.0-only
let Test262Error = function (message) {
  this.message = message;
};
Test262Error.thrower = function (message) {
  throw new Test262Error(message);
};
