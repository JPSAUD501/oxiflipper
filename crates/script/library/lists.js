// SPDX-License-Identifier: GPL-3.0-only
// What a list can do. A script gets the functions, and what is `const` is only for this file.

const isList = Array.isArray;
// The lists that are being joined: one that is in itself is empty there.
const joined = [];
// A place counted from the end when it is negative, and never outside.
const place = (at, length) => (at < 0 ? (at + length < 0 ? 0 : at + length) : at > length ? length : at | 0);
const bound = (act, self) => (self === undefined ? act : (a, b, c) => act.apply(self, [a, b, c]));

function concat(...others) {
  const all = this.slice();
  for (let i = 0; i < others.length; i++) {
    const other = others[i];
    if (isList(other)) for (let k = 0; k < other.length; k++) all.push(other[k]);
    else all.push(other);
  }
  return all;
}

function every(act, self) {
  act = bound(act, self);
  for (let i = 0; i < this.length; i++) if (!act(this[i], i, this)) return false;
  return true;
}

function fill(value, start = 0, end = this.length) {
  end = place(end, this.length);
  for (let i = place(start, this.length); i < end; i++) this[i] = value;
  return this;
}

function filter(act, self) {
  act = bound(act, self);
  const kept = [];
  for (let i = 0; i < this.length; i++) {
    const item = this[i];
    if (act(item, i, this)) kept.push(item);
  }
  return kept;
}

function find(act, self) {
  return this[this.findIndex(act, self)];
}

function findIndex(act, self) {
  act = bound(act, self);
  for (let i = 0; i < this.length; i++) if (act(this[i], i, this)) return i;
  return -1;
}

function findLast(act, self) {
  return this[this.findLastIndex(act, self)];
}

function findLastIndex(act, self) {
  act = bound(act, self);
  for (let i = this.length - 1; i >= 0; i--) if (act(this[i], i, this)) return i;
  return -1;
}

function flat(depth = 1) {
  const all = [];
  for (let i = 0; i < this.length; i++) {
    const item = this[i];
    const items = !isList(item) ? [item] : depth > 1 ? item.flat(depth - 1) : depth > 0 ? item : [item];
    for (let k = 0; k < items.length; k++) all.push(items[k]);
  }
  return all;
}

function flatMap(act, self) {
  return this.map(act, self).flat();
}

function forEach(act, self) {
  act = bound(act, self);
  for (let i = 0; i < this.length; i++) act(this[i], i, this);
}

function includes(item, start = 0) {
  for (let i = place(start, this.length); i < this.length; i++) {
    if (this[i] === item || (item !== item && this[i] !== this[i])) return true;
  }
  return false;
}

function indexOf(item, start = 0) {
  for (let i = place(start, this.length); i < this.length; i++) if (this[i] === item) return i;
  return -1;
}

function join(between = ",") {
  if (joined.indexOf(this) >= 0) return "";
  joined.push(this);
  try {
    let all = "", some = "";
    for (let i = 0; i < this.length; i++) {
      some = `${some}${i > 0 ? between : ""}${this[i] ?? ""}`;
      if (some.length < 256) continue;
      all += some;
      some = "";
    }
    return all + some;
  } finally {
    joined.pop();
  }
}

function toString() {
  return this.join();
}

function toLocaleString() {
  return this.join();
}

function lastIndexOf(item, start = this.length - 1) {
  if (this.length === 0) return -1;
  start = +start || 0;
  for (let i = start < 0 ? start + this.length : start; i >= 0; i--) if (this[i] === item) return i;
  return -1;
}

function map(act, self) {
  act = bound(act, self);
  const all = [];
  for (let i = 0; i < this.length; i++) all.push(act(this[i], i, this));
  return all;
}

function pop() {
  if (this.length > 0) return this.splice(this.length - 1, 1)[0];
}

function reduce(act, ...given) {
  if (given.length + this.length === 0) throw new TypeError("reduce of an empty list");
  let i = given.length > 0 ? 0 : 1;
  let all = i > 0 ? this[0] : given[0];
  for (; i < this.length; i++) all = act(all, this[i], i, this);
  return all;
}

function reduceRight(act, ...given) {
  if (given.length + this.length === 0) throw new TypeError("reduce of an empty list");
  let i = this.length - 1;
  let all = given.length > 0 ? given[0] : this[i--];
  for (; i >= 0; i--) all = act(all, this[i], i, this);
  return all;
}

function reverse() {
  for (let i = 0, k = this.length - 1; i < k; i++, k--) {
    const item = this[i];
    this[i] = this[k];
    this[k] = item;
  }
  return this;
}

function shift() {
  if (this.length > 0) return this.splice(0, 1)[0];
}

function slice(start = 0, end = this.length) {
  const part = [];
  end = place(end, this.length);
  for (let i = place(start, this.length); i < end; i++) part.push(this[i]);
  return part;
}

function some(act, self) {
  return this.findIndex(act, self) >= 0;
}

// Puts together pieces that are sorted already, so what is equal keeps its order. `undefined` goes to the end, and the
// function of the script never sees it.
function sort(order) {
  if (order !== undefined && typeof order !== "function") throw new TypeError("sort takes a function");
  if (order === undefined) order = (a, b) => (`${a}` > `${b}` ? 1 : 0);
  let count = 0;
  for (let i = 0; i < this.length; i++) if (this[i] !== undefined) this[count++] = this[i];
  this.fill(undefined, count);
  for (let size = 1; size < count; size = size * 2) {
    for (let start = 0; start + size < count; start += 2 * size) {
      let k = start + size;
      if (order(this[k - 1], this[k]) > 0) {
        const end = k + size < count ? k + size : count;
        const left = this.slice(start, k);
        let to = start, i = 0, a = left[0], b = this[k];
        while (i < size) {
          if (k < end && order(a, b) > 0) {
            this[to++] = b;
            b = this[++k];
          } else {
            this[to++] = a;
            a = left[++i];
          }
        }
      }
    }
  }
  return this;
}

function toReversed() {
  return this.slice().reverse();
}

function toSorted(order) {
  return this.slice().sort(order);
}

function toSpliced(...given) {
  const all = this.slice();
  all.splice.apply(all, given);
  return all;
}

function unshift(...items) {
  this.splice.apply(this, [0, 0].concat(items));
  return this.length;
}

function at(i) {
  return this[i < 0 ? i + this.length : i];
}

function copyWithin(to, start = 0, end = this.length) {
  const part = this.slice(start, end);
  to = place(to, this.length);
  for (let i = 0; i < part.length && to + i < this.length; i++) this[to + i] = part[i];
  return this;
}
