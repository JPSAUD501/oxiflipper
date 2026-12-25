// SPDX-License-Identifier: GPL-3.0-only
// The grammar that is more than names and functions.

//-- switch
function f(x) { switch (x) { case 1: return "one"; case 2: case 3: return "few"; default: return "many"; } }
print(f(1), f(2), f(3), f(4), f("1"));

//-- switch falls through, and default is anywhere
function f(x) { let s = ""; switch (x) { case 1: s += 1; default: s += "d"; case 2: s += 2; break; case 3: s += 3; } return s; }
print(f(1), f(2), f(3), f(4));

//-- switch works its cases out one after the other
const log = []; const c = n => { log.push(n); return n; };
switch (2) { case c(1): case c(2): log.push("in"); break; case c(3): }
print(log.join());

//-- a name in a switch belongs to all of it
switch (1) { case 0: let a; break; case 1: a = 5; print(a); }

//-- a label
const log = [];
outer: for (let i = 0; i < 3; i++) { for (let j = 0; j < 3; j++) { if (j === 1) continue outer; if (i === 2) break outer; log.push(i + "" + j); } }
print(log.join());

//-- a label on a block
out: { print("in"); if (true) break out; print("not here"); }
print("after");

//-- do while, and while
let n = 0; do { n++; if (n === 2) continue; } while (n < 5); while (n-- > 2); print(n);

//-- for without its parts
let i = 0; for (;;) { if (i++ > 3) break; } print(i);

//-- for in
const o = { b: 1, a: 2, 2: 3, 1: 4 }; const keys = []; for (const key in o) keys.push(key); print(keys.join());

//-- for in goes over what is inherited
const parent = { a: 1 }; const child = Object.create(parent); child.b = 2;
const keys = []; for (const key in child) keys.push(key); print(keys.join());

//-- for in of nothing
for (const key in null) print(key); for (const key in undefined) print(key); for (const key in "ab") print(key, typeof key);

//-- for of
for (const x of [1, 2]) print(x); for (const c of "añ😀") print(c, c.length);

//-- template texts
const a = 5; print(`a is ${a}, and ${a > 3 ? `more than ${3}` : "less"}`, `two
lines`.length, `\${a}`, `${1}${2}`);

//-- a tag gets the pieces
function tag(texts, ...values) { return texts.join("|") + "/" + values.join("|") + "/" + texts.raw.join("|"); }
print(tag`a${1}\n${2}b`, String.raw`\n${1}`.length);

//-- a tag gets the same pieces each time
const same = texts => texts; const f = () => same`a`; print(f() === f(), Object.isFrozen(f()));

//-- numbers
print(0xff, 0b101, 0o17, 1_000_000, .5, 5., 1e3, 1E-2, 0x1F_FF);

//-- texts with signs
print("\x41B\u{43}\u{1F600}".length, "a\
b", '\'"', "\0".length, "\v\t".length, "\q");

//-- short names and methods
const a = 1, b = 2; const o = { a, b, sum() { return this.a + this.b; }, "c d": 3, [`e${a}`]: 4, 5: 5 };
print(o.sum(), o["c d"], o.e1, o[5]);

//-- get and set
const o = { n: 1, get twice() { return this.n * 2; }, set twice(value) { this.n = value / 2; } };
o.twice = 10; print(o.n, o.twice);

//-- spread in calls, lists and objects
const list = [2, 3]; const f = (...all) => all.join("-");
print(f(1, ...list, 4, ..."ab"), [...list, ...list].length, Object.entries({ a: 1, ...{ a: 2, b: 3 }, ...null }).join(";"));

//-- patterns
const [a, , b = 5, ...rest] = [1, 2, undefined, 4, 5]; const { x, y: { z = 7 } = {}, ...others } = { x: 1, p: 2, q: 3 };
print(a, b, rest.join(), x, z, Object.keys(others).join());

//-- patterns that assign
let a = 1, b = 2; const o = {}; [a, b] = [b, a]; ({ a: o.first, b: o["second"] = 9 } = { a: 5 }); [o.third] = "xy";
print(a, b, o.first, o.second, o.third);

//-- patterns in parameters
const f = ({ a, b: [c, d] = [3, 4] }, [e = 5] = []) => [a, c, d, e].join();
print(f({ a: 1 }), f({ a: 1, b: [2] }, [6]));

//-- patterns in a loop
for (const { id, tags: [first] } of [{ id: 1, tags: ["a", "b"] }, { id: 2, tags: [] }]) print(id, first);

//-- a pattern with a name that is worked out
const key = "b"; const { [key]: value, ["a" + 1]: other = "none" } = { b: 2 }; print(value, other);

//-- a pattern of nothing
try { const { a } = null; } catch (error) { print(error.name); } try { const [a] = {}; } catch (error) { print(error.name); }

//-- a question before a dot
const o = { a: { b: () => 5 }, list: [1] }, no = null;
print(o?.a?.b(), o.x?.b.c.d, no?.a[nothing()], o.a.c?.(), o.list?.[0], delete no?.a, (no?.a)?.b);

//-- a question keeps this
const o = { n: 3, get() { return this.n; } }; print(o?.get(), o.get?.(), o?.["get"]());

//-- a question before a number is a choice
const a = 1; print(a?.5:1);

//-- two questions
print(null ?? 1, undefined ?? 2, 0 ?? 3, "" ?? 4, false ?? 5, (null || undefined) ?? 6);

//-- assignments that may not happen
let a = null, b = 1, c = 0; const log = []; const v = x => { log.push(x); return x; };
a ??= v(1); a ??= v(2); b &&= v(3); c &&= v(4); c ||= v(5); b ||= v(6); print(a, b, c, log.join());

//-- power
print(2 ** 10, 2 ** 3 ** 2, (-2) ** 2, 2 ** -1); let a = 3; a **= 2; print(a);

//-- the order of operators
print(1 + 2 * 3 - 4 / 2 % 3, 1 + 1 << 2, 5 & 3 | 4 ^ 1, !0 + 1, -2 + +"3", 1 < 2 === true, "a" + 1 + 2, 1 + 2 + "a", typeof 1 + 1);

//-- choice goes to the right
const f = n => n < 0 ? "minus" : n === 0 ? "zero" : n > 9 ? "many" : "some"; print(f(-1), f(0), f(10), f(5));

//-- arrows in a choice
const f = true ? (a) => (a) : (b) => (b), g = false ? a => ({ a }) : (b) => { return [b]; }; print(f(1), g(2).length);

//-- an arrow with a bracket around everything
const f = ((a, { b }, [c] = [3]) => { return (a, b, c); }); print(f(1, { b: 2 }));

//-- in and instanceof
print("a" in { a: 1 }, 0 in [5], 1 in [5], [] instanceof Array, [] instanceof Object, (() => {}) instanceof Function, 1 instanceof Number);

//-- in in the head of a for
for (let i = ("a" in { a: 1 }) ? 1 : 5; i < 2; i++) print(i);

//-- a division and a regular expression
const g = 2, i = 1, a = 8; print(a / g / i, /=/.test("="), a /g/ i, [/[/]/.source].length);

//-- a comment with a line end ends the line
let a = 1 /*
*/ let b = 2; print(a, b);

//-- line ends in the code
const f = async => async
print(f(1)) // a comment
/* and */ print("next")
//> as Node

//-- a class, and all that is in one
class A { static made = 0; #size = 1; name = "a"; static { A.made = 10; } constructor(size) { this.#size = size; A.made++; }
  get size() { return this.#size; } set size(v) { this.#size = v; } static of(...all) { return all.map(n => new A(n)); }
  ["get" + 1]() { return this.name; } #hidden() { return "h" + this.#size; } show() { return this.#hidden(); } static has(o) { return #size in o; } }
const [x, y] = A.of(1, 2); x.size = 5; print(A.made, x.size, y.get1(), x.show(), A.has(y), A.has({}));

//-- an object at the start of a line is a block
{ a: 1 } print("block");

//-- debugger does nothing
debugger; print("went on");

//-- a wrong assignment
1 = 2;

//-- a wrong target in a pattern
({ a: 1 }) = 1;

//-- break outside of a loop
break;

//-- a label that is not there
for (;;) { continue nowhere; }

//-- a bracket that is not closed
print((1 + 2);

//-- a text that does not end
print("abc);

//-- an octal number
print(010);

//-- with
with ({ a: 1 }) print(a);

//-- delete of a name
let a; delete a;

//-- await is no name
let await = 1;

//-- questions and an or without brackets
print(null ?? 1 || 2);

//-- minus before a power
print(-2 ** 2);
