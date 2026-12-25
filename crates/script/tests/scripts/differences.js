// SPDX-License-Identifier: GPL-3.0-only
// Where we do something else than mJS on purpose, with what we do. What mJS did with them is in
// crates/golden/recorded/script/differences.golden, in the same order.

//-- The value of an assignment with an operation is the new value, and not the old one.
let a = 5; show(a += 2, a); let o = {x: 1}; show(o.x += 5, o["x"] -= 1); let b = 1; let c = 1; b += c += 1; show(b, c);
//> 7 7
//> 6 5
//> 3 2
//> = undefined

//-- It adds to the value from before the other side is worked out.
let a = 1; let f = function() { a = 10; return 1; }; a += f(); show(a);
//> 2
//> = undefined

//-- Whatever can be read with brackets can be changed in place.
let a = [1]; a[0]++; ++a[0]; a[0] += 5; show(a); let o = {n: 1}; o["n"]++; show(o); let v = Uint8Array(3); v[1]--; show(v);
//> [8]
//> {"n": 2}
//> view:buffer(00ff00)
//> = undefined

//-- Texts have an order.
show("a" < "b", "b" < "a", "a" < "ab", "b" > "a", "b" >= "a", "a" <= "a", "Z" < "a");
//> true false true true true true true
//> = undefined

//-- There is one zero.
show(0 * -1 === 0, 0 === -0, -0, -5 % 5);
//> true true 0 0
//> = undefined

//-- A number too large for any other one is infinite, and larger than all of them.
let i = 1.7976931348623157e308 * 10; print(i, -i, i.toString()); show(i === i, i > 5, 1e400, 1e308 * 10 / 10);
//> inf -inf inf
//> true true inf inf
//> = undefined

//-- A number that 32 bits do not hold has its own text.
print((4294967296).toString(), (1e21).toString(), (2.5e10).toString(), (1e-10).toString(), (1e300).toString());
//> 4294967296 1e+21 25000000000 1e-10 1e+300
//> = undefined

//-- `toString` gives 15 digits of a number, and all of them are right.
print((1234567.5).toString(), (1 / 3).toString(), (0.1 + 0.2).toString(), (-123456789.125).toString(), (1.5e-7).toString());
//> 1234567.5 0.333333333333333 0.3 -123456789.125 1.5e-07
//> = undefined

//-- A number that 64 bits do not hold has a text with a power of ten.
print(1e19, 1e300, -1e19);
//> 1.000000e+19 1.000000e+300 -1.000000e+19
//> = undefined

//-- `print` writes a large number with a fraction whole.
print(4294967296.5, -1234567890.25);
//> 4294967296.500000 -1234567890.250000
//> = undefined

//-- A number that 64 bits do not hold can be added to.
show(1e21 + 1, 1e21 - 1e20);
//> 1e+21 9e+20
//> = undefined

//-- Such a number is a key like any other one.
let o = {}; o[1e21] = 1; show(o, o[1e21], o[2e21]);
//> {"1.000000e+21": 1} 1 undefined
//> = undefined

//-- `true` and `"true"` are the same key.
let o = {}; o[true] = 1; o["true"] = 2; show(o, o.true);
//> {"true": 2} 2
//> = undefined

//-- What has no text is no key.
let o = {}; o[print] = 1;
//> = conversion from object to string is not supported
//> at s.js:1

//-- A number can start with its point.
show(.5, .25e1);
//> 0.5 2.5
//> = undefined

//-- A number in hex can have more than 32 bits.
show(0xFFFFFFFFFF);
//> 1099511627775
//> = undefined

//-- What is left of a division is right for large numbers too.
show(1e20 % 7);
//> 0
//> = undefined

//-- An operation with bits takes what is no number for 0.
show(NaN | 0, NaN & 5, NaN ^ 6);
//> 0 0 6
//> = undefined

//-- A shift takes the last 32 bits of a number.
show(4294967300 >>> 1, -4294967292 >>> 1);
//> 2 2
//> = undefined

//-- A letter by its number takes as many bytes as UTF-8 needs.
show("\u00e9\u20ac\ud83d\ude00");
//> "\xc3\xa9\xe2\x82\xac\xf0\x9f\x98\x80"
//> = undefined

//-- `~` wants a number, like every other operation.
show(~"5");
//> = implicit type conversion is prohibited
//> at s.js:1

//-- A line that ends is enough to end a statement.
let a = 1
let b = 2
let f = function(x) { return x }
print(a, b, f(3))
//> 1 2 3
//> = undefined

//-- So is a bracket that closes a block.
{ let q = 1 } if (1) { print(2) } function g() { return 5 } print(g());
//> 2
//> 5
//> = undefined

//-- `else` can come after a statement without a block.
if (1) print(1); else print(2);
if (0) print(1); else if (1) print(3); else print(2);
//> 1
//> 3
//> = undefined

//-- Any part of a `for` can be missing.
let i = 0; for (;;) { if (i++ > 2) break; } show(i);
for (let j = 0; ; j++) { if (j > 1) break; show(j); }
//> 4
//> 0
//> 1
//> = undefined

//-- The names of a `for` can be made with `var` and `const`.
for (var i = 0; i < 2; i++) show(i); for (const k in {a: 1}) show(k);
//> 0
//> 1
//> "a"
//> = undefined

//-- A comma does one thing after the other.
for (let i = 0, j = 5; i < j; i++, j--) show(i, j); show((1, 2, 3));
//> 0 5
//> 1 4
//> 2 3
//> 3
//> = undefined

//-- A word of the language can be the name of a field.
let o = {if: 1, new: 2}; o.for = 3; show(o, o.if);
//> {"for": 3, "new": 2, "if": 1} 1
//> = undefined

//-- `void` gives nothing.
let x = void 5; show(x);
//> undefined
//> = undefined

//-- A word that is not implemented is named wherever it stands.
let ok = 1;
let x = new Foo();
//> = [new] is not implemented
//> at s.js:2

//-- So are `finally`, `debugger` and `default`.
debugger;
//> = [debugger] is not implemented
//> at s.js:1

//-- A text has to end.
"abc
//> = parse error: ["abc
//> ]
//> at s.js:1

//-- The number of a letter has all its digits.
show("\x4g");
//> = parse error: ["\x4g");
//> ]
//> at s.js:1

//-- A backslash before `c` changes nothing.
show("\cA", "\cz", "\cC");
//> "cA" "cz" "cC"
//> = undefined

//-- A number ends where it ends.
show(0b11);
//> = parse error: [b11);
//> ]
//> at s.js:1

//-- Two arguments have a comma between them.
function f(a a) { } f();
//> = parse error: [a) { } f()]
//> at s.js:1

//-- A function without a name is no statement.
function () { }
//> = parse error: [() { }
//> ]
//> at s.js:1

//-- Only what has a place can be assigned to.
5 = 6;
//> = parse error: [= 6;
//> ]
//> at s.js:1

//-- The name of a function inside of an expression is not a name outside of it.
let f = function rec(n) { return n; }; show(f(1)); show(rec);
//> 1
//> = [rec] is not defined
//> at s.js:1

//-- `apply` works for every function.
show("abc".slice.apply("hello", [1, 3]));
//> "el"
//> = undefined

//-- `apply` gives nothing when the function gives nothing.
let f = function() { }; show(f.apply(null, []));
//> undefined
//> = undefined

//-- An object does not have the `apply` of a function.
show(({}).apply);
//> undefined
//> = undefined

//-- An argument that is `undefined` can be left out as well.
show(parseInt("5", undefined), (5).toString(undefined));
//> 5 "5"
//> = undefined

//-- An error says what is wrong with an argument.
parseInt(5);
//> = argument should be a string, number given
//> at s.js:1

//-- A call through `apply` is one line of the way to an error, and not two.
let f = function() { zork; };
f.apply(null, []);
//> = [zork] is not defined
//> at s.js:1
//> at s.js:2

//-- A part of an `ArrayBuffer` can go up to its last byte, and be counted from its end.
let b = Uint8Array([1, 2, 3, 4]).buffer; show(b.slice(0, 4), b.slice(1), b.slice(-2), b.slice(1, -1), b.slice(3, 1));
//> buffer(01020304) buffer(020304) buffer(0304) buffer(0203) buffer()
//> = undefined

//-- A typed array can be made from an empty list.
show(Uint8Array([]));
//> view:buffer()
//> = undefined

//-- An element of a typed array can be named by a text.
let v = Uint8Array(3); v["1"] = 7; show(v["1"], v);
//> 7 view:buffer(000700)
//> = undefined

//-- Nothing is before the first element of a typed array.
let v = Uint8Array([1, 2]); show(v[-1]);
//> undefined
//> = undefined

//-- Writing there is an error.
let v = Uint8Array([1, 2]); v[-1] = 5;
//> = unsupported object type
//> at s.js:1

//-- A size below zero is an error, and does not stop the device.
Uint8Array(-1);
//> = bad argument
//> at s.js:1

//-- A block that does not hold a whole number of elements is a bad argument.
let b = ArrayBuffer(3); show(Uint8Array(b)); Uint16Array(b);
//> view:buffer(000000)
//> = bad argument
//> at s.js:1

//-- A buffer is something, and so it is true.
if (ArrayBuffer(1)) show(1); if (Uint8Array(1)) show(2); show(!ArrayBuffer(1));
//> 1
//> 2
//> false
//> = undefined

//-- What has no text is written as what it is.
print(ArrayBuffer(3), Uint8Array(3), print);
//> array_buf data_view foreign_ptr
//> = undefined

//-- A text is written to its end, also after a byte that is 0.
print("a\x00b");
//> a b
//> = undefined

//-- A list can be made shorter and longer.
let a = [1, 2, 3]; a.length = 1; show(a, a.length); a.length = 3; show(a);
//> [1] 1
//> [1, undefined, undefined]
//> = undefined

//-- `Object.defineProperty` gives the field its value.
let o = {}; show(Object.defineProperty(o, "a", {value: 1})); show(o);
//> {"a": 1}
//> {"a": 1}
//> = undefined

//-- It gives back the object without a value too.
let o = {}; show(Object.defineProperty(o, "a", {get: function() { return 1; }}), o.a);
//> {} undefined
//> = undefined

//-- A field of the parent can be counted up. The object gets its own.
let a = Object.create({n: 1}); a.n++; show(a.n, a.__p.n); a.n += 5; show(a.n, a.__p.n);
//> 2 1
//> 7 1
//> = undefined

//-- A field can be counted up before it is read, in the middle of an expression too.
let o = {n: 1}; show(o.n++, ++o.n, --o.n, o);
//> 1 3 2 {"n": 2}
//> = undefined

//-- A file gives its value each time that it is loaded.
show(load("three.js"), load("three.js"));
//> 3 3
//> = undefined

//-- The names of a file that a function loads are there for everyone.
let f = function() { load("three.js"); show(three); }; f(); show(three);
//> 3
//> 3
//> = undefined

//-- What is wrong in a file is said with the line of that file.
load("bad.js");
//> = failed to exec file "bad.js": parse error: [;
//> ]
//> at bad.js:2
//> at s.js:1

//-- Each call is one line of the way to an error in a file.
let f = function() { load("fails.js"); }; f();
//> = failed to exec file "fails.js": type error
//> at fails.js:2
//> at s.js:1
//> at s.js:1

//-- A file has no `return`.
load("ret.js");
//> in
//> = failed to exec file "ret.js": cannot return
//> at ret.js:1
//> at s.js:1

//-- A function cannot end the loop of the one that called it.
let f = function() { break; }; while (true) { f(); }
//> = misplaced 'break'
//> at s.js:1
//> at s.js:1

//-- A script that calls itself without an end runs out of memory.
let f = function(n) { return f(n + 1) + 1; }; f(0);
//> = out of memory
//> at s.js:1
//> at s.js:1
//> at s.js:1
//> at s.js:1
//> at s.js:1
//> at s.js:1
//> at s.js:1
//> at s.js:1
//> at ...

//-- A script that ends with a `for ... in` has no value.
for (let k in {a: 1}) { k; }
//> = undefined

//-- The fields that a list has by name come before its elements, whenever they were added.
let a = [5, 6]; a.x = 1; a[4] = 2; for (let k in a) show(k, a[k]);
//> "x" 1
//> "4" 2
//> "1" 6
//> "0" 5
//> = undefined

//-- The elements of a list are walked over from the last to the first one, also after `splice`.
let a = [1, 2, 3]; a.splice(1, 0, 7, 8); for (let k in a) show(k, a[k]);
//> "4" 3
//> "3" 2
//> "2" 8
//> "1" 7
//> "0" 1
//> = undefined

//-- A list keeps its length when only its last elements are taken out, also when nothing is left in it.
let a = []; a[4] = 1; a.splice(4, 1); show(a);
//> [undefined, undefined, undefined, undefined]
//> = undefined

//-- The parent comes after the other fields.
let o = {a: 1}; o.__p = {b: 2}; show(o);
//> {"a": 1, "__p": {"b": 2}}
//> = undefined

//-- The functions that the device gives take no memory of the script, and are not among its fields.
let global_names = 0; for (let k in Object) { global_names++; } show(global_names, typeof Object.create);
//> 0 "foreign_ptr"
//> = undefined

//-- A list takes memory for every element up to its last one.
let a = []; a[1e6] = 1;
//> = out of memory
//> at s.js:1

//-- An error in the head of a `for` is in the line where it is.
for (let i = 0;
  i < zork;
  i++) { }
//> = [zork] is not defined
//> at s.js:2

//-- A text is found also when memory is cleaned up in the middle of the search.
let wrong = 0; for (let i = 0; i < 1000; i++) { if (("0" + "Flipper").indexOf("Flipper") !== 1) { wrong++; } } show(wrong);
//> 0
//> = undefined

//-- A script calls no function of the firmware by its name.
let vibrate = true;
let vibro_on = ffi("void furi_hal_vibro_on(bool)");
vibro_on(vibrate);
//> = [ffi] reaches into the firmware, which a script cannot do here
//> at s.js:2

//-- Nor does it get the address of anything in memory.
let b = ArrayBuffer(4);
b.getPtr();
//> = [getPtr] reaches into the firmware, which a script cannot do here
//> at s.js:2

//-- `case` is named with its line.
case 1: show(1);
//> = [case] is not implemented
//> at s.js:1

//-- `default` is named with its line.
default: show(1);
//> = [default] is not implemented
//> at s.js:1

//-- `delete` is named with its line.
delete show.a;
//> = [delete] is not implemented
//> at s.js:1

//-- `do` is named with its line.
do { } while (false);
//> = [do] is not implemented
//> at s.js:1

//-- `instanceof` is named with its line.
instanceof
//> = [instanceof] is not implemented
//> at s.js:1

//-- `new` is named with its line.
new Foo();
//> = [new] is not implemented
//> at s.js:1

//-- `switch` is named with its line.
switch (1) { }
//> = [switch] is not implemented
//> at s.js:1

//-- `throw` is named with its line.
throw 1;
//> = [throw] is not implemented
//> at s.js:1

//-- `try` is named with its line.
try { } catch (e) { }
//> = [try] is not implemented
//> at s.js:1

//-- `catch` is named with its line.
catch { }
//> = [catch] is not implemented
//> at s.js:1

//-- `finally` is named with its line.
finally { }
//> = [finally] is not implemented
//> at s.js:1

//-- `with` is named with its line.
with ({}) { }
//> = [with] is not implemented
//> at s.js:1

//-- A whole number has no `n` after it.
show(1n);
//> = parse error: [n);
//> ]
//> at s.js:1

//-- So it is in `new.target`.
let f = function() { return new.target; }; f();
//> = [new] is not implemented
//> at s.js:1

//-- `\u` has four digits.
show("\u{41}");
//> = parse error: ["\u{41}");]
//> at s.js:1

//-- A name is declared once in a place.
let x = 1; let x = 2;
//> = [x] is declared twice
//> at s.js:1

//-- A function does not see the names of the one that calls it.
function f() { return x; } { let x = 7; print(f()); }
//> = [x] is not defined
//> at s.js:1
//> at s.js:1

//-- Nor does it see them through two calls.
function f() { return x; } function g() { let x = 9; return f(); } print(g());
//> = [x] is not defined
//> at s.js:1
//> at s.js:1
//> at s.js:1

//-- A `let` needs a block of its own, or the end of the loop would be the end of it.
if (1) let q = 5; print(q);
//> = parse error: [let q = 5;]
//> at s.js:1

//-- So does a function.
if (1) function g() { return 1; } print(g());
//> = parse error: [function g]
//> at s.js:1

//-- Two statements in one line have a semicolon between them.
if (1) print(1) print(2)
//> = parse error: [print(2)
//> ]
//> at s.js:1

//-- Two values, too.
1 2 3
//> = parse error: [2 3
//> ]
//> at s.js:1

//-- A text ends in the line where it starts.
print('a
b');
//> = parse error: ['a
//> b');
//> ]
//> at s.js:1

//-- An arrow makes a function.
let x = a => a;
//> = function

//-- `class` is named with its line.
class A {}
//> = [class] is not implemented
//> at s.js:1

//-- `async` is the name of nothing yet, so the file makes no sense behind it.
async function f() {}
//> = parse error: [function f]
//> at s.js:1

//-- A line that ends behind a backslash is no part of the text.
show("\
");
//> ""
//> = undefined

//-- A file does not see the names of the function that loads it.
let g = function() { let hidden = 5; load("usesprint.js"); }; g();
//> = failed to exec file "usesprint.js": [hidden] is not defined
//> at usesprint.js:1
//> at s.js:1
//> at s.js:1

//-- Nor does one whose names go to an object.
let g = function() { let hidden = 5; load("usesprint.js", {}); }; g();
//> = failed to exec file "usesprint.js": [hidden] is not defined
//> at usesprint.js:1
//> at s.js:1
//> at s.js:1

//-- A function of a file finds the names of its file after that has ended.
let m = load("mod.js", {}); show(m.get());
//> 5
//> = undefined

//-- Each parameter has a name of its own.
let f = function(x, x) { return x; }; show(f(1, 2));
//> = [x] is declared twice
//> at s.js:1

//-- `arguments` is the list of what a function was given.
let f = function(){ return typeof arguments; }; show(f(1));
//> "array"
//> = undefined

//-- A function that is handed on keeps the names of where it was written.
let f = function(cb) { let hidden = 3; return cb(); }; print(f(function() { return hidden; }));
//> = [hidden] is not defined
//> at s.js:1
//> at s.js:1
//> at s.js:1

//-- The name of a loop is not the one in its block.
for (let i = 0; i < 2; i++) { let i = 10; print(i); }
//> 10
//> 10
//> = undefined

//-- A `let` without a value starts as `undefined` in each turn of a loop.
for (let i = 0; i < 2; i++) { let j; print(j); j = i; }
//> undefined
//> undefined
//> = undefined

//-- A name has no value before its own line, also when one around it has.
let x = 5; { let x = x; show(x); }
//> = [x] has no value yet
//> at s.js:1

//-- So it is in a function.
let x = 5; let f = function() { let y = x; let x = 3; return y; }; show(f());
//> = [x] has no value yet
//> at s.js:1
//> at s.js:1

//-- `\0` is the byte zero.
print("a\0b", "c");
//> a b c
//> = undefined

//-- A `let` cannot have the name of a parameter.
let f = function(a) { let a; show(a); let a = 5; show(a); }; f(1);
//> = [a] is declared twice
//> at s.js:1

//-- An `else` has a semicolon or a bracket before it.
if (0) if (1) print(1) else print(2)
//> = parse error: [else print]
//> at s.js:1

//-- Each turn of a loop has a name of its own, and a function keeps the one of its turn.
let fs = []; for (let i = 0; i < 2; i++) { fs.push(function() { return i; }); } let i = 9; show(fs[0](), fs[1]());
//> 0 1
//> = undefined

//-- A number does not start with a zero, or it would be an octal one.
show(010, 09, 5.);
//> = parse error: [010, 09, 5]
//> at s.js:1

//-- The names of one `let` have a comma between them.
let a = 1 b = 2; print(a, b);
//> = parse error: [b = 2; pri]
//> at s.js:1

//-- A `return` ends with its line.
let f = function() { }; show(f()); let g = function() { return }; show(g()); let h = function() { 5; }; show(h()); let i = function() { return
5; }; show(i());
//> undefined
//> undefined
//> undefined
//> undefined
//> = undefined

//-- A function is there before its line.
print(f(2)); function f(x) { return x * 2; }
//> 4
//> = function

//-- A function keeps the names around it.
function f() { let z = 5; function g() { return z; } return g; } let g = f(); print(g());
//> 5
//> = undefined

//-- A comment has an end.
print(1); /* never closed
//> = parse error: [/* never c]
//> at s.js:1

//-- A word of the language is no name.
let class = 1;
//> = [class] is not implemented
//> at s.js:1

//-- `undefined` is a name like any other.
let undefined = 1;
//> = 1

//-- A backslash before a slash is not in the text.
show("\b\t\n\v\f\r\\\"\'\/");
//> "\x08\x09\x0a\x0b\x0c\x0d\x5c\x22'/"
//> = undefined

//-- A backslash before a digit makes no sense, but for `\0`.
show("\a\d\q\0\1");
//> = parse error: ["\a\d\q\0\]
//> at s.js:1

//-- `for ... of` is not there yet.
let a = [1, 2, 3]; for (let x of a) print(x);
//> = parse error: [of a) prin]
//> at s.js:1

//-- A parameter can have a value for when it is not given.
let f = function(a = 1) { };
//> = function

//-- Nor are there two zeros at the start of a number.
show(5.5e1, 5E-1, 1e+2, 00, 1.0);
//> = parse error: [00, 1.0);
//> ]
//> at s.js:1

//-- A `const` is not written.
const a = 1; a = 2; show(a);
//> = [a] is constant
//> at s.js:1

//-- A `var` is there for its whole function.
{ var a = 1; show(a); } show(a);
//> 1
//> 1
//> = undefined

//-- `function*` is not there yet.
async function* f() { }
//> = parse error: [function* ]
//> at s.js:1

//-- `await` is named with its line.
await 5;
//> = [await] is not implemented
//> at s.js:1

//-- A name after a name makes no sense.
using a = 5;
//> = parse error: [a = 5;
//> ]
//> at s.js:1

//-- `export` is named with its line.
export * as a from "b";
//> = [export] is not implemented
//> at s.js:1

//-- `import` is named with its line.
import("a");
//> = [import] is not implemented
//> at s.js:1

//-- `typeof` of a name that nothing has is no error. A file with an object for its names leaves none behind.
let hidden = 6; load("usesprint.js", {}); show(typeof set);
//> h 6
//> "undefined"
//> = undefined

//-- Such a file writes to the names of its object first.
let hidden = 6; let s = {hidden: 7}; load("usesprint.js", s); show(s, hidden); show(typeof set);
//> h 7
//> {"set": 1, "hidden": 8} 6
//> "undefined"
//> = undefined

//-- `typeof` gives the kinds that mJS has, and `undefined` for what is not there.
print(typeof 1, typeof "a", typeof true, typeof null, typeof undefined, typeof {}, typeof [], typeof print, typeof function(){}, typeof ArrayBuffer(4), typeof Uint8Array(4), typeof zork);
//> number string boolean null undefined object array foreign_ptr function array_buf data_view undefined
//> = undefined
