// SPDX-License-Identifier: GPL-3.0-only
// What a regular expression is. The engine gives this file, and no script, the functions whose names start with `$`, and
// `texts.js` finds here what a text does with one.

const FLAGS = "dgimsuy";
const HAS_PLACES = 1;
const IS_GLOBAL = 2;
const BY_LETTERS = 32;
const IS_STICKY = 64;
// Where `$match` puts the start and the end of what it found, and behind those the ones of each group.
const START = 10;
const END = 11;
const MOST_KEPT = 4;

// The expressions that were read last, so that one in a loop is read once.
const kept = [];
let oldest = 0;

const read = (source, flags) => {
  for (let i = 0; i < kept.length; i++) if (kept[i].source === source && kept[i].flags === flags) return kept[i];
  let bits = 0;
  for (let i = 0; i < flags.length; i++) {
    const place = FLAGS.indexOf(flags[i]);
    if (flags[i] === "v") throw new SyntaxError("the flag v is not supported");
    if (place < 0 || bits & (1 << place)) throw new SyntaxError(`Invalid flags supplied to RegExp constructor '${flags}'`);
    bits |= 1 << place;
  }
  const program = $pattern(source, bits);
  if (program === null) throw new SyntaxError(`Invalid regular expression: /${source}/${flags}`);
  const names = [];
  for (let i = 0, at = 6; i < program[3]; i++) {
    const end = at + 2 + program[at + 1];
    names.push({ group: program[at], name: $read(program, at + 2, end) });
    at = end;
  }
  const made = { source, flags, bits, program, names, end: END + 2 * program[1] };
  kept[oldest] = made;
  oldest = (oldest + 1) % MOST_KEPT;
  return made;
};

const isLineEnd = (code) => code === 10 || code === 13 || code === 0x2028 || code === 0x2029;
const LINE_ENDS = { 10: "n", 13: "r", 0x2028: "u2028", 0x2029: "u2029" };

// The source as it stands between two `/`.
const shown = (source) => {
  let all = "";
  let start = 0;
  let isSet = false;
  let isEscaped = false;
  for (let i = 0; i < source.length; i++) {
    const code = source.charCodeAt(i);
    const isEnd = isLineEnd(code);
    if (isEnd || (code === 47 && !isEscaped && !isSet)) {
      all = `${all}${source.slice(start, i)}${isEscaped ? "" : "\\"}${isEnd ? LINE_ENDS[code] : "/"}`;
      start = i + 1;
    }
    if (!isEscaped && code === 91) isSet = true;
    if (!isEscaped && code === 93) isSet = false;
    isEscaped = !isEscaped && code === 92;
  }
  return all === "" && start === 0 ? source || "(?:)" : all + source.slice(start);
};

// The place behind an empty match, from where the next one is looked for.
const pass = (expression, text, at) => {
  const isWide = expression.bits & BY_LETTERS && (text.charCodeAt(at) & 0xfc00) === 0xd800;
  return at + (isWide && (text.charCodeAt(at + 1) & 0xfc00) === 0xdc00 ? 2 : 1);
};

// Goes through all that an expression finds in a text.
const each = (expression, text, act) => {
  for (let at = 0; at <= text.length; ) {
    const places = $match(expression.program, text, at, expression.bits);
    if (places === null) return;
    at = places[END] > places[START] ? places[END] : pass(expression, text, places[END]);
    act(places);
  }
};

// A list with something for each group, and with the names of those that have one.
const list = (expression, places, act) => {
  const all = [];
  for (let i = START; i < expression.end; i += 2) all.push(places[i] < 0 ? undefined : act(places[i], places[i + 1]));
  return all;
};
const named = (expression, all) => {
  if (expression.names.length === 0) return undefined;
  const groups = { __proto__: null };
  for (let i = 0; i < expression.names.length; i++) groups[expression.names[i].name] = all[expression.names[i].group];
  return groups;
};

const result = (expression, text, places) => {
  const all = list(expression, places, (start, end) => text.slice(start, end));
  all.index = places[START];
  all.input = text;
  all.groups = named(expression, all);
  if (expression.bits & HAS_PLACES) {
    all.indices = list(expression, places, (start, end) => [start, end]);
    all.indices.groups = named(expression, all.indices);
  }
  return all;
};

// What stands in the place of a match: `$1`, `$&` and their like say what of it.
const fill = (by, found) => {
  let all = "";
  let from = 0;
  for (let at = by.indexOf("$"); at >= 0; at = by.indexOf("$", at)) {
    const next = by[at + 1];
    let end = at + 2;
    let part = null;
    if (next === "$") part = "$";
    else if (next === "&") part = found[0];
    else if (next === "`") part = found.input.slice(0, found.index);
    else if (next === "'") part = found.input.slice(found.index + found[0].length);
    else if (next >= "0" && next <= "9") {
      // Two digits when there are so many groups.
      const two = by[at + 2] >= "0" && by[at + 2] <= "9" ? +by.slice(at + 1, at + 3) : 0;
      const isTwo = two > 0 && two < found.length;
      const group = isTwo ? two : +next;
      if (isTwo) end++;
      if (group > 0 && group < found.length) part = found[group];
    } else if (next === "<" && found.groups && by.indexOf(">", at) > 0) {
      end = by.indexOf(">", at) + 1;
      part = found.groups[by.slice(at + 2, end - 1)];
    }
    if (part !== null) {
      all = `${all}${by.slice(from, at)}${part === undefined ? "" : part}`;
      from = end;
    }
    at = part === null ? at + 1 : end;
  }
  return all + by.slice(from);
};

class Expression {
  #read;

  constructor(source, flags) {
    this.#read = read(source, flags);
    $define(this, "lastIndex", 0, undefined, 1);
  }

  // What was read of an expression, and `undefined` for anything else.
  static of(value) {
    return typeof value === "object" && value !== null && #read in value ? value.#read : undefined;
  }

  static from(value) {
    const expression = Expression.of(value);
    if (!expression) throw new TypeError("it is not a RegExp");
    return expression;
  }

  // The places of the next match. With the flags `g` and `y` it starts where the last one ended.
  static next(value, text) {
    const expression = Expression.from(value);
    const isMoving = (expression.bits & (IS_GLOBAL | IS_STICKY)) !== 0;
    const last = isMoving ? +value.lastIndex : 0;
    const places = last > text.length ? null : $match(expression.program, text, last > 0 ? last | 0 : 0, expression.bits);
    if (isMoving) value.lastIndex = places === null ? 0 : places[END];
    return places;
  }

  exec(text) {
    text = `${text}`;
    const places = Expression.next(this, text);
    return places === null ? null : result(this.#read, text, places);
  }

  test(text) {
    return Expression.next(this, `${text}`) !== null;
  }

  toString() {
    return `/${this.source}/${this.flags}`;
  }

  get source() {
    return this === Expression.prototype ? "(?:)" : shown(Expression.from(this).source);
  }

  get flags() {
    const bits = this === Expression.prototype ? 0 : Expression.from(this).bits;
    let all = "";
    for (let i = 0; i < FLAGS.length; i++) if (bits & (1 << i)) all = all + FLAGS[i];
    return all;
  }

  get [Symbol.toStringTag]() {
    return Expression.of(this) && "RegExp";
  }
}

const getters = ["hasIndices", "global", "ignoreCase", "multiline", "dotAll", "unicode", "sticky"];
for (let i = 0; i < getters.length; i++) {
  const get = function () {
    return this === Expression.prototype ? undefined : (Expression.from(this).bits & (1 << i)) !== 0;
  };
  $define(Expression.prototype, getters[i], get, undefined, 12);
}

let RegExp = function (pattern, flags) {
  const expression = Expression.of(pattern);
  if (expression && flags === undefined && new.target === undefined && pattern.constructor === RegExp) return pattern;
  const source = expression ? expression.source : pattern === undefined ? "" : `${pattern}`;
  const made = new Expression(source, flags !== undefined ? `${flags}` : expression ? expression.flags : "");
  if (new.target !== undefined && new.target !== RegExp) $link(made, new.target.prototype);
  return made;
};
$define(RegExp, "prototype", Expression.prototype, undefined, 0);
$define(Expression.prototype, "constructor", RegExp, undefined, 5);

let $expressions = {
  match(text, by) {
    if (!Expression.of(by)) by = new RegExp(by);
    const expression = Expression.of(by);
    if (!(expression.bits & IS_GLOBAL)) return by.exec(text);
    by.lastIndex = 0;
    const all = [];
    each(expression, text, (places) => all.push(text.slice(places[START], places[END])));
    return all.length > 0 ? all : null;
  },

  matchAll(text, by) {
    const expression = Expression.of(by);
    if (expression && !(expression.bits & IS_GLOBAL)) throw new TypeError("matchAll takes a RegExp with the flag g");
    const own = new RegExp(by, expression ? undefined : "g");
    if (expression) own.lastIndex = by.lastIndex;
    let isDone = false;
    return {
      next() {
        const value = isDone ? null : own.exec(text);
        isDone = value === null;
        if (isDone) return { value: undefined, done: true };
        if (value[0] === "") own.lastIndex = pass(Expression.of(own), text, own.lastIndex);
        return { value, done: false };
      },
      [Symbol.iterator]() {
        return this;
      },
    };
  },

  search(text, by) {
    const expression = Expression.of(by) || Expression.of(new RegExp(by));
    const places = $match(expression.program, text, 0, expression.bits);
    return places === null ? -1 : places[START];
  },

  replace(text, by, put, isAll) {
    const expression = Expression.of(by);
    if (!expression) return isAll ? text.replaceAll(`${by}`, put) : text.replace(`${by}`, put);
    const isGlobal = (expression.bits & IS_GLOBAL) !== 0;
    if (isAll && !isGlobal) throw new TypeError("replaceAll takes a RegExp with the flag g");
    if (typeof put !== "function") put = `${put}`;
    let all = "";
    let from = 0;
    const act = (places) => {
      const found = result(expression, text, places);
      let part = put;
      if (typeof put === "function") {
        const given = found.slice();
        given.push(found.index, text);
        if (found.groups) given.push(found.groups);
        part = put.apply(undefined, given);
      } else if (put.indexOf("$") >= 0) part = fill(put, found);
      all = `${all}${text.slice(from, places[START])}${part}`;
      from = places[END];
    };
    if (isGlobal) {
      by.lastIndex = 0;
      each(expression, text, act);
    } else {
      const places = Expression.next(by, text);
      if (places !== null) act(places);
    }
    return from === 0 && all === "" ? text : all + text.slice(from);
  },

  split(text, by, most) {
    const expression = Expression.of(by);
    if (!expression) return text.split(`${by}`, most);
    most = most === undefined ? 0xffffffff : most >>> 0;
    const pieces = [];
    const find = (at) => $match(expression.program, text, at, expression.bits & ~IS_STICKY);
    if (most === 0 || (text === "" && find(0) !== null)) return pieces;
    let from = 0;
    for (let at = 0; at < text.length; ) {
      const places = find(at);
      if (places === null || places[START] >= text.length) break;
      if (places[END] === from) {
        at = pass(expression, text, places[START]);
        continue;
      }
      pieces.push(text.slice(from, places[START]));
      for (let i = START + 2; i < expression.end && pieces.length < most; i += 2) {
        pieces.push(places[i] < 0 ? undefined : text.slice(places[i], places[i + 1]));
      }
      if (pieces.length >= most) return pieces;
      at = from = places[END];
    }
    pieces.push(text.slice(from));
    return pieces;
  },
};
