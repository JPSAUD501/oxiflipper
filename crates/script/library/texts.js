// SPDX-License-Identifier: GPL-3.0-only
// What a text can do. A script gets the functions, and what is `const` is only for this file.

const isSpace = (code) =>
  code === 32 || (code >= 9 && code <= 13) || code === 0xa0 || code === 0x1680 || (code >= 0x2000 && code <= 0x200a) ||
  code === 0x2028 || code === 0x2029 || code === 0x202f || code === 0x205f || code === 0x3000 || code === 0xfeff;
// The first place from `at` on, in steps of `by`, that has no space.
const pass = (all, at, by) => {
  while (at >= 0 && at < all.length && isSpace(all.charCodeAt(at))) at += by;
  return at;
};
// Only what can be an expression takes the file of those.
const isObject = (value) => typeof value === "object" && value !== null;
const padding = (length, by) => (length > 0 && by.length > 0 ? by.repeat(length / by.length + 1).slice(0, length) : "");

function charAt(at = 0) {
  const letter = this[at];
  return letter === undefined ? "" : letter;
}

function concat(...others) {
  let all = this;
  for (let i = 0; i < others.length; i++) all = `${all}${others[i]}`;
  return all;
}

function endsWith(part, end = this.length) {
  return end >= part.length && this.slice(end - part.length, end) === part;
}

function includes(part, start = 0) {
  return this.indexOf(part, start) >= 0;
}

function lastIndexOf(part, start = this.length) {
  let found = -1;
  for (let at = this.indexOf(part); at >= 0 && at <= start; at = at < this.length ? this.indexOf(part, at + 1) : -1) found = at;
  return found;
}

function match(by) {
  return $expressions.match(`${this}`, by);
}

function matchAll(by) {
  return $expressions.matchAll(`${this}`, by);
}

function padEnd(length, by = " ") {
  return this + padding(length - this.length, by);
}

function padStart(length, by = " ") {
  return padding(length - this.length, by) + this;
}

// Each time twice as many, so a long one takes no longer than what it is.
function repeat(count) {
  if (count < 0) throw new RangeError("repeat takes no negative number");
  let all = "", some = this;
  for (count = count | 0; count > 0; count = count >> 1) {
    if (count & 1) all = all + some;
    if (count > 1) some = some + some;
  }
  return all;
}

function replace(part, by) {
  if (isObject(part)) return $expressions.replace(`${this}`, part, by, false);
  const at = this.indexOf(part);
  return at < 0 ? this : `${this.slice(0, at)}${typeof by === "function" ? by(part, at, this) : by}${this.slice(at + part.length)}`;
}

function replaceAll(part, by) {
  if (isObject(part)) return $expressions.replace(`${this}`, part, by, true);
  const pieces = this.split(part);
  let all = pieces[0];
  let at = all.length;
  for (let i = 1; i < pieces.length; i++) {
    all = `${all}${typeof by === "function" ? by(part, at, this) : by}${pieces[i]}`;
    at += part.length + pieces[i].length;
  }
  return all;
}

function search(by) {
  return $expressions.search(`${this}`, by);
}

function split(by, most = 0xffffffff) {
  if (isObject(by)) return $expressions.split(`${this}`, by, most);
  if (by === undefined) return [this];
  const pieces = [];
  if (by.length === 0) {
    for (let i = 0; i < this.length && i < most; i++) pieces.push(this[i]);
    return pieces;
  }
  let start = 0;
  for (let at = this.indexOf(by); at >= 0 && pieces.length < most; at = this.indexOf(by, start)) {
    pieces.push(this.slice(start, at));
    start = at + by.length;
  }
  if (pieces.length < most) pieces.push(this.slice(start));
  return pieces;
}

function startsWith(part, start = 0) {
  return this.slice(start, start + part.length) === part;
}

function substring(start, end = this.length) {
  start = start > 0 ? start : 0;
  end = end > 0 ? end : 0;
  return start < end ? this.slice(start, end) : this.slice(end, start);
}

function trim() {
  return this.trimStart().trimEnd();
}

function trimEnd() {
  return this.slice(0, pass(this, this.length - 1, -1) + 1);
}

function trimStart() {
  return this.slice(pass(this, 0, 1));
}
