// SPDX-License-Identifier: GPL-3.0-only
// What a `Map` can do, beside what the engine does itself.

function forEach(act, self = undefined) {
  if ($kin(this) !== Map) throw new TypeError("forEach is not made for this object");
  if (typeof act !== "function") throw new TypeError("it is not a function");
  // The map, where the engine is in it, and what it found there.
  const at = [this, null, 0, null, null];
  while ($step(at)) act.call(self, at[4], at[3], this);
}

// What a new one is made of. The engine calls it.
function $fill(pairs) {
  const put = this.set;
  if (typeof put !== "function") throw new TypeError("its `set` is not a function");
  const add = (pair) => {
    if ($kin(pair) === undefined) throw new TypeError("a map is made of pairs of a key and a value");
    put.call(this, pair[0], pair[1]);
  };
  if (Array.isArray(pairs)) for (let i = 0; i < pairs.length; i++) add(pairs[i]);
  else for (const pair of pairs) add(pair);
  return this;
}
