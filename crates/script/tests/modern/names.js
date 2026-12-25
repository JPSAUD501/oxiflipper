// SPDX-License-Identifier: GPL-3.0-only
// Names, functions and what a function keeps. tools/script-judges says how the answers are recorded.

//-- a function keeps the names around it
function counter() { let count = 0; return () => ++count; }
const a = counter(), b = counter();
a(); a(); print(a(), b());

//-- two functions share one name
function pair() { let n = 1; return [() => n, value => { n = value; }]; }
const [read, write] = pair();
write(7); print(read());

//-- each turn of a loop has its own name
const list = [];
for (let i = 0; i < 3; i++) list.push(() => i);
print(list.map(get => get()).join());

//-- a turn of a loop starts with the value that the one before left
const list = [];
for (let i = 0; i < 6; i++) { list.push(() => i); i++; }
print(list.map(get => get()).join());

//-- var in a loop is one name
var list = [];
for (var i = 0; i < 3; i++) list.push(() => i);
print(list.map(get => get()).join(), i);

//-- a name is taken from where the function is written
let x = "outside";
function show() { return x; }
function call() { let x = "inside"; return show() + x; }
print(call());

//-- a block hides a name
let x = 1;
{ let x = 2; { let x = 3; print(x); } print(x); }
print(x);

//-- a function is there before its line
print(later());
function later() { return "here"; }

//-- a function in a block is there from its start
{ print(inner()); function inner() { return "block"; } }
print(typeof inner);

//-- var is there without its value
print(typeof late, late);
var late = 5;
print(late);

//-- var leaves a block
function f() { if (true) { var x = 1; } return x; }
print(f());

//-- let before its line
try { print(early); } catch (error) { print(error.name); }
let early = 1;

//-- let before its line, in a function that was called too soon
function read() { return early; }
try { read(); } catch (error) { print(error.name); }
let early = 1;
print(read());

//-- typeof of a name before its line
try { typeof early; } catch (error) { print(error.name); }
print(typeof nowhere);
let early;

//-- const does not change
const fixed = 1;
try { fixed = 2; } catch (error) { print(error.name); }
print(fixed);

//-- a const object can change inside
const box = { a: 1 };
box.a = 2; box.b = 3;
print(box.a + box.b);

//-- the same let twice
let a = 1;
let a = 2;

//-- let and var with one name
let a = 1;
{ var a = 2; }
//> as Node

//-- a parameter and a let with one name
function f(a) { let a = 1; }

//-- two parameters with one name
function f(a, a) { return a; }

//-- a name that nobody declared
unknown = 1;

//-- arrows
const add = (a, b) => a + b, twice = a => a * 2, none = () => {}, object = () => ({ a: 1 });
print(add(1, 2), twice(4), none(), object().a);

//-- an arrow has the this around it
const thing = { n: 5, get() { return () => this.n; } };
print(thing.get()());

//-- an arrow has the arguments around it
function f() { return (() => arguments.length + arguments[1])(9); }
print(f(1, 2, 3));

//-- a function without an object has no this
function f() { return this; }
print(f());

//-- default values
function f(a, b = a + 1, c = b * 2) { return [a, b, c].join(); }
print(f(1), f(1, 5), f(1, undefined, 3), f(1, null));

//-- a default value sees the parameters before it, and no name of the body
let x = "outside";
function f(a, get = () => a, y = x) { var x = "inside"; a = 2; return get() + y + x; }
print(f(1));
//> as Node

//-- a default value that is a function sees its own parameters
function f(a, g = () => a) { a = 5; return g(); }
print(f(1));
//> as Node

//-- a default value before its parameter
function f(a = b, b = 1) { return a; }
try { f(); } catch (error) { print(error.name); }
print(f(3));

//-- a default value is worked out for each call
let calls = 0;
function f(n = ++calls) { return n; }
f(); f(9); print(f());

//-- the rest of the arguments
function f(a, ...rest) { return rest.length + ":" + rest.join("-"); }
print(f(1), f(1, 2), f(1, 2, 3, 4));

//-- arguments are apart from the parameters
function f(a) { a = 9; arguments[0]++; return a + "," + arguments[0] + "," + arguments.length; }
print(f(1, 2));

//-- the length and the name of a function
const arrow = (a, b) => a, made = { method(a) {} };
function f(a, b = 1, c) {}
print(arrow.length, arrow.name, made.method.name, f.length, f.name, (() => {}).name === "");

//-- a function expression has its own name inside
const outer = function inner(n) { return n ? n * inner(n - 1) : 1; };
print(outer(5), typeof inner);

//-- a function calls itself deeply
function sum(n) { return n === 0 ? 0 : n + sum(n - 1); }
print(sum(200));

//-- functions that call each other
function even(n) { return n === 0 || odd(n - 1); }
function odd(n) { return n !== 0 && even(n - 1); }
print(even(10), odd(7), even(3));

//-- a function that is called where it stands
print((function (a) { return a + 1; })(1), (() => 5)(), (a => a * 2)(3));

//-- three functions deep
const f = a => b => c => a + b + c;
print(f(1)(2)(3));

//-- a closure in a parameter and one in the body
function f(a, read = () => a, write = v => { a = v; }) { let b = a; write(b + 1); return () => [read(), a, b].join(); }
print(f(1)());
//> as Node

//-- a name of a catch
let error = "outside";
try { throw "inside"; } catch (error) { print(error); error = 1; }
print(error);

//-- semicolons that are not written
let a = 1
let b = a
++b
print(a, b)
const f = () => {
  return
  1
}
print(f())

//-- a line that goes on
let a = 1
  + 2
let b = [1, 2, 3]
  .map(x => x * a)
  .join()
print(a, b)

//-- a semicolon after do
let n = 0
do n++; while (n < 3) print(n)

//-- comma
let a = (1, 2, 3), i, j;
for (i = 0, j = 10; i < j; i++, j--);
print(a, i, j);

//-- names with other letters
const ação = 1, $ = 2, _a1 = 3, größe = 4;
print(ação + $ + _a1 + größe);

//-- words that are names in some places
let of = 1, get = 2, set = 3, async = 4, from = 5, as = 6, type = 7;
print(of + get + set + async + from + as + type, { if: 1, class: 2 }.class);

//-- void and delete
let o = { a: 1, b: 2 };
print(void 1, delete o.a, "a" in o, delete o.nothing, o.b);
