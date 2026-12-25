// SPDX-License-Identifier: GPL-3.0-only
// Errors, and the lines that they name. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/lines.golden, in the same order.

//--
let a = {x: 1};
let b = a.x +
  a.y.z +
  5;

//--
let a = {x: 1};
print(
  1,
  a.y.z,
  3
);

//--
let a = {x: 1};
let f = function() {
  let q = 1;

  return q.x;
};
print(
  1,
  f(),
  3
);

//--
let o = {
  a: 1,
  b: zork,
  c: 3
};

//--
if (1)
{
  zork
}

//--
if (zork
   ) { }

//--
for (let i = 0; i < 1;
  zork) {
 print(1);
}

//--
for (let k in
  zork) { }

//--
let o = {f: function() {
  return this.a.b.c; }};
o.f
 ();

//--
"a".slice();

//--
"a".slice("b");

//--
"a".slice(1, "b");

//--
"a".at();

//--
"a".at("b");

//--
"a".charCodeAt();

//--
"a".indexOf();

//--
"a".indexOf(5);

//--
"a".indexOf("a", "b");

//--
show("abcabc".indexOf(""), "abc".indexOf("c", 5), "abc".indexOf("c", -1), "abc".indexOf("b", -5), "abc".indexOf("", 2), "abcabc".indexOf("abc", 1), "ab".indexOf("abc"), "abcabc".indexOf("a", 1.7));

//--
show("hello".slice(0, -1), "hello".slice(-3, -1), "hello".slice(-1, -3), "hello".slice(2, 100));

//--
show("hello".toUpperCase(1, 2), "a".charCodeAt(-1));

//--
let s = "abc"; show(s["1"], s["length"], s[true]);

//--
let s = "abc"; show(s[NaN], s[1e10]);

//--
show(5.7.toString, (5).length);

//--
"abc".toString();

//--
let f = function(a, b) { show(this, a, b); }; f.apply({}, [1, 2, 3]); show(typeof f.apply);

//--
print.apply(null, [1, 2]);

//--
let f = function() {}; show(f.call);

//--
let f = function(){ return typeof arguments; }; show(f(1));

//--
let r = function(n) { return r(n + 1); }; let i = 0; print("x");

//--
let o = {}; o.self = o; show(typeof o.self.self); print(o.self === o);

//--
let a = 1; let f = function() { let a = 2; let g = function() { a = 5; }; g(); return a; }; print(f(), a);

//--
let f = function(cb) { let hidden = 3; return cb(); }; print(f(function() { return hidden; }));

//--
let f = function() { x = 1; }; let x = 0; f(); print(x);

//--
let i = 7; for (let i = 0; i < 2; i++) { } print(i); for (i = 0; i < 2; i++) {} print(i);

//--
for (let i = 0; i < 2; i++) { let i = 10; print(i); }

//--
for (let i = 0; i < 2; i++) { let j; print(j); j = i; }

//--
let i = 0; while (i < 3) { let j = i; i++; if (j === 1) { continue; } print(j); }

//--
let i = 0; while (true) { while (true) { if (i > 2) break; i++; } break; } print(i);

//--
let f = function() { for (let i = 0; i < 5; i++) { if (i === 3) return i; } }; print(f()); print(f() + f());

//--
let f = function() { while (true) { for (let k in {a: 1}) { return k; } } }; print(f(), f());

//--
let o = {n: 0}; let g = function() { o.n++; return o; }; g().n += 10; show(o);

//--
let a = [1,2]; let i = 0; a[i++] = 9; show(a, i);

//--
let a = [1,2]; let i = 0; show(a[i++], a[i++], a[i++]);

//--
show([1,2,3].length, "abc"[1], {a: 5}.a, [1,2][0]);

//--
let o = {"a": 1, 'b': 2}; show(o.a, o["b"]);

//--
let x = 5; { let x = x; show(x); }

//--
let x = 5; let f = function() { let y = x; let x = 3; return y; }; show(f());

//--
let a = 3; let b = a++ + a; show(b); show(a + a++); show(a = 1, a);

//--
show(1 + 1 === 2 ? "a" + "b" : "c", !(1 > 2) && 3);

//--
let o = {}; show(o.x === undefined, o.x === null, typeof o.x);

//--
let a = 1; a.b = 1;

//--
let a = null; a.b;

//--
show(undefined.x);

//--
show("x" + null);

//--
show(1 + 2 + "a");

//--
let s = ""; s += "a" + 1.5.toString(); show(s);

//--
print("a\0b", "c");

//--
print();

//--
print("");
