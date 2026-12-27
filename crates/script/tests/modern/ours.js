// SPDX-License-Identifier: GPL-3.0-only
// What is different here on purpose. Node and QuickJS have no `chr` and no `die`, and what we do is under each script.

//-- letters are counted, and not bytes
print("ação".length, "😀".length, [..."😀"].length);

//-- a text of bytes
print(chr(200).length, chr(200).charCodeAt(0), (chr(200) + "abc").length);
//> 1 200 4

//-- bytes and letters are the same text when their numbers are
print("\xe9" === "é", chr(233) === "é", "\xe9".length);
//> true true 1

//-- a letter goes into a text of bytes with all of its bytes
const s = chr(200) + "é"; print(s.length, s.charCodeAt(1), s.charCodeAt(2));
//> 3 195 169

//-- an encoder makes bytes of letters, whatever the text is made of
print(new TextEncoder().encode("\xe9").join(), new TextEncoder().encode(chr(233)).join());
//> 195,169 195,169

//-- the name of a field is always held as letters
print({ [chr(233)]: 1 }["é"], { é: 2 }[chr(233)]);
//> 1 2

//-- a buffer without new
print(Uint8Array(4).length, Uint16Array([1, 2]).join(), ArrayBuffer(4).byteLength);
//> 4 1,2 4

//-- arguments are a list
function f() { return Array.isArray(arguments) && arguments.map(n => n * 2).join(); } print(f(1, 2));
//> 2,4

//-- a function does not keep its text
print(String(function add(a, b) { return a + b; }));
//> function add() { [code] }

//-- toLocaleString is toString
print((1234.5).toLocaleString(), [1000].toLocaleString());
//> 1234.5 1000

//-- symbols that are not there
print(Symbol.species, Symbol.match, Symbol.unscopables);
//> undefined undefined undefined

//-- the lines of an error have the name of the file
function inner() { return new Error("x"); }
const outer = () => inner();
print(outer().stack.split("\n").filter(line => /\(s\.js:\d+\)$/.test(line)).map(line => line.match(/\d+/)[0]).join());
//> 2,3,4

//-- die cannot be caught
try { die("over"); } catch (error) { print("caught"); } finally { print("cleaned"); }
//> = died

//-- calls without an end use up the memory, and nobody catches that
const down = n => down(n + 1) + 1; try { down(0); } catch (error) { print("caught"); }
//> = too large

//-- names of the script are not fields of globalThis, and are fields of global
let a = 1; print(globalThis.a, global.a);
//> undefined 1
