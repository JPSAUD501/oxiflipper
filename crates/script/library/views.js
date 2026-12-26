// SPDX-License-Identifier: GPL-3.0-only
// What a typed array can do. Most of it is what a list does.

const lists = Array.prototype;
const view = (value) => {
  if (!ArrayBuffer.isView(value) || $kin(value) === DataView) throw new TypeError("it is no typed array");
  return value;
};
// A number without what is behind its point, and 0 for what is none.
const whole = (number) => {
  number = +number;
  return number !== number ? 0 : number - (number % 1 || 0);
};
const place = (at, length) => {
  at = whole(at);
  return at < 0 ? (at + length < 0 ? 0 : at + length) : at > length ? length : at;
};
// The numbers in order: -0 is before 0, and NaN is the last one.
const order = (a, b) => {
  if (a < b) return -1;
  if (a > b) return 1;
  if (a !== a || b !== b) return (a !== a ? 1 : 0) - (b !== b ? 1 : 0);
  return a !== 0 || 1 / a === 1 / b ? 0 : 1 / a < 0 ? -1 : 1;
};

function at(index) {
  return lists.at.call(view(this), whole(index));
}

function copyWithin(to, start = 0, end = this.length) {
  to = place(to, view(this).length);
  this.set(this.subarray(start, end).subarray(0, this.length - to), to);
  return this;
}

function every(act, self) {
  return lists.every.call(view(this), act, self);
}

function fill(value, start = 0, end = this.length) {
  return lists.fill.call(view(this), +value, start, end);
}

function filter(act, self) {
  return new ($kin(this))(lists.filter.call(view(this), act, self));
}

function find(act, self) {
  return lists.find.call(view(this), act, self);
}

function findIndex(act, self) {
  return lists.findIndex.call(view(this), act, self);
}

function findLast(act, self) {
  return lists.findLast.call(view(this), act, self);
}

function findLastIndex(act, self) {
  return lists.findLastIndex.call(view(this), act, self);
}

function forEach(act, self) {
  lists.forEach.call(view(this), act, self);
}

function includes(item, start) {
  return lists.includes.call(view(this), item, start);
}

function indexOf(item, start) {
  return lists.indexOf.call(view(this), item, start);
}

function join(between) {
  return lists.join.call(view(this), between);
}

function lastIndexOf(item, ...start) {
  return lists.lastIndexOf.apply(view(this), [item].concat(start));
}

function map(act, self) {
  const all = new ($kin(view(this)))(this.length);
  for (let i = 0; i < this.length; i++) all[i] = act.call(self, this[i], i, this);
  return all;
}

function reduce(act, ...given) {
  return lists.reduce.apply(view(this), [act].concat(given));
}

function reduceRight(act, ...given) {
  return lists.reduceRight.apply(view(this), [act].concat(given));
}

function reverse() {
  return lists.reverse.call(view(this));
}

function set(from, start = 0) {
  view(this);
  start = whole(start);
  from = Object(from);
  const count = whole(from.length);
  if (start < 0 || start + count > this.length) throw new RangeError("it does not fit");
  if (ArrayBuffer.isView(from) && from.buffer === this.buffer && $kin(from) !== $kin(this)) from = from.slice();
  if (!$copy(this, from, start)) for (let i = 0; i < count; i++) this[start + i] = from[i];
}

function slice(start, end) {
  return new ($kin(this))(this.subarray(start, end));
}

function some(act, self) {
  return lists.some.call(view(this), act, self);
}

function sort(by = order) {
  return lists.sort.call(view(this), by);
}

function subarray(start = 0, end = this.length) {
  start = place(start, view(this).length);
  end = place(end, this.length);
  const at = this.byteOffset + start * this.BYTES_PER_ELEMENT;
  return new ($kin(this))(this.buffer, at, end > start ? end - start : 0);
}

function toLocaleString() {
  return this.join();
}

function toReversed() {
  return this.slice().reverse();
}

function toSorted(by) {
  return this.slice().sort(by);
}

function toString() {
  return this.join();
}

// `with`, which is no name for a function in JavaScript.
function $with(at, value) {
  at = whole(at);
  if (at < 0) at += view(this).length;
  value = +value;
  if (at < 0 || at >= this.length) throw new RangeError("it has no such element");
  const all = this.slice();
  all[at] = value;
  return all;
}

// What a new one is made of, when the engine cannot read that itself. The engine calls it.
function $fill(from) {
  let all = from;
  if (!Array.isArray(from) && typeof from[Symbol.iterator] === "function") {
    all = [];
    for (const item of from) all.push(item);
  }
  const count = whole(all.length);
  if (count !== this.length) $seat(this, new ArrayBuffer(count * this.BYTES_PER_ELEMENT));
  for (let i = 0; i < count; i++) this[i] = all[i];
  return this;
}
