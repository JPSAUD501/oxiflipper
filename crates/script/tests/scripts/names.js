// SPDX-License-Identifier: GPL-3.0-only
// Where a name is seen, and loops. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/names.golden, in the same order.

//--
let i = 0; while (i < 2) { let j; print(j); j = i; i++; }

//--
let i = 0; while (i < 2) { i++; let j = i; } print(j);

//--
let x = 1; let x = x + 1; show(x);

//--
let x = 1; let x; show(x);

//--
{ let j = 1; } { let j; show(j); }

//--
if (1) { let j = 1; } show(j);

//--
let f = function(a) { let a; show(a); let a = 5; show(a); }; f(1);

//--
let f = function(a) { { let a = 2; } show(a); }; f(1);

//--
let k = 5; for (let k in {a: 1}) { let k = 3; } show(k);

//--
let r = []; for (let i = 0; i < 3; i++) { let o = {i: i}; r.push(o); } show(r);

//--
let v = Uint8Array([1, "a", 3]);

//--
let v = Uint8Array([1, 2]); v[0] = "a"; v[1] = true; show(v); v[0] = null; v[1] = {}; show(v); v[0] = 7.9; v[1] = -1; show(v);

//--
let v = Uint8Array([1, 2]); show(v.foo);

//--
let v = Uint8Array([1, 2]); show(v["length"]);

//--
let a = [1, 2]; show(a["length"], a["push"]); a["push"](3); show(a);

//--
let b = Uint8Array([1,2,3,4]).buffer; show(b.slice(0.5, 2.5));

//--
for (let k in {}) { print(k); } print("done");

//--
for (let k in null) { print(k); }

//--
for (let k in undefined) { print(k); }

//--
let o = {a: 1}; o["a"]++;

//--
let o = {a: {b: 1}}; o.a.b++; o.a["b"] = o.a["b"] + 1; o["a"].b--; show(o);

//--
let o = {s: "abc"}; show(o.s.length, o.s.slice(1).toUpperCase().at(0));

//--
show(2147483647 + 1, -2147483648 - 1, 65536 * 65536, 4294967296 * 4294967296, 1000000 * 1000000);

//--
print(2147483647 + 1, 65536 * 65536, 1e15, 1e17, 9007199254740991);

//--
show((123).toString(10), (-123).toString(16), (0).toString(2), (255).toString(2));

//--
show(parseInt);

//--
let f = function() { return zork; }; let o = {g: function() { return f(); }}; let h = [o]; h[0].g();

//--
let f = function() { [1].splice(); }; f();

//--
let o = {f: function() { return this.g(); }, g: function() { return this.x; }, x: 4}; show(o.f());

//--
let a = [function() { return this; }]; show(typeof a[0]());

//--
let f = function(a, b, c) { show(a, b, c); }; f(1, 2, 3, 4); f();

//--
let t = "a"; let o = {}; o[t + "b"] = 1; o.ab = 2; show(o);

//--
show(!null === true ? 1 : 2);

//--
show(1 < 2 && 2 < 3 || false);

//--
let x = 1; x === 1 ? print("a") : print("b");

//--
let x = 1; if (x === 1) { print("a") } else if (x === 2) { print("b") } else { print("c") }

//--
let x = 3; if (x === 1) { print("a") } else if (x === 2) { print("b") } else { print("c") }

//--
if (0) if (1) print(1) else print(2)

//--
let f = function() { return }; let g = function() { return; print(1) }; show(f(), g());

//--
let f = function() { return 1, 2; }; show(f());

//--
let f = function() { return function() { return 5; } }; show(f()());

//--
let x = {f: function() { return 1; }}.f(); show(x);

//--
let x = function() { return 7; }(); show(x);

//--
print("a"), print("b");

//--
let a = 5, b = a + 1; show(a, b);

//--
let a = 1; a = a === 1 ? 2 : 3; show(a);

//--
let a, b; a = b = 5, 6; show(a, b);

//--
let o = {a: 1, "b": {c: [1, {d: 2}]}, e: function(x) { return x }}; show(o.b.c[1].d, o.e(3));

//--
let o = {a: 1, b: 2, c: 3}; for (let k in o) { o[k + "x"] = 1; } show(o);

//--
let o = {a: 1, b: 2, c: 3}; for (let k in o) { if (k === "b") { break; } } show(k);

//--
let f = function() { return this.x; }; let o = {x: 1, f: f, g: function() { return f(); }}; show(o.f()); show(o.g());

//--
let o = {f: function() { let g = function() { return this; }; return g(); }}; show(o.f());

//--
let r = 0; let f = function(n) { if (n === 0) { return 0; } let r = f(n - 1); return r + n; }; show(f(5), r);

//--
let x = 5; { let x = 6; { let x = 7; show(x); } show(x); } show(x);

//--
let f = function() { for (let i = 0; i < 3; i++) { for (let k in {a: 1, b: 2}) { if (i === 1) { return [i, k]; } } } }; show(f(), f());

//--
let n = 0; for (let i = 0; i < 3; i++) { for (let k in {a: 1, b: 2}) { if (k === "b") { continue; } n++; { if (i === 1) { break; } } n += 10; } } show(n);

//--
let n = 0; while (true) { n++; if (n < 5) { continue; } { { break; } } } show(n);

//--
for (let i = 0; i < 2; i++) { let f = function() { return i; }; show(f()); }

//--
let fs = []; for (let i = 0; i < 2; i++) { fs.push(function() { return i; }); } let i = 9; show(fs[0](), fs[1]());

//--
let f = function() { y = 2; }; let y = 1; f(); show(y);

//--
let f = function() { y = 2; }; f();

//--
print = 5; show(print);

//--
show(global.nope); global.a = 1; show(a); let b = 2; show(global.b, global["b"]);

//--
let f = function() { let q = 1; return global.q; }; show(f());
