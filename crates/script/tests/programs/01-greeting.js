// SPDX-License-Identifier: GPL-3.0-only
// The first script that somebody writes.
const name = "Flipper";
let times = 3;

function greet(who, mark = "!") {
  return `Hello, ${who}${mark}`;
}

while (times-- > 0) console.log(greet(name, "!".repeat(times + 1)));
