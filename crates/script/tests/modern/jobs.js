// SPDX-License-Identifier: GPL-3.0-only
// The order in which promises, async functions and timers run.

//-- then runs after the file
Promise.resolve().then(() => print("job")); print("file");

//-- jobs run in the order in which they were made
Promise.resolve().then(() => print(1)).then(() => print(3)); Promise.resolve().then(() => print(2)).then(() => print(4));

//-- the function of a new promise runs at once
print(1); new Promise(resolve => { print(2); resolve(); print(3); }).then(() => print(5)); print(4);

//-- await gives way once
async function f() { print("a"); await null; print("c"); } f(); print("b");

//-- await of a promise and of a value take the same turns
const f = async (name, value) => { await value; print(name, 1); await value; print(name, 2); }; f("value", 5); f("promise", Promise.resolve(5)); Promise.resolve().then(() => print("then 1")).then(() => print("then 2")).then(() => print("then 3"));

//-- return of a promise from then takes more turns
Promise.resolve().then(() => Promise.resolve("late")).then(v => print(v)); Promise.resolve().then(() => print(1)).then(() => print(2)).then(() => print(3)).then(() => print(4)).then(() => print(5));

//-- return of a promise from an async function
async function a() { return Promise.resolve("a"); } async function b() { return await Promise.resolve("b"); } async function c() { return "c"; } a().then(print); b().then(print); c().then(print); let p = Promise.resolve(); for (let i = 0; i < 5; i++) p = p.then(() => print(i));

//-- resolve with a promise
const inner = Promise.resolve("in"); new Promise(r => r(inner)).then(print); inner.then(() => print("direct")).then(() => print("two")).then(() => print("three"));

//-- something that has then
const thenable = { then(resolve) { print("asked"); resolve("thenable"); } }; Promise.resolve(thenable).then(print); (async () => print(await thenable))(); print("file");

//-- a then that throws, and one that answers twice
Promise.resolve({ then() { throw new Error("bad then"); } }).catch(e => print(e.message)); Promise.resolve({ then(a, b) { a(1); a(2); b(3); throw 4; } }).then(print);

//-- errors go down the chain
Promise.reject(new Error("no")).then(() => print("not here")).catch(e => { print(e.message); return "well"; }).then(print).finally(() => print("last"));

//-- an error in then
Promise.resolve().then(() => { throw new TypeError("in then"); }).then(null, e => print(e.name));

//-- finally gives the value on
Promise.resolve(1).finally(() => 2).then(print); Promise.reject(3).finally(() => 4).catch(print); Promise.resolve(5).finally(() => { throw 6; }).catch(print);

//-- finally takes turns
Promise.resolve("f").finally(() => {}).then(print); let p = Promise.resolve(); for (let i = 0; i < 6; i++) p = p.then(() => print(i));

//-- a promise answers once
new Promise((resolve, reject) => { resolve(1); resolve(2); reject(3); throw 4; }).then(print, () => print("wrong"));

//-- all
Promise.all([1, Promise.resolve(2), new Promise(r => setTimeout(r, 5, 3))]).then(v => print(v.join())); Promise.all([]).then(v => print("empty", v.length)); Promise.all([Promise.reject("first"), Promise.reject("second")]).catch(print);

//-- allSettled
Promise.allSettled([1, Promise.reject("no")]).then(all => { for (const { status, value, reason } of all) print(status, value, reason); });

//-- any and race
Promise.any([Promise.reject(1), Promise.resolve(2), 3]).then(print); Promise.any([Promise.reject(1)]).catch(e => print(e.name, e.errors.join())); Promise.race([new Promise(() => {}), Promise.resolve("race")]).then(print); Promise.race([Promise.reject("lost"), 1]).catch(print);

//-- the order of all, race and any
Promise.all([1, 2]).then(() => print("all")); Promise.race([1, 2]).then(() => print("race")); Promise.any([1, 2]).then(() => print("any")); Promise.allSettled([1]).then(() => print("settled")); let p = Promise.resolve(); for (let i = 0; i < 5; i++) p = p.then(() => print(i));

//-- withResolvers
const { promise, resolve } = Promise.withResolvers(); promise.then(print); resolve("made"); print(promise instanceof Promise);

//-- then without a function
Promise.resolve(1).then().then(null).then(5).then(print); Promise.reject(2).then(5).catch().catch(print);

//-- try and await
async function f() { try { await Promise.reject(new Error("caught")); } catch (e) { print(e.message); } finally { await null; print("finally"); } return "end"; } f().then(print);

//-- return in try does not wait, and return await does
const bad = async () => { throw new Error("x"); }; async function a() { try { return bad(); } catch { return "a caught"; } } async function b() { try { return await bad(); } catch { return "b caught"; } } a().catch(() => print("a not caught")); b().then(print);

//-- await in a loop
const wait = n => new Promise(r => setTimeout(r, 1, n)); let sum = 0; for (const n of [1, 2, 3]) sum += await wait(n); print(sum);

//-- await in the middle of an expression
let a = 1; const f = async () => { a = 5; return 10; }; const b = a + await f() + a; print(b); const o = { x: 1 }; o.x += await f(); print(o.x);

//-- the left side is read before await
let x = 1; const add = async n => { x = x + await n; }; await Promise.all([add(1), add(10)]); print(x);

//-- two async functions take turns
const steps = async (name, n) => { for (let i = 0; i < n; i++) { print(name + i); await null; } }; await Promise.all([steps("a", 3), steps("b", 2)]); print("end");

//-- await at the top of a file
print(await Promise.resolve("top")); const { a } = await (async () => ({ a: 1 }))(); print(a);

//-- jobs before timers
setTimeout(() => print("timer 0")); setTimeout(() => { print("timer 1"); Promise.resolve().then(() => print("job of timer 1")); }, 0); setTimeout(() => print("timer 2"), 0); Promise.resolve().then(() => print("job")); queueMicrotask(() => print("microtask")); print("file");

//-- timers in the order of their times
setTimeout(print, 30, "c"); setTimeout(print, 10, "a"); setTimeout(print, 20, "b", 2);

//-- a timer that is taken back
const id = setTimeout(() => print("never"), 5); clearTimeout(id); clearTimeout(undefined); setTimeout(() => print("other"), 6);

//-- an interval
let n = 0; const id = setInterval(() => { print(++n); if (n === 3) clearInterval(id); }, 1);

//-- a rejection that is taken later in the same turn
const p = Promise.reject(new Error("late")); p.catch(() => print("taken"));

//-- a rejection that nobody takes
Promise.reject(new RangeError("nobody")); print("file");

//-- an async function that fails and nobody takes it
(async () => { await null; nothing(); })(); print("file"); setTimeout(() => print("never"), 5);

//-- an error at the top after await
await null; print("so far"); throw new TypeError("top");

//-- a promise that never comes ends the file
new Promise(() => {}).then(print); print("end");

//-- async methods, arrows and this
class A { n = 1; async up() { await null; return ++this.n; } later = async () => this.n; static async make() { return new this(); } } const a = await A.make(); print(await a.up(), await a.later(), a.up() instanceof Promise);

//-- async generators ask in order
async function* g() { let i = 0; while (i < 3) { print("make", i); yield i++; } } const it = g(); const all = [it.next(), it.next(), it.next(), it.next()]; for (const p of all) p.then(({ value, done }) => print(value, done));

//-- a long chain of async calls
const down = async n => (n === 0 ? 0 : 1 + await down(n - 1)); print(await down(50));

//-- arguments of an async function are worked out at once
const f = async (a = (() => { throw new Error("default"); })()) => a; f().catch(e => print(e.message)); print("after");

//-- microtasks from microtasks come before timers
setTimeout(() => print("timer")); let n = 0; const again = () => { if (++n < 5) queueMicrotask(again); else print("fifth"); }; queueMicrotask(again);

//-- a promise of a class of ours
class P extends Promise { hi() { return "hi"; } } const p = P.resolve(3); const q = p.then(x => x + 1); print(p instanceof P, q instanceof P, q.hi(), await q, P.all([1]) instanceof P, (await P.all([1, p])).join());

//-- for await that is left waits for the end
const it = { [Symbol.asyncIterator]() { let i = 0; return { next: async () => ({ value: i++, done: false }), async return() { print("closing"); await null; print("closed"); return {}; } }; } };
for await (const x of it) { print(x); if (x === 1) break; } print("after"); try { for await (const x of it) throw new TypeError("mine"); } catch (error) { print(error.message); }
//> as Node

//-- an async generator inside another
async function* a() { try { yield 1; yield 2; } finally { print("a is over"); } } async function* b() { yield* a(); yield* [Promise.resolve(3), 4]; } for await (const x of b()) print(x); for await (const x of b()) break; print("end");
//> as Node

//-- await in finally keeps what was on its way
const f = async () => { try { return "value"; } finally { await null; print("late"); } }; print(await f()); const g = async () => { try { throw new Error("one"); } finally { await null; print("late again"); } }; await g().catch(error => print(error.message));

//-- the turns of an async generator
let left = 12; const tick = () => { print("tick"); if (--left) queueMicrotask(tick); }; queueMicrotask(tick); async function* g() { yield 1; yield 2; return 3; } const it = g(); for (const name of ["a", "b", "c", "d"]) it.next().then(({ value }) => print(name, value));
