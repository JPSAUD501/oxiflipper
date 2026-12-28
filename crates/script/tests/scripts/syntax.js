// SPDX-License-Identifier: GPL-3.0-only
// How a script is written, and what is no script. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/syntax.golden, in the same order.

//--
let a = 5, b, c = 7; print(a, b, c);

//--
print(1)
print(2)

//--
let a = 1;
a = 2
a = 3
print(a)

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
//> a
//> b
//> b
//> = undefined

//--
for (k in {a: 1, b: 2}) print(k); print(k);

//--
for (let k in "abc") print(k);
//> 0
//> 1
//> 2
//> = undefined

//--
for (let k in [7,8]) print(k); print(k);
//> 0
//> 1
//> = [k] is not defined
//> at s.js:1

//--
let f = function(a, b) { print(a, b); return a + b; }; print(f(1, 2)); print(f(1, 2, 3)); f(1);
//> 1 2
//> 3
//> 1 2
//> 3
//> 1 undefined
//> = nan

//--
let f = function rec(n) { return n ? n * rec(n - 1) : 1; }; print(f(5));

//--
function fact(n) { return n ? n * fact(n - 1) : 1; } print(fact(5));

//--
let o = {f: function() { return this; }}; show(o.f() === o); let g = o.f; show(g()); show(this);

//--
print(typeof zork.y);

//--
show(1 && 2, 0 && 2, 0 || 3, "" || "x", null || undefined, !0, !!"a", !{}, 1 ? 2 : 3, 0 ? 2 : 0 ? 4 : 5);

//--
show(1 + 2 * 3 - 4 / 2 % 3, (1 + 2) * 3, 2 + 3 << 1, 1 | 2 ^ 3 & 4, 1 < 2 === true, -2 * -3, - -3, +5, +"5", !1 + 1);
//> 5 9 10 3 true 6 3 5 5 1
//> = undefined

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
function f() { let z = 5; let g = function() { return z; }; return g(); } print(f());

//--
/* c */ print(1); // x
/* a
b */ print(2); zork;

//--
let of = 1; let get = 2; let $a_1 = 3; print(of, get, $a_1);

//--
let o = {a: 1, a: 2}; show(o);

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
//> = calling non-callable
//> at s.js:1

//--
let s = "abc"; s.x = 1; show(s);

//--
let f = function(){}; f.x = 1; show(f.x);
//> 1
//> = undefined

//--
let n = 5; show(n.x);
//> undefined
//> = undefined

//--
show(true.x);
//> undefined
//> = undefined

//--
show(~"5", -"5", "5"*2, "5"-1, "5"&1, "5"%2, 1<<"1", !"5");
//> -6 -5 10 4 1 1 2 false
//> = undefined

//--
let a = "x"; show(a & 1);
//> 0
//> = undefined

//--
show(1 & undefined);
//> 0
//> = undefined

//--
show(null * 2, true + 1);
//> 0 2
//> = undefined

//--
let b = ArrayBuffer(3); show(b.byteLength, b.foo);
//> 3 undefined
//> = undefined

//--
let b = Uint8Array([1,2,3]); show(b.length, b.buffer, b.byteLength); show(b.foo);
//> 3 buffer(010203) 3
//> undefined
//> = undefined

//--
let f = function(){}; show(f.foo);
//> undefined
//> = undefined

//--
let f = function(){}; f.foo = 1;
//> = 1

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
//> = type error
//> at s.js:5
//> at s.js:8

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
//> "function" "undefined" "function" "function" "object"
//> = undefined

//--
let a = 1; a = 2, 3;

//--
show("Aé");

//--
show("\x00\xff\xAB");

//--
print(function() {});
//> function () { [code] }
//> = undefined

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
show("ÿ", "Ā", "ሴ");

//--
let a = 1, b = 2, c; c = a + b; show(a, b, c);

//--
let a = 1
, b = 2; show(a, b);

//--
show(1 & 3 === 3, 5 > 3 === true, 1 + 1 === 2 && 3 > 2, !1 + 1);
//> 1 true true 1
//> = undefined
