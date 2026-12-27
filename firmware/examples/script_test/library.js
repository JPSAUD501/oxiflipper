// SPDX-License-Identifier: GPL-3.0-only
// Uses a method of lists and one of texts, a generator and a promise, which the engine has in files of their own.

const squares = [1, 2, 3].map((x) => x * x);
function* count(end) {
  for (let i = 1; i <= end; i++) yield i;
}
let sum = 0;
for (const number of count(3)) sum += number;
async function end() {
  return await Promise.resolve("done");
}
end().then((text) => print(squares.join(), "7".padStart(3, "0"), sum, text));
