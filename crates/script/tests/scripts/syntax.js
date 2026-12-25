// SPDX-License-Identifier: GPL-3.0-only
// How a script is written, and what is no script. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/syntax.golden, in the same order.

//--
let a = 5, b, c = 7; print(a, b, c);

//--
let a = 1 b = 2; print(a, b);

//--
print(1)
print(2)

//--
let a = 1;
a = 2
a = 3
print(a)

//--
if (1) print(1) else print(2)

//--
let i = 0; while (i < 3) { print(i); i++; }

//--
let i = 0; while (i < 3) i++; print(i);

//--
for (let i = 0; i < 3; i++) print(i); print(i);

//--
for (let i = 0; i < 3; i++) { if (i === 1) continue; print(i); }

//--
let i; for (i = 0; i < 3; i++) print(i);

//--
let k; for (k in {a: 1, b: 2}) print(k); print(k);

//--
for (k in {a: 1, b: 2}) print(k); print(k);

//--
for (let k in "abc") print(k);

//--
for (let k in [7,8]) print(k); print(k);

//--
let f = function(a, b) { print(a, b); return a + b; }; print(f(1, 2)); print(f(1, 2, 3)); f(1);

//--
let f = function rec(n) { return n ? n * rec(n - 1) : 1; }; print(f(5));

//--
function fact(n) { return n ? n * fact(n - 1) : 1; } print(fact(5));

//--
let f = function() { }; show(f()); let g = function() { return }; show(g()); let h = function() { 5; }; show(h()); let i = function() { return
5; }; show(i());

//--
print(f(2)); function f(x) { return x * 2; }

//--
let o = {f: function() { return this; }}; show(o.f() === o); let g = o.f; show(g()); show(this);

//--
print(typeof 1, typeof "a", typeof true, typeof null, typeof undefined, typeof {}, typeof [], typeof print, typeof function(){}, typeof ArrayBuffer(4), typeof Uint8Array(4), typeof zork);

//--
print(typeof zork.y);

//--
show(1 && 2, 0 && 2, 0 || 3, "" || "x", null || undefined, !0, !!"a", !{}, 1 ? 2 : 3, 0 ? 2 : 0 ? 4 : 5);

//--
show(1 + 2 * 3 - 4 / 2 % 3, (1 + 2) * 3, 2 + 3 << 1, 1 | 2 ^ 3 & 4, 1 < 2 === true, -2 * -3, - -3, +5, +"5", !1 + 1);

//--
show(1, 2), 3;

//--
show('it"s', "it's");

//--
show(0X1F);

//--
let a = 1; { let a = 2; print(a); a = 3; } print(a);

//--
let a = 1; { a = 3; } print(a);

//--
let a = 1; function f(a) { a = 9; print(a); } f(2); print(a);

//--
let a = 1; function f() { a = 9; let b = 1; } f(); print(a); print(b);

//--
function f() { let z = 5; function g() { return z; } return g; } let g = f(); print(g());

//--
function f() { let z = 5; let g = function() { return z; }; return g(); } print(f());

//--
/* c */ print(1); // x
/* a
b */ print(2); zork;

//--
print(1); /* never closed

//--
let class = 1;

//--
let of = 1; let get = 2; let $a_1 = 3; print(of, get, $a_1);

//--
let undefined = 1;

//--
let o = {a: 1, a: 2}; show(o);

//--
let o = {a, b: 1};

//--
let o = {}; o.a.b = 1;

//--
let o = {}; show(o.a.b);

//--
let o = {}; o.foo();

//--
let o = {}; zork();

//--
let o = {f: 5}; o.f(1, 2);

//--
let s = "abc"; s.foo();

//--
let s = "abc"; s.x = 1; show(s);

//--
let f = function(){}; f.x = 1; show(f.x);

//--
let n = 5; show(n.x);

//--
show(true.x);

//--
show(~"5", -"5", "5"*2, "5"-1, "5"&1, "5"%2, 1<<"1", !"5");

//--
let a = "x"; show(a & 1);

//--
show(1 & undefined);

//--
show(null * 2, true + 1);

//--
let b = ArrayBuffer(3); show(b.byteLength, b.foo);

//--
let b = Uint8Array([1,2,3]); show(b.length, b.buffer, b.byteLength); show(b.foo);

//--
let f = function(){}; show(f.foo);

//--
let f = function(){}; f.foo = 1;

//--
let a = 1; let b = 2; a = b = 3; show(a,b);

//--
let f = function() {
  let x = 1;
  return x
    .foo
    .bar;
};
f(1,
 2);

//--
let f = function(a) {
  return a.b.c;
};
let z = f(
  {},
  2
);

//--
let g = function() { q; };
let f = function(a) {
  g(
   1
   );
};
if (true) {

 f();
}

//--
print(this); show(this);

//--
show(typeof Object, typeof this, typeof print, typeof chr, typeof console);

//--
let a = 1; a = 2, 3;

//--
show("\b\t\n\v\f\r\\\"\'\/");

//--
show("\a\d\q\0\1");

//--
show("Aé");

//--
show("\x00\xff\xAB");

//--
show('a\
b');

//--
print(function() {});

//--
let a = [1, 2, 3]; for (let x of a) print(x);

//--
let f = function(a = 1) { };

//--
let f = function(...a) { };

//--
print(...[1]);

//--
let o = {get a() { return 1; }};

//--
let o = {f() { return 1; }};

//--
let a = 1; let o = {a};

//--
let a = 1; a ||= 2;

//--
let a = {}; a.b.c.d = 1;

//--
// a comment without an end of line

//--
/**/ show(1); /***/ show(2); /* * / */ show(3);

//--
show(1)// comment

//--
show(1..toString());

//--
show("a\\b", "\.", "\-", "\_", "\ ", "\(", "\0", "\8");

//--
show("ÿ", "Ā", "ሴ");

//--
show("a\
b\
c".length);

//--
let a = 1, b = 2, c; c = a + b; show(a, b, c);

//--
let a = 1
, b = 2; show(a, b);

//--
show(1 & 3 === 3, 5 > 3 === true, 1 + 1 === 2 && 3 > 2, !1 + 1);

//--
let é = 1;

//--
show(5.5e1, 5E-1, 1e+2, 00, 1.0);

//--
const a = 1; a = 2; show(a);

//--
{ var a = 1; show(a); } show(a);

//--
function* f() { }

//--
async function* f() { }

//--
for await (let x of []) { }

//--
await 5;

//--
using a = 5;

//--
export * as a from "b";

//--
import("a");

//--
show(import.meta);

//--
@a class B { }
