// SPDX-License-Identifier: GPL-3.0-only
// What a `Set` can do, beside what the engine does itself.

const wrong = (what) => {
  throw new TypeError(what);
};
const isTable = (value) => $kin(value) === Set || $kin(value) === Map;
// Goes over the keys of a set, a map or something like them, until `act` says `false`. It says whether that happened.
const isCut = (from, act) => {
  if (isTable(from)) {
    const at = [from, null, 0, null, null];
    while ($step(at)) if (act(at[3]) === false) return true;
    return false;
  }
  const keys = from.keys();
  const next = keys.next;
  for (let step = next.call(keys); !step.done; step = next.call(keys)) {
    if (act(step.value) === false) {
      if (keys.return) keys.return();
      return true;
    }
  }
  return false;
};
// Sees to it that both are sets, and says how many keys the other one has.
const sizeOf = (self, other) => {
  if ($kin(self) !== Set) wrong("it is no Set");
  if ($kin(other) === undefined) wrong("it is nothing like a Set");
  const size = +other.size;
  if (size !== size) wrong("it has no size");
  if (size < 0) throw new RangeError("its size is negative");
  if (typeof other.has !== "function" || !(isTable(other) || typeof other.keys === "function")) wrong("it is nothing like a Set");
  return size;
};
const copy = (from) => {
  const all = new Set();
  isCut(from, (key) => {
    all.add(key);
  });
  return all;
};

function forEach(act, self) {
  if ($kin(this) !== Set) wrong("forEach is not made for this object");
  if (typeof act !== "function") wrong("it is not a function");
  isCut(this, (key) => {
    act.call(self, key, key, this);
  });
}

function union(other) {
  sizeOf(this, other);
  const all = copy(this);
  isCut(other, (key) => {
    all.add(key);
  });
  return all;
}

function intersection(other) {
  const isLess = this.size <= sizeOf(this, other);
  const all = new Set();
  isCut(isLess ? this : other, (key) => {
    if (isLess ? other.has(key) : this.has(key)) all.add(key);
  });
  return all;
}

function difference(other) {
  const isLess = this.size <= sizeOf(this, other);
  const all = copy(this);
  isCut(isLess ? this : other, (key) => {
    if (!isLess || other.has(key)) all.delete(key);
  });
  return all;
}

function symmetricDifference(other) {
  sizeOf(this, other);
  const all = copy(this);
  isCut(other, (key) => {
    if (this.has(key)) all.delete(key);
    else all.add(key);
  });
  return all;
}

function isSubsetOf(other) {
  return !(this.size > sizeOf(this, other)) && !isCut(this, (key) => !!other.has(key));
}

function isSupersetOf(other) {
  return !(this.size < sizeOf(this, other)) && !isCut(other, (key) => this.has(key));
}

function isDisjointFrom(other) {
  const isLess = this.size <= sizeOf(this, other);
  return !isCut(isLess ? this : other, (key) => !(isLess ? other.has(key) : this.has(key)));
}

// What a new one is made of. The engine calls it.
function $fill(items) {
  const add = this.add;
  if (Array.isArray(items)) for (let i = 0; i < items.length; i++) add.call(this, items[i]);
  else for (const item of items) add.call(this, item);
  return this;
}
