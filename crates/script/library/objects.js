// SPDX-License-Identifier: GPL-3.0-only
// What `Object` has. The engine gives this file, and no script, the functions whose names start with `$`.

// Which keys `$walk` gives: also those that are hidden, or the symbols.
const HIDDEN = 2;
const SYMBOLS = 4;
// What a script can say about a field, in the order in which it is read. The first three are the bits of `$define`, and
// the one after them says that there is a getter and a setter.
const PARTS = ["writable", "enumerable", "configurable", "value", "get", "set"];
const ACCESSOR = 8;
const ALL = 7;

const isObject = (value) => (typeof value === "object" ? value !== null : typeof value === "function");
const wrong = (what) => {
  throw new TypeError(what);
};
const object = (value) => (isObject(value) ? value : wrong("it is not an object"));
const some = (value) => (value == null ? wrong("Cannot convert undefined or null to object") : value);
const callable = (value) => value === undefined || typeof value === "function" || wrong("a getter or a setter is not a function");

const list = (value, mode, act) => {
  const all = [];
  for (const key in $walk(some(value), mode)) all.push(act ? act(key) : key);
  return all;
};
const every = (value, act) => {
  for (const key in $walk(value, HIDDEN)) act(key);
  for (const key in $walk(value, HIDDEN | SYMBOLS)) act(key);
};

const define = (target, key, how) => {
  object(how);
  if (isObject(key)) key = `${key}`;
  const said = { __proto__: null };
  for (let i = 0; i < 6; i++) if (PARTS[i] in how) said[PARTS[i]] = i < 3 ? !!how[PARTS[i]] : how[PARTS[i]];
  let isAccessor = "get" in said || "set" in said;
  const isValue = "value" in said || "writable" in said;
  if (isAccessor) {
    callable(said.get);
    callable(said.set);
    if (isValue) wrong("a getter or a setter has no value");
  }
  const old = $own(target, key);
  if (old) {
    const isOther = "get" in old ? isValue : isAccessor;
    for (let i = 0; i < 6; i++) {
      const part = PARTS[i];
      if (!(part in old)) continue;
      const isNew = part in said && !is(said[part], old[part]);
      if (!old.configurable && (isOther || (isNew && !(old.writable && (i === 0 || i === 3))))) {
        wrong("Cannot redefine property: " + String(key));
      }
      if (!(part in said) && (!isOther || i === 1 || i === 2)) said[part] = old[part];
    }
    isAccessor = "get" in said || "set" in said;
  }
  let bits = isAccessor ? ACCESSOR : 0;
  for (let i = 0; i < 3; i++) if (said[PARTS[i]]) bits |= 1 << i;
  return $define(target, key, isAccessor ? said.get : said.value, said.set, bits);
};

// Whether nothing of an object can be changed, or only what is in its fields.
const isClosed = (value, level) => {
  if (!isObject(value) || $level(value) >= level) return true;
  if ($level(value) === 0) return false;
  let is = true;
  every(value, (key) => {
    const own = $own(value, key);
    if (own && (own.configurable || (level > 2 && own.writable))) is = false;
  });
  return is;
};
const close = (value, level) => {
  if (isObject(value)) $level(value, level);
  return value;
};

function keys(value) {
  return list(value, 0);
}

function values(value) {
  return list(value, 0, (key) => value[key]);
}

function entries(value) {
  return list(value, 0, (key) => [key, value[key]]);
}

function assign(target, ...sources) {
  target = Object(some(target));
  for (let i = 0; i < sources.length; i++) {
    const source = sources[i];
    for (const key in $walk(source, 0)) target[key] = source[key];
    for (const key in $walk(source, SYMBOLS)) target[key] = source[key];
  }
  return target;
}

function freeze(value) {
  if (ArrayBuffer.isView(value) && value.length > 0) wrong("the elements of a typed array cannot be frozen");
  return close(value, 3);
}

function seal(value) {
  return close(value, 2);
}

function preventExtensions(value) {
  return close(value, 1);
}

function isFrozen(value) {
  return isClosed(value, 3);
}

function isSealed(value) {
  return isClosed(value, 2);
}

function isExtensible(value) {
  return isObject(value) && $level(value) === 0;
}

function defineProperty(target, key, how) {
  return define(object(target), key, how);
}

function defineProperties(target, all) {
  object(target);
  all = Object(some(all));
  for (const key in $walk(all, 0)) define(target, key, all[key]);
  for (const key in $walk(all, SYMBOLS)) define(target, key, all[key]);
  return target;
}

function create(parent, all) {
  if (parent !== null) object(parent);
  const made = $link({}, parent);
  return all === undefined ? made : defineProperties(made, all);
}

function getPrototypeOf(value) {
  return $parent(some(value));
}

function setPrototypeOf(value, parent) {
  some(value);
  if (parent !== null) object(parent);
  if (!isObject(value) || $parent(value) === parent) return value;
  for (let above = parent; above !== null; above = $parent(above)) if (above === value) wrong("Cyclic __proto__ value");
  if ($level(value) > 0 || value === Object.prototype) wrong("its prototype cannot be changed");
  return $link(value, parent);
}

function getOwnPropertyNames(value) {
  return list(value, HIDDEN);
}

function getOwnPropertySymbols(value) {
  return list(value, HIDDEN | SYMBOLS);
}

function getOwnPropertyDescriptor(value, key) {
  return $own(some(value), key);
}

function getOwnPropertyDescriptors(value) {
  const all = {};
  every(some(value), (key) => (all[key] = $own(value, key)));
  return all;
}

function hasOwn(value, key) {
  return $own(some(value), key) !== undefined;
}

function is(one, other) {
  return one === other ? one !== 0 || 1 / one === 1 / other : one !== one && other !== other;
}

function fromEntries(pairs) {
  const all = {};
  some(pairs);
  for (let i = 0; i < pairs.length; i++) $define(all, object(pairs[i])[0], pairs[i][1], undefined, ALL);
  return all;
}

function groupBy(items, act) {
  const all = { __proto__: null };
  some(items);
  if (typeof act !== "function") wrong("it is not a function");
  for (let i = 0; i < items.length; i++) {
    const key = act(items[i], i);
    if (key in all) all[key].push(items[i]);
    else all[key] = [items[i]];
  }
  return all;
}
