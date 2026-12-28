// SPDX-License-Identifier: GPL-3.0-only
// Walks through an object that holds others.
const tree = { name: "root", kids: [{ name: "a", kids: [{ name: "a1" }, { name: "a2" }] }, { name: "b" }] };

function* walk({ name, kids = [] }, path = []) {
  const here = [...path, name];
  yield here;
  for (const kid of kids) yield* walk(kid, here);
}

for (const path of walk(tree)) console.log(`${"  ".repeat(path.length - 1)}${path.at(-1)}`);
const longest = [...walk(tree)].reduce((a, b) => (b.length > a.length ? b : a));
console.log(longest.join("/"), [...walk(tree)].some(path => path.includes("b")));
const depth = node => 1 + Math.max(0, ...(node.kids ?? []).map(depth));
console.log(depth(tree));
