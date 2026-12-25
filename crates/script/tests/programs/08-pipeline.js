// SPDX-License-Identifier: GPL-3.0-only
// Generators that hand things on, one at a time.
const range = function* (from, to, step = 1) {
  for (let n = from; n < to; n += step) yield n;
};
const pipe = (source, ...steps) => steps.reduce((all, step) => step(all), source);
const map = change => function* (all) {
  for (const one of all) yield change(one);
};
const chunk = size => function* (all) {
  let part = [];
  for (const one of all) {
    part.push(one);
    if (part.length === size) yield part.splice(0);
  }
  if (part.length) yield part;
};

for (const row of pipe(range(0, 256, 23), map(n => n.toString(16).padStart(2, "0")), chunk(5))) console.log(row.join(" "));
