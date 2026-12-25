// SPDX-License-Identifier: GPL-3.0-only
// A little of everything. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/basics.golden, in the same order.

//--
let x = 1; let x = 2;

//--
x = 5; print(x);

//--
x += 5;

//--
print(y);

//--
function f() { return x; } { let x = 7; print(f()); }

//--
function f() { return x; } function g() { let x = 9; return f(); } print(g());

//--
let o = {a: 1, "b c": 2, 'd': 3, e: function() { return this.a; }, 5: 6};

//--
let a = [1,2,3,]; show(a, a["1"], a[1.5], a[-1], a[9]);

//--
let p = {x: 1}; let c = Object.create(p); c.y = 2; show(c); print(c.x); for (let k in c) print(k); p.x = 5; print(c.x); c.x = 9; print(p.x); show(c.__p);

//--
print("a" + 1);

//--
print(1 + "a");

//--
print(1 == 1);

//--
print(1 != 1);

//--
let u; print(u.x);

//--
let u; u.x = 1;

//--
let s = "hello"; print(s.length, s[0], s[9], s.at(0), s.at(-1), s.charCodeAt(1), s.indexOf("l"), s.indexOf("l", 3), s.indexOf("z"), s.slice(1), s.slice(1,3), s.slice(-2), s.toUpperCase());

//--
show("hello".slice(3,1), "hello".slice(10), "hello".slice(-10, 2), "hello".at(10), "hello"[1.5], "hello"["x"], "hello".foo, "hello"[-1]);

//--
break;

//--
continue;

//--
return 5;

//--
print(1);
return 5; print(2);

//--
let x = {a: {b: 1}};
function f() {
  return x.c.d;
}
function g() {
  f();
}
g();

//--
let x = ;

//--
let abc = 5 +* 7 blah blah blah;

//--
die("oops");

//--
5;

//--
"abc"; let x = 1;

//--
if (1) { 5 } else { 6 }

//--
function f() {}
