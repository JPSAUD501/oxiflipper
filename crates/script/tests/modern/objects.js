// SPDX-License-Identifier: GPL-3.0-only
// Objects, symbols and classes.

//-- the order of fields
const o = { b: 1, 10: 2, a: 3, 9: 4, "-1": 5, "01": 6 }; o.c = 7; delete o.b; o.b = 8;
print(Object.keys(o).join(), Object.values(o).join(), Object.entries(o)[0].join(":"));

//-- assign, fromEntries, groupBy
const o = Object.assign({ a: 1 }, null, { b: 2 }, { a: 3 }); print(o.a, o.b, Object.fromEntries([["x", 1], ["y", 2]]).y);
const groups = Object.groupBy([1, 2, 3, 4], n => (n % 2 ? "odd" : "even")); print(groups.odd.join(), groups.even.join(), Object.getPrototypeOf(groups));

//-- a frozen object
const o = Object.freeze({ a: 1, in: { b: 2 } });
for (const f of [() => { o.a = 2; }, () => { o.c = 3; }, () => { delete o.a; }]) { try { f(); } catch (error) { print(error.name); } }
o.in.b = 5; print(o.a, o.in.b, Object.isFrozen(o), Object.isSealed(o), Object.isExtensible(o), Object.isFrozen("a"));

//-- a sealed object, and one that does not grow
const s = Object.seal({ a: 1 }), p = Object.preventExtensions({ a: 1, b: 2 }); s.a = 2; delete p.b;
for (const f of [() => { delete s.a; }, () => { s.b = 1; }, () => { p.c = 1; }]) { try { f(); } catch (error) { print(error.name); } }
print(s.a, Object.keys(p).join(), Object.isSealed(s), Object.isFrozen(s), Object.isExtensible(p));

//-- a frozen list
const list = Object.freeze([1, 2]); for (const f of [() => list.push(3), () => { list[0] = 5; }, () => { list.length = 0; }]) { try { f(); } catch (error) { print(error.name); } } print(list.join());

//-- defineProperty
const o = {}; Object.defineProperty(o, "a", { value: 1 }); Object.defineProperty(o, "b", { get() { return this.a + 1; }, enumerable: true });
try { o.a = 2; } catch (error) { print(error.name); } try { o.b = 2; } catch (error) { print(error.name); } try { delete o.a; } catch (error) { print(error.name); }
print(o.a, o.b, Object.keys(o).join(), Object.getOwnPropertyNames(o).join());

//-- what a field is
const o = { a: 1, get b() { return 2; } }; const d = Object.getOwnPropertyDescriptor(o, "a"), g = Object.getOwnPropertyDescriptors(o).b;
print(d.value, d.writable, d.enumerable, d.configurable, typeof g.get, g.set, g.enumerable, Object.getOwnPropertyDescriptor(o, "c"));

//-- defineProperties and create
const o = Object.create({ up: 1 }, { a: { value: 5, enumerable: true }, b: { value: 6 } }); print(o.up, o.a, o.b, Object.keys(o).join(), JSON.stringify(o));

//-- a parent
const a = { name: "a", hi() { return "hi " + this.name; } }, b = { __proto__: a, name: "b" };
print(b.hi(), Object.getPrototypeOf(b) === a, a.isPrototypeOf(b), Object.hasOwn(b, "hi"), b.hasOwnProperty("name"), "hi" in b); Object.setPrototypeOf(b, null); print(b.hi, b.toString);

//-- a parent that is its own child
const a = {}, b = Object.create(a); try { Object.setPrototypeOf(a, b); } catch (error) { print(error.name); }

//-- a setter of the parent is used
const up = { set x(v) { this.y = v * 2; } }; const o = Object.create(up); o.x = 2; print(o.y, Object.keys(o).join());

//-- a getter runs once for each time that it is read
let reads = 0; const o = { get n() { return ++reads; } }; o.n; for (const f of [() => { o.n += 5; }, () => { o["n"]++; }]) { try { f(); } catch (error) { print(error.name, reads); } }

//-- Object.is and toString
print(Object.is(NaN, NaN), Object.is(0, -0), String({}), Object.prototype.toString.call([]), Object.prototype.toString.call(null), `${{ [Symbol.toStringTag]: "Card" }}`);

//-- symbols
const a = Symbol("a"), b = Symbol("a"); const o = { [a]: 1, c: 2 };
print(a === b, a.toString(), a.description, o[a], o[b], Object.keys(o).join(), Object.getOwnPropertySymbols(o).length, Symbol.for("x") === Symbol.for("x"), Symbol.keyFor(Symbol.for("x")));

//-- a symbol cannot be made with new
try { new Symbol(); } catch (error) { print(error.name); }

//-- super in an object
const up = { hi() { return "up"; } }; const o = { __proto__: up, hi() { return super.hi() + " and down"; } }; print(o.hi());

//-- call, apply and bind
function f(a, b) { return [this?.n, a, b].join(); } const o = { n: 1 }; const bound = f.bind(o, 2);
print(f.call(o, 2, 3), f.apply(o, [2, 3]), bound(3), bound.name, bound.length, f.call(undefined, 1), bound.call({ n: 9 }, 5));

//-- a bound constructor
function P(x, y) { this.x = x; this.y = y; } const Q = P.bind(null, 1); const q = new Q(2); print(q.x, q.y, q instanceof P, q instanceof Q);

//-- fields of a function
function f() {} f.count = 1; f.count++; print(f.count, Object.keys(f).join(), typeof f.prototype, f.prototype.constructor === f, (() => {}).prototype);

//-- a class
class A { constructor(n) { this.n = n; } get twice() { return this.n * 2; } add(m) { return new A(this.n + m); } static zero() { return new A(0); } toString() { return `A${this.n}`; } }
print(String(new A(2).add(3)), A.zero().twice, typeof A, A.name, A.length, Object.keys(new A(1)).join(), Object.keys(A.prototype).length);

//-- a class is no function to call
class A {} try { A(); } catch (error) { print(error.name); } const m = { f() {} }; try { new m.f(); } catch (error) { print(error.name); }

//-- a class that goes on from another
class A { constructor() { this.a = 1; } who() { return "A"; } static make() { return new this(); } } class B extends A { constructor() { super(); this.b = 2; } who() { return super.who() + "B"; } } class C extends B {}
const c = C.make(); print(c.a, c.b, c.who(), c instanceof A, c.constructor.name, Object.getPrototypeOf(C) === B);

//-- this before super
class A {} class B extends A { constructor() { this.a = 1; super(); } } try { new B(); } catch (error) { print(error.name); }
class C extends A { constructor() {} } try { new C(); } catch (error) { print(error.name); }

//-- the order of fields and constructors
const log = []; const v = name => { log.push(name); return name; };
class A { a = v("field a"); constructor() { v("body A"); this.hook(); } hook() { v("hook A"); } } class B extends A { b = v("field b"); hook() { v("hook B " + this.b); } constructor() { v("before"); super(); v("body B " + this.b); } }
new B(); print(log.join("; "));

//-- the order in which a class is made
const log = []; const k = name => { log.push(name); return name; };
class A { [k("a")] = log.push("value a"); static [k("b")] = log.push("value b"); [k("c")]() {} static { log.push("block"); } } print(log.join()); new A(); print(log.at(-1));

//-- private names
class A { #n = 1; static #made = 0; #up() { return ++this.#n; } get #twice() { return this.#n * 2; } go() { this.#up(); A.#made++; return [this.#n, this.#twice, A.#made].join(); } static read(o) { return o.#n; } static is(o) { return #n in o; } }
const a = new A(); print(a.go(), a.go(), A.read(a), A.is(a), A.is({}), Object.keys(a).length, a["#n"]); try { A.read({}); } catch (error) { print(error.name); }

//-- a private name that nobody declared
class A { read() { return this.#missing; } }

//-- private names of two classes from one text
const make = () => class { #x = 1; static has(o) { return #x in o; } }; const A = make(), B = make(); print(A.has(new A()), B.has(new A()));

//-- a private name is there only once
class Base { constructor(o) { return o; } } class Stamp extends Base { #x = 1; static has(o) { return #x in o; } } const o = {}; new Stamp(o); print(Stamp.has(o)); try { new Stamp(o); } catch (error) { print(error.name); }

//-- get and set of a class
class T { static #all = []; #c = 0; get f() { return this.#c * 9 / 5 + 32; } set f(v) { this.#c = (v - 32) * 5 / 9; T.#all.push(this.#c); } static get count() { return T.#all.length; } } const t = new T(); t.f = 212; print(t.f, T.count); try { T.count = 5; } catch (error) { print(error.name); }

//-- fields are their own, and arrows in them keep this
class A { n = 5; get = () => this.n; list = []; } const a = new A(), b = new A(); const { get } = a; a.list.push(1); print(get(), b.list.length, a.get === b.get);

//-- a field without a value
class A { a; "b c"; 5 = 1; static s; } const a = new A(); print(Object.keys(a).join(), a.a, "s" in A);

//-- new.target
function F() { return new.target === undefined ? "call" : "new"; } class A { constructor() { this.made = new.target.name; } } class B extends A {} print(F(), typeof new F(), new A().made, new B().made);

//-- instanceof can be ours
class Even { static [Symbol.hasInstance](n) { return n % 2 === 0; } } print(2 instanceof Even, 3 instanceof Even); try { 1 instanceof {}; } catch (error) { print(error.name); }

//-- a list of ours
class Stack extends Array { top() { return this[this.length - 1]; } } const s = new Stack(); s.push(1, 2); s[5] = 3; print(s.length, s.top(), s instanceof Array, Array.isArray(s), s.join());

//-- an error and a map of ours
class E extends Error { name = "E"; } class M extends Map { get(k) { return super.get(k) ?? "none"; } } const m = new M([["a", 1]]); print(String(new E("x")), m.get("a"), m.get("b"), m.size, m instanceof Map);

//-- a class in an expression
const A = class Inner { static who() { return Inner.name; } }; print(A.who(), A.name, typeof Inner, new (class { x = 1; })().x, (class {}).name === "");

//-- extends something that is worked out, or nothing
const mix = Base => class extends Base { mixed() { return "m"; } }; class A { a() { return "a"; } } class B extends mix(A) {} print(new B().mixed() + new B().a()); class N extends null { static x = 1; } print(N.x, Object.getPrototypeOf(N.prototype)); try { class Q extends 5 {} } catch (error) { print(error.name); }

//-- a method is taken from its object
class A { n = 1; read() { return this?.n; } } const { read } = new A(); print(read());

//-- super in static methods, getters and arrows
class A { static s() { return "s"; } get g() { return "g" + this.n; } } class B extends A { n = 2; static s() { return super.s() + "!"; } get g() { return (() => super.g + "?")(); } } print(B.s(), new B().g);

//-- getOwnPropertyNames of a class
class A { static x = 1; static f() {} a() {} get b() { return 1; } } print(Object.getOwnPropertyNames(A.prototype).join(), Object.getOwnPropertyNames(A).filter(n => n.length < 3).join());

//-- globalThis does not have the names of a file
let a = 1; globalThis.b = 2; print(globalThis.a, b, typeof globalThis, delete globalThis.b, typeof b);
