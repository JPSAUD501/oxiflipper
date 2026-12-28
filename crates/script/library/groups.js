// SPDX-License-Identifier: GPL-3.0-only
// What `Map` has.

function groupBy(items, act) {
  if (typeof act !== "function") throw new TypeError("it is not a function");
  const all = new Map();
  let count = 0;
  const add = (item) => {
    const key = act(item, count++);
    const group = all.get(key);
    if (group) group.push(item);
    else all.set(key, [item]);
  };
  if (Array.isArray(items)) for (let i = 0; i < items.length; i++) add(items[i]);
  else for (const item of items) add(item);
  return all;
}
