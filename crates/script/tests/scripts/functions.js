// SPDX-License-Identifier: GPL-3.0-only
// Functions, `this` and files. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/functions.golden, in the same order.

//--
let s = {b: 5}; load("adds.js", s); show(s);

//--
let g = function() { let hidden = 5; load("usesprint.js"); }; g();

//--
let g = function() { let hidden = 5; load("usesprint.js", {}); }; g();

//--
let hidden = 6; load("usesprint.js", {}); show(typeof set);

//--
let hidden = 6; let s = {hidden: 7}; load("usesprint.js", s); show(s, hidden); show(typeof set);

//--
let hidden = 6; load("usesprint.js"); show(hidden); show(set);

//--
let m = load("mod.js", {}); show(m.get());

//--
let m = load("mod.js"); show(m.get());

//--
let f = function(g) { g(); }; let x = 1; f(function() { let x = 2; x = 3; }); show(x);

//--
let a = [3, 1, 2]; let s = function(a, i, j) { let t = a[i]; a[i] = a[j]; a[j] = t; }; s(a, 0, 1); show(a);

//--
let f = function(x, x) { return x; }; show(f(1, 2));

//--
let i = 0; let f = function() { i++; return i; }; show(f() + f() * f());

//--
let o = {}; let f = function() { print("f"); return o; }; let g = function() { print("g"); return "k"; }; let h = function() { print("h"); return 1; }; f()[g()] = h(); show(o); f()[g()] += h(); show(o);

//--
let s = "a,b,c"; let out = []; let i = 0; while (i >= 0) { let j = s.indexOf(",", i); if (j < 0) { out.push(s.slice(i)); break; } out.push(s.slice(i, j)); i = j + 1; } show(out);

//--
let f = function() { return 1 }; let g = f() + 1; show(g); if (f()) show(2);

//--
let f = function() { if (1) { return 5; } return 6; }; show(f());

//--
let f = function() { while (1) { if (1) { { return 5; } } } }; show(f(), f(), 7);

//--
for (let i = 0; i < 2; i++) { for (let j = 0; j < 2; j++) { if (j === 1) { continue; } { print(i, j); } } }

//--
let x = 5; if (x > 3) { let y = x * 2; if (y > 5) { let z = y + x; print(z); } }

//--
let s = 0; for (let i = 0; i < 5; i++) { if (i === 2) { continue; } if (i === 4) { break; } s += i; } show(s);

//--
{ print(1); { print(2); } } print(3);

//--
if (true) { print(1) } if (false) { print(2) } else if (false) { print(3) } else { print(4) }

//--
if (true) { print(1); }
print(2);

//--
let f = function(a) { return a; }
;
print(f(1));

//--
while (false); print(1);

//--
for (let i = 0; i < 2; i++); print(1);

//--
if (1); print(1);

//--
let i = 0; while (i++ < 3) print(i);

//--
let o = { }; let k = o.a.b;

//--
let o = {a: 5}; o.a();

//--
let o = {a: 5}; o.zork();

//--
let v = 5; v();

//--
print(1)(2);

//--
Object();

//--
global();

//--
let s = "abc"; s.length = 5; show(s);

//--
let s = "abc"; s[0] = "x"; show(s);

//--
let a = 1; show(a.toString().length, (a + 1).toString(), a.toString() + "x");

//--
let a = [1, 2, 3]; a.splice(0, 1); show(a); a.splice(1, 0, "x", "y"); show(a, a.length);

//--
let o = {1: 2};

//--
let o = {"1": 2, "x y": 3}; show(o[1], o["x y"]);

//--
let n = null; if (n === null) { print("null"); } if (!n) print("not");

//--
let a = 10; let b = 3; print(a / b, a % b, a * b, a - b, a + b, a & b, a | b, a ^ b, a << b, a >> 1, -a >>> 28);

//--
let x = 3; let y = x > 2 && x < 5 && "yes" || "no"; print(y);
