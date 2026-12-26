// SPDX-License-Identifier: GPL-3.0-only
// What a script that was written for Momentum can notice, because JavaScript does it in another way than mJS.

//-- a function that uses a name of the one that called it
let show = function () { return hidden; };
let call = function () { let hidden = 1; return show(); };
try { call(); } catch (error) { print(error.name); }

//-- at gives a letter
print("A".at(0), typeof "A".at(0));

//-- sums of bits
print(0xdeadbeef & 0xffffffff, 1 << 31, ~0x7fffffff, 0xff << 24, (0xff << 24) >>> 0);

//-- a checksum
let sum = 0; for (let i = 0; i < 40; i++) { sum = ((sum << 5) - sum + i * 7919) | 0; } print(sum);

//-- remainders of fractions, and a division by nothing
print(5.5 % 2, 5 / 0, -5 / 0);

//-- texts that are no numbers
print(parseInt("abc"), parseInt("0x1f"), isNaN("a"), "a".charCodeAt(9));

//-- minus in another base, and a fraction
print((-123).toString(16), (255.9).toString(16));

//-- the oldest field is first
let o = { a: 1, b: 2 }; o.c = 3; let keys = ""; for (let k in o) keys += k; print(keys);

//-- typeof of a list, of nothing, of a buffer and of a function of the device
print(typeof [], typeof null, typeof new ArrayBuffer(1), typeof new Uint8Array(1), typeof print);

//-- __p is a field like any other
let o = Object.create({ a: 1 }); print(o.__p, o.a); o.__p = 5; print(o.__p, Object.keys(o).join());

//-- letters and not bytes
print("é".length, "é".charCodeAt(0), "ação".length, "😀".length, [..."😀"].length);

//-- a let twice in one block
let x = 1; let x = 2;

//-- a let in a loop starts empty in each turn
for (let i = 0; i < 2; i++) { let j; print(j); j = i; }

//-- else without a semicolon before it
if (true) print(1) else print(2)

//-- two calls on one line
print(1) print(2)

//-- two values in one let
let a = 1 b = 2

//-- a line end inside a text
print("a
b");

//-- return with its value on the next line
function f() { return
  5; }
print(f());

//-- a sign before a letter that needs none
print("\.".length, "\.", "a\-b");

//-- writing to a const
const a = 1; try { a = 2; } catch (error) { print(error.name); } print(a);

//-- an octal number
print(010);

//-- two parameters with one name
let f = function (a, a) { return a; };

//-- a word that is kept
let package = 1;

//-- numbers print as they are
print(0.1, 1.0471975511965976, 1 / 3, 1e21, -0.5, 100000000);

//-- a text and a number
print("a" + 1, 1 == "1", "5" * 2);

//-- the value of an assignment with an operation
let a = 5; print(a += 2, a);

//-- a place in a text is that of a letter, and not of a byte
const word = "ação"; print(word.length, word.indexOf("o"), word.slice(1, 3), word[1], word.charCodeAt(1), "😀".length);
