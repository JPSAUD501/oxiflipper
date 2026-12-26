// SPDX-License-Identifier: GPL-3.0-only
// The functions that every script has. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/builtins.golden, in the same order.

//--
let b = Uint8Array([1,2,3,4]).buffer; show(b.foo, b[0], b.length);
//> undefined undefined undefined
//> = undefined

//--
let b = Uint8Array([1,2,3,4]).buffer; b[0] = 1;
//> = 1

//--
let b = Uint8Array([1,2,3,4]).buffer; b.x = 1;
//> = 1

//--
let v = Uint16Array([1, 70000, -1, 2.9, "a", true, null, {}]); show(v, v.length, v.byteLength, v[1], v[2], v[8], v[-1], v[0.5], v["1"], v.foo);
//> view:buffer(01007011ffff02000000010000000000) 8 16 4464 65535 undefined undefined undefined 4464 undefined
//> = undefined

//--
let v = Int8Array([200, -200, 127]); show(v[0], v[1], v[2], v);

//--
let v = Int32Array([4294967295, 2147483648, -2147483649, 1.9, -1.9]); show(v[0], v[1], v[2], v[3], v[4]);

//--
let v = Int16Array([40000, 1]); show(v[0], v);

//--
let v = Uint8Array(3); v[1.9] = 1; show(v);
//> view:buffer(000000)
//> = undefined

//--
show(Uint8Array(0));

//--
show(Uint8Array(2.7));

//--
show(ArrayBuffer(0), ArrayBuffer(2.9));

//--
for (let k in Uint8Array([1,2])) print(k);
//> 0
//> 1
//> = undefined

//--
let v = Uint8Array([1]); show(v.slice, v.buffer.slice);
//> function foreign_ptr
//> = undefined

//--
(function() { print("iife"); })();

//--
(function(a) { print(a); }(5));

//--
({a: 1}).a;

//--
let o = {f: function() { return [function() { return "deep"; }]; }}; print(o.f()[0]());

//--
{ function g() { return 1; } } print(g());

//--
function f() { return 1 } function g() { return 2 } print(f() + g())

//--
"use strict"; print(1);

//--
print(1, );

//--
let o = {a: 1,}; show(o);

//--
let o = {,}; show(o);

//--
function f(a, b,) {} f();

//--
let x = 1;; print(x);;

//--
if (1) { print(1) } else { print(2) } print(3)

//--
if (1) { print(1) }; else { print(2) }

//--
if () {}

//--
let f = function { };

//--
let a = [1, 2;

//--
print(1

//--
{ print(1)

//--
}

//--
print(1); }

//--
)

//--
let let = 1;

//--
let 5 = 1;

//--
let x == 1;

//--
let a = 5; a.b.c = 1;
//> = unsupported object type
//> at s.js:1

//--
print(#);

//--
print(1) \ print(2)

//--
in

//--
let x = this; show(x); show(typeof this);

//--
let x = null; x();

//--
show("a" + "b" + "", "" + "", "x".length, "".length);

//--
console.log("a", 1); console.warn("b"); console.error("c", null); console.debug();

//--
console.log({});
//> [log] [object Object]
//> = undefined

//--
print([1]);
//> 1
//> = undefined

//--
show("abc".charCodeAt(-1), "abc".charCodeAt(3), "abc".charCodeAt(-9), "abc".at(-9));
//> nan nan nan undefined
//> = undefined

//--
show("abcabc".indexOf("c", -2), "abcabc".indexOf("", 2), "abc".indexOf("", 9), "abc".indexOf("abcd"), "".indexOf("a"), "".indexOf(""));

//--
show("abc".indexOf(5));
//> -1
//> = undefined

//--
show("abc".indexOf());
//> -1
//> = undefined

//--
show("abc".indexOf("a", "b"));
//> 0
//> = undefined

//--
show("abc".slice());
//> "abc"
//> = undefined

//--
show("abc".toUpperCase(1), "ÀÉ".toUpperCase(), "aZ[`{".toUpperCase(), "aZ[`{".toLowerCase());

//--
let f = "abc".slice; show(f(1));

//--
let f = function(a) { return a; }; let g = f.apply; g(null, [1]);

//--
show(Uint8Array([1, 2, 3]).buffer === Uint8Array([1]).buffer);

//--
let b = ArrayBuffer(8); let a = Uint32Array(b); let c = Uint8Array(b); a[0] = 0x01020304; a[1] = -2; show(c, a[1], Int32Array(b)[1], Uint16Array(b)[0]);

//--
let b = ArrayBuffer(4); show(b.slice(1, 3), b.slice(0, 2).byteLength);

//--
let f = function() { return 5; }; show(f.apply(null, []), f.apply(), f.apply(null, null)); f.apply(null, []);

//--
let f = function() { return; }; f.apply(null, []);

//--
let f = function() { }; let g = function() { f.apply(null, []); }; show(g()); g();

//--
show("abcabc".indexOf("a", -1), "abcabc".indexOf("a", -100), "abcabc".indexOf("c", 2.9), "abcabc".indexOf("b", 100));

//--
print((5).toString(0), (5).toString(-1), (5).toString(37), (5).toString(null));
//> = bad argument
//> at s.js:1

//--
print(parseInt("12"), parseInt("-12"), parseInt("+12"), parseInt(" 12"), parseInt("12abc"), parseInt("abc"), parseInt(""), parseInt("0x1f"), parseInt("1f", 16), parseInt("0x1f", 16));
//> 12 -12 12 12 12 NaN NaN 31 31 31
//> = undefined

//--
print(parseInt("101", 2), parseInt("0b101", 2), parseInt("777", 8), parseInt("0777", 8), parseInt("zz", 36), parseInt("12", 1), parseInt("9", 8), parseInt("19", 8));
//> 5 0 511 511 1295 NaN NaN 1
//> = undefined

//--
print(parseInt("2147483647"), parseInt("2147483648"), parseInt("-2147483648"), parseInt("-2147483649"), parseInt("99999999999"));
//> 2147483647 2147483648 -2147483648 -2147483649 99999999999
//> = undefined

//--
print(parseInt("1.9"), parseInt("1e3"), parseInt("--1"), parseInt("- 1"), parseInt("0b11"), parseInt("0o17"), parseInt("0x"), parseInt("-0x10", 16));
//> 1 1 NaN NaN 0 0 NaN -16
//> = undefined

//--
print(parseInt("0b1", 16), parseInt("0x10", 8), parseInt("0b12", 10), parseInt("\n\t 7"), parseInt("7 "), parseInt("007"));
//> 177 0 0 7 7 7
//> = undefined

//--
print(parseInt("12", 0), parseInt("0x12", 0), parseInt("012", 0), parseInt("0b11", 0));
//> 12 18 12 0
//> = undefined

//--
print(parseInt("5", 10, 3));

//--
let a = [1, 2]; a["01"] = 5; show(a["01"], a[1], a.length);

//--
let a = [1, 2, 3]; show(a.splice(0, 2, 9, 8, 7), a); show(a.splice(-2, 1, "x"), a);

//--
let o = {length: 3}; show(o.length); let p = {}; p.length = 2; show(p);

//--
let o = {toString: 5, push: 6}; show(o.toString, o.push, o);
//> 5 6 {"toString": 5, "push": 6}
//> = undefined

//--
let o = Object.create({a: 1}); show(o); o.a = 2; show(o, o.__p);
//> {}
//> {"a": 2} undefined
//> = undefined

//--
let o = Object.create({f: function() { this.n = 1; }}); o.f(); show(o.n, o.__p.n);
//> = type error
//> at s.js:1

//--
let a = {}; let b = Object.create(a); let c = Object.create(b); a.x = 1; show(c.x); b.x = 2; show(c.x); show(c.__p === b);
//> 1
//> 2
//> false
//> = undefined

//--
let o = {}; Object.defineProperty(o, "__esModule", {value: true}); show(o.a);

//--
show(Object.create({a: 1}, 5).a);

//--
let v = Uint32Array(2); v[0] = 4294967295; v[1] = 1.5; show(v[0], v[1], v);

//--
let v = Int8Array(2); v[0] = 127; v[1] = 128; show(v[0], v[1]);

//--
let v = Uint8Array(2); show(v[2], v[100]);

//--
show(Uint8Array([1.9, -1.9, 256, 1e10]));

//--
show(Int32Array([1e10, -1e10, 3e9])[0], Uint32Array([1e10])[0]);

//--
let s = ""; for (let i = 0; i < 300; i++) { s += chr(65 + i % 26); } show(s.length, s.slice(290), s.indexOf("XYZ"));

//--
show(gc(true), gc(false), gc(), gc(5), gc("a"), gc(null), gc({}));

//--
show(chr(65, 66), isNaN(1, 2), isNaN({}), isNaN(undefined), isNaN(null));
//> "A" false true true false
//> = undefined

//--
show(Object.defineProperty());
//> = thrown: TypeError: it is not an object
//> at objects.js:15
//> at objects.js:17
//> at objects.js:126
//> at s.js:1

//--
let o = {}; Object.defineProperty(o, "a", {enumerable: true}); show(o.a);

//--
show("abc".indexOf("c", -1), "abc".indexOf("c", 3), "abc".indexOf("", -1), "abc".indexOf("", 3), "aaa".indexOf("a", 1.9));

//--
show(load("three.js") + 1);

//--
let s = {}; let v = load("mod.js", s); show(typeof v, s);

//--
load("this.js");

//--
let o = {x: 1}; load("this.js", o);

//--
let a = [1]; a[true] = 2; a[null] = 3; show(a, a.length, a["true"], a[null]);

//--
print("%d %s", 5);

//--
let print2 = print; print2("x"); let o = {p: print}; o.p("y");

//--
let show2 = show; show = 1; show2(show);

//--
let Object = 1; show(Object);
