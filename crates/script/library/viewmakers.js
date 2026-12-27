// SPDX-License-Identifier: GPL-3.0-only
// What each maker of typed arrays has.

// A number without what is behind its point, and 0 for what is none.
const whole = (number) => {
  number = +number;
  return number !== number ? 0 : number - (number % 1 || 0);
};
const maker = (value) => {
  if (typeof value !== "function") throw new TypeError("it makes no typed arrays");
  return value;
};
const make = (maker, length) => {
  const made = new maker(length);
  if (!ArrayBuffer.isView(made) || !(made.length >= length)) throw new TypeError("it made no typed array of this length");
  return made;
};

function from(items, act, self) {
  maker(this);
  if (act !== undefined && typeof act !== "function") throw new TypeError("it is not a function");
  let all = items;
  if (!Array.isArray(items) && typeof items[Symbol.iterator] === "function") {
    all = [];
    for (const item of items) all.push(item);
  }
  const count = whole(all.length);
  const made = make(this, count);
  for (let i = 0; i < count; i++) made[i] = act ? act.call(self, all[i], i) : all[i];
  return made;
}

function of(...items) {
  const made = make(maker(this), items.length);
  for (let i = 0; i < items.length; i++) made[i] = items[i];
  return made;
}
