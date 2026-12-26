// SPDX-License-Identifier: GPL-3.0-only
// Uses a method of lists and one of texts, which the engine has in files of their own.

const squares = [1, 2, 3].map((x) => x * x);
print(squares.join(), "7".padStart(3, "0"));
