// SPDX-License-Identifier: GPL-3.0-only
// What a `Set` can do, beside what the engine does itself.

const wrong = (what) => {
  throw new TypeError(what);
};
const isTable = (value) => $kin(value) === Set || $kin(value) === Map;
// Goes over the keys of a table, or over those that `keys` gives, until `act` says `false`. It says whether that happened.
const isCut = (from, act, keys) => {
  if (isTable(from)) {
    const at = [from, null, 0, null, null];
    while ($step(at)) if (act(at[3]) === false) return true;
    return false;
  }
  const all = keys.call(from);
  if ($kin(all) === undefined) wrong("its `keys` give nothing to go through");
  const next = all.next;
  for (let step = next.call(all); !step.done; step = next.call(all)) {
    if (act(step.value) === false) {
      if (all.return) all.return();
      return true;
    }
  }
  return false;
};
// Sees to it that both are sets, and reads once what the other one has: its size, `has` and `keys`.
const both = (self, other) => {
  if ($kin(self) !== Set) wrong("it is no Set");
  if ($kin(other) === undefined) wrong("it is nothing like a Set");
  const size = +other.size;
  if (size !== size) wrong("it has no size");
  if (size < 0) throw new RangeError("its size is negative");
  const has = other.has;
  if (typeof has !== "function") wrong("it is nothing like a Set");
  const keys = other.keys;
  if (typeof keys !== "function" && !isTable(other)) wrong("it is nothing like a Set");
  return {
    isLess: self.size <= size,
    isMore: self.size >= size,
    has: (key) => !!has.call(other, key),
    isCut: (act) => isCut(other, act, keys),
  };
};
const copy = (from) => {
  const all = new Set();
  isCut(from, (key) => {
    all.add(key);
  });
  return all;
};

function forEach(act, self = undefined) {
  if ($kin(this) !== Set) wrong("forEach is not made for this object");
  if (typeof act !== "function") wrong("it is not a function");
  isCut(this, (key) => {
    act.call(self, key, key, this);
  });
}

function union(other) {
  const their = both(this, other);
  const all = copy(this);
  their.isCut((key) => {
    all.add(key);
  });
  return all;
}

function intersection(other) {
  const their = both(this, other);
  const all = new Set();
  if (their.isLess) {
    isCut(this, (key) => {
      if (their.has(key)) all.add(key);
    });
  } else {
    their.isCut((key) => {
      if (this.has(key)) all.add(key);
    });
  }
  return all;
}

function difference(other) {
  const their = both(this, other);
  const all = copy(this);
  if (their.isLess) {
    isCut(this, (key) => {
      if (their.has(key)) all.delete(key);
    });
  } else {
    their.isCut((key) => {
      all.delete(key);
    });
  }
  return all;
}

function symmetricDifference(other) {
  const their = both(this, other);
  const all = copy(this);
  their.isCut((key) => {
    if (this.has(key)) all.delete(key);
    else all.add(key);
  });
  return all;
}

function isSubsetOf(other) {
  const their = both(this, other);
  return their.isLess && !isCut(this, their.has);
}

function isSupersetOf(other) {
  const their = both(this, other);
  return their.isMore && !their.isCut((key) => this.has(key));
}

function isDisjointFrom(other) {
  const their = both(this, other);
  return !(their.isLess ? isCut(this, (key) => !their.has(key)) : their.isCut((key) => !this.has(key)));
}

// What a new one is made of. The engine calls it.
function $fill(items) {
  const add = this.add;
  if (typeof add !== "function") wrong("its `add` is not a function");
  if (Array.isArray(items)) for (let i = 0; i < items.length; i++) add.call(this, items[i]);
  else for (const item of items) add.call(this, item);
  return this;
}
