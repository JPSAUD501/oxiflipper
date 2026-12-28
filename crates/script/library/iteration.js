// SPDX-License-Identifier: GPL-3.0-only
// What goes over a list of any kind: loops, patterns, `...` and `yield*`. The engine itself calls these functions, and finds
// them by their place: `Help` in `src/iteration.rs` has the same ones in the same order, and this line gives them that. An
// iterator is on its way with its `next`, as a list of the two. `$end` stands for what no iterator gives, and no script ever
// sees it.
var open, step, others, gather, close, quit, forward, fields, fieldsBut, letters, values, keys, entries;

function open(value) {
  const method = value?.[Symbol.iterator];
  if (typeof method !== "function") wrong(`${value === null ? value : typeof value} is not iterable`);
  const iterator = object(method.call(value));
  return [iterator, iterator.next];
}

function step(record) {
  const given = object(record[1].call(record[0]));
  return given.done ? $end : given.value;
}

// All that are left. For a text it is the text, and where it goes on.
function others(record, at) {
  if (at !== undefined) return gather([], record.slice(at));
  const all = [];
  for (let value = step(record); value !== $end; value = step(record)) all.push(value);
  return all;
}

function gather(all, values) {
  for (const value of values) all.push(value);
  return all;
}

function close(record) {
  const method = record[0].return;
  if (method != null) object(method.call(record[0]));
}

// The same after an error, which counts more than one here.
function quit(record) {
  try {
    close(record);
  } catch {}
}

// `yield*`: hands on what the outer generator was asked. What comes of it is behind the iterator and its `next`: the answer
// of the inner one, or `$end`, what that ended with, and whether the outer one ends with it too.
function forward(record, value, mode) {
  if (mode === START) record = open(record);
  const iterator = record[0];
  const next = record[1];
  const method = mode === THROW ? iterator.throw : mode === RETURN ? iterator.return : next;
  if (method == null && mode === RETURN) return [iterator, next, $end, value, true];
  if (method == null && mode === THROW) {
    close(record);
    wrong("the iterator has no throw");
  }
  const given = object(method.call(iterator, value));
  return given.done ? [iterator, next, $end, given.value, mode === RETURN] : [iterator, next, given];
}

// `{ ...source }`
function fields(target, source) {
  if (source != null) copy(target, source, []);
  return target;
}

// `let { a, b, ...others } = source`
function fieldsBut(source, ...keys) {
  for (let i = 0; i < keys.length; i++) if (typeof keys[i] !== "symbol") keys[i] = `${keys[i]}`;
  return copy({}, source, keys);
}

function letters() {
  return new Going(this == null ? this : `${this}`, LETTERS);
}

function values() {
  return going(this, VALUES);
}

function keys() {
  return going(this, KEYS);
}

function entries() {
  return going(this, ENTRIES);
}

// What a generator is asked, as the machine has it.
const THROW = 1;
const RETURN = 2;
const START = 4;

const LETTERS = 0;
const VALUES = 1;
const KEYS = 2;
const ENTRIES = 3;

const isObject = (value) => (typeof value === "object" ? value !== null : typeof value === "function");
const wrong = (what) => {
  throw new TypeError(what);
};
const object = (value) => (isObject(value) ? value : wrong("an iterator gave what is not an object"));

const copy = (target, source, but) => {
  for (let mode = 0; mode < 8; mode += 4) {
    next: for (const key in $walk(source, mode)) {
      for (let i = 0; i < but.length; i++) if (but[i] === key) continue next;
      $define(target, key, source[key], undefined, 7);
    }
  }
  return target;
};

const going = (of, what) => {
  const kin = $kin(of);
  return kin === Map || kin === Set ? new Walking(of, what) : new Going(of, what);
};

// Over a list or a text, also when that changes on the way.
class Going {
  #of;
  #what;
  #at = 0;
  constructor(of, what) {
    if (of == null) wrong("there is nothing to go over");
    this.#of = of;
    this.#what = what;
  }
  next() {
    const of = this.#of;
    let at = this.#at;
    if (of === undefined || at >= of.length) {
      this.#of = undefined;
      return { value: undefined, done: true };
    }
    this.#at++;
    const what = this.#what;
    if (what === ENTRIES) at = [at, of[at]];
    else if (what === VALUES) at = of[at];
    else if (what === LETTERS) {
      const first = of.charCodeAt(at);
      const second = of.charCodeAt(at + 1);
      if (first >= 0xd800 && first < 0xdc00 && second >= 0xdc00 && second < 0xe000) at = of.slice(at, ++this.#at);
      else at = of[at];
    }
    return { value: at, done: false };
  }
}

// Over a `Map` or a `Set`: the engine is at a place in it, and puts there the key and the value that it finds.
class Walking {
  #at;
  #what;
  constructor(of, what) {
    this.#at = [of, null, 0, null, null];
    this.#what = what;
  }
  next() {
    const at = this.#at;
    if (at === undefined || !$step(at)) {
      this.#at = undefined;
      return { value: undefined, done: true };
    }
    const what = this.#what;
    return { value: what === ENTRIES ? [at[3], at[4]] : at[what === KEYS ? 3 : 4], done: false };
  }
}

// The one above every iterator is what is above a generator.
const above = $parent($parent(function* () {}.prototype));
$link(Going.prototype, above);
$link(Walking.prototype, above);
