// SPDX-License-Identifier: GPL-3.0-only
// A script without types loads a file that has some, for which the other reader has to come.

let typed = load("part.ts");
print(typed.twice(21), load("part.js").twice(4));
