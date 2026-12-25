// SPDX-License-Identifier: GPL-3.0-only
// Iterators, generators, and what goes over them.

//-- an iterator of ours
const upTo = n => ({ [Symbol.iterator]() { let i = 0; return { next: () => (i < n ? { value: i++, done: false } : { value: undefined, done: true }) }; } });
print([...upTo(3)].join(), Math.max(...upTo(4)), Array.from(upTo(2), n => n * 2).join()); const [a, b, c] = upTo(2); print(a, b, c); for (const n of upTo(2)) print(n);

//-- an iterator is closed when it is left early
const make = () => ({ n: 0, next() { return { value: this.n++, done: false }; }, return() { print("closed"); return {}; }, [Symbol.iterator]() { return this; } });
for (const n of make()) if (n === 2) break; const [x, y] = make(); print(x, y); try { for (const n of make()) throw new Error("out"); } catch (error) { print(error.message); }
(() => { for (const n of make()) return n; })(); outer: for (;;) { for (const n of make()) break outer; }

//-- an iterator that ends by itself is not closed
const it = { i: 0, next() { return { done: this.i++ > 1, value: this.i }; }, return() { print("closed"); return {}; }, [Symbol.iterator]() { return this; } }; for (const n of it) print(n); it.i = 0; const [a, b, c] = it; print(a, b, c);

//-- an error while closing
const bad = { next: () => ({ value: 1, done: false }), return() { throw new Error("closing"); }, [Symbol.iterator]() { return this; } };
try { for (const n of bad) break; } catch (error) { print(error.message); } try { for (const n of bad) throw new Error("body"); } catch (error) { print(error.message); }

//-- what is no iterator
for (const f of [() => { for (const a of 5); }, () => [...{}], () => { const [a] = null; }, () => new Map([1]), () => { for (const a of { [Symbol.iterator]: () => 5 }); }]) { try { f(); print("fine"); } catch (error) { print(error.name); } }

//-- a generator
function* g() { const a = yield 1; print("got", a); const b = yield a + 1; return a + b; }
const it = g(); print(it.next("lost").value, it.next(5).value); const end = it.next(6); print(end.value, end.done, it.next().value, it.next().done);

//-- a generator starts with the first next
function* g() { print("started"); yield 1; } const it = g(); print("made"); it.next();

//-- return and throw in a generator
function* g() { try { yield 1; yield 2; } catch (e) { print("caught", e); yield 3; } finally { print("cleaned"); } }
let it = g(); it.next(); print(it.return(9).value, it.next().done); it = g(); it.next(); print(it.throw("x").value, it.next().done); it = g(); try { it.throw(new Error("early")); } catch (e) { print(e.message); } print(it.next().done);

//-- a generator that does not let itself be ended
function* g() { try { yield 1; } finally { yield "not yet"; } } const it = g(); it.next(); print(it.return(5).value, it.next().value, it.next().value);

//-- one generator inside another
function* inner() { const a = yield "i1"; print("inner got", a); return "back"; } function* outer() { yield 0; const r = yield* inner(); print(r); yield* [7, 8]; yield* "ab"; }
const it = outer(); it.next(); it.next(); print(it.next("hello").value); print([...it].join());

//-- throw goes to the inner one
function* inner() { try { yield 1; } catch (e) { yield "inner " + e; } } function* outer() { yield* inner(); yield "after"; } const it = outer(); it.next(); print(it.throw("x").value, it.next().value);

//-- a generator without an end
function* numbers(n = 0) { while (true) yield n++; } const first = []; for (const n of numbers(5)) { if (n > 8) break; first.push(n); } print(first.join());

//-- generators as methods
const o = { *a() { yield 1; }, *[Symbol.iterator]() { yield* this.a(); yield 2; } }; class T { #kids = []; constructor(v, ...kids) { this.v = v; this.#kids = kids; } *walk() { yield this.v; for (const k of this.#kids) yield* k.walk(); } }
print([...o].join(), [...new T(1, new T(2, new T(3)), new T(4)).walk()].join());

//-- a generator that runs cannot be asked again
function* g() { try { it.next(); } catch (error) { yield error.name; } } const it = g(); print(it.next().value);

//-- a generator keeps its place in loops and trys
function* g() { for (let i = 0; i < 2; i++) { for (const c of "ab") { try { yield c + i; } finally { yield "f" + i; } } } } print([...g()].join());

//-- arguments and this in a generator
function* g() { yield this?.n; yield arguments.length; } print([...g.call({ n: 4 }, 1, 2)].join());

//-- entries, keys and values
print([...["a", "b"].entries()].join(";"), [...["a", "b"].keys()].join(), [...["a"].values()].join(), [...new Map([[1, 2]])].join(), [...new Set("aab")].join(""), [..."ab"].entries().next().value.join());

//-- a list that changes under a loop
const list = [1, 2, 3]; for (const n of list) { if (n === 1) list.push(4); if (n === 2) list.shift(); print(n); }

//-- a map that changes under a loop
const m = new Map([[1, 1], [2, 2], [3, 3]]); for (const [k] of m) { print(k); if (k === 1) { m.delete(2); m.set(4, 4); } if (k === 3) { m.delete(1); m.set(1, 1); } if (m.size > 5) break; }

//-- helpers of iterators
function* n() { let i = 0; try { while (true) yield i++; } finally { print("closed"); } }
print(n().filter(x => x % 2).map(x => x * x).drop(1).take(3).toArray().join(), n().some(x => x > 3), n().find(x => x > 5), n().take(4).reduce((a, b) => a + b), [1, 2].values().flatMap(x => [x, x]).toArray().join(), n().take(2).every(x => x < 5));

//-- Iterator.from
print(Iterator.from({ i: 0, next() { return { value: this.i, done: this.i++ > 2 }; } }).toArray().join(), Iterator.from("abc").map(c => c + c).toArray().join());

//-- a pattern takes only what it needs
let asked = 0; const it = { [Symbol.iterator]: () => ({ next: () => ({ value: ++asked, done: false }) }) }; const [] = it; print(asked); const [, , a] = it; print(asked, a);

//-- spread leaves holes undefined
const list = [1, , 3]; print([...list].length, 1 in list, 1 in [...list], [...list][1]);

//-- async is one at a time
async function* g() { yield 1; yield await Promise.resolve(2); yield Promise.resolve(3); } const all = []; for await (const n of g()) all.push(n); print(all.join());

//-- for await over a plain list
for await (const n of [1, Promise.resolve(2)]) print(n);

//-- an async generator that is left
async function* g() { try { yield 1; yield 2; } finally { await null; print("closed"); } } for await (const n of g()) { print(n); break; } print("after");
//> as Node

//-- an async iterator of ours
const o = { [Symbol.asyncIterator]() { let i = 0; return { async next() { return { done: i > 1, value: i++ }; } }; } }; for await (const n of o) print(n);
