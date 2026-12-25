// SPDX-License-Identifier: GPL-3.0-only
// Numbers, what is done with them, and their text. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/numbers.golden, in the same order.

//--
print((10).toString(2));

//--
print((10).toString(8), (10).toString(36), (10.5).toString(16), (-10).toString(), (-10.5).toString());

//--
print((10).toString(1));

//--
print((10).toString(37));

//--
print((10).toString("a"));

//--
show(010, 09, 5.);

//--
show(0x);

//--
show(1.5.toString());

//--
show(4294967295 | 0, 2147483648 | 0, 4294967296 | 0, -2147483649 | 0, ~4294967295, ~0, 4294967295 & 255, 1099511627775 & 1099511627775, -1 & 4294967295, 1099511627776 ^ 1);

//--
show(1 << 32, 1 << -1, 1 << 100, 5 >> 1, -5 >> 1, -5 >>> 1, 5 >> 64, 8 >>> 65, 1099511627776 >> 8, 1099511627776 >>> 8, -1 >>> 32, -1099511627776 >> 8, 1.9 << 1.9, -1.9 << 1);

//--
show(null + 1);

//--
show(undefined + 1);

//--
show(true + 1);

//--
show(true * 2);

//--
show([] + []);

//--
show("5" * 2);

//--
show(-"5");

//--
show(-true);

//--
show("a" < 1);

//--
show(true < 2, null < 1, undefined < 1);

//--
show(null >= 0);

//--
show({} === {}, [] === [], print === print, null === null, undefined === undefined, true === true, 1 === 1.0);

//--
let f = function() {}; let g = f; show(f === g, f === function() {});

//--
show(NaN !== NaN, isNaN(NaN), isNaN(1), isNaN("a"));

//--
show(isNaN());

//--
let b = ArrayBuffer(4); show(b === b, b === ArrayBuffer(4)); let v = Uint8Array(b); show(v.buffer === b, v === v);

//--
if (NaN) print(1) else print(2)

//--
show(true && "x" || "y", 1 || zork, 0 && zork);

//--
let x = 5; show(x === 5 ? "five" : "other"); show(x > 3 && x < 10);

//--
let x = 5; let y = x > 3 ? x < 10 ? 1 : 2 : 3; show(y);

//--
show(1 ? 2 : 3, 4);

//--
show(2 * 3 % 4, 2 - 3 - 4, 100 / 10 / 2, 1 - -1, 1 + +1, 2 * 3 + 4 * 5, 1 << 2 << 3, 1 + 2 << 3, 7 & 3 === 3);

//--
show(1 | 2 | 4, 6 ^ 3, 6 & 3 | 8, 1 || 0 && 0, !1 === false, -2 + 3, typeof 1 === "number", typeof -1);

//--
let a = 3; show(a-- - --a, a++ * 2, a);

//--
let a = 3; show(-a, - a, !a, ~a, - -a); show(-a++); show(a);

//--
let a = 10; a -= 3; show(a); a *= 2; show(a); a /= 4; show(a); a %= 2; show(a); a = 6; a <<= 2; show(a); a >>= 1; show(a); a >>>= 1; show(a); a &= 5; show(a); a |= 3; show(a); a ^= 1; show(a);

//--
let s = "a"; s += "b"; show(s); s += 1;

//--
let k = "x"; let o = {}; o[k] = 5; o[k + "y"] = 6; show(o, o[k], o["xy"]);

//--
let o = {}; o[1] = 5; o[1.5] = 6; show(o, o["1"], o[1]);

//--
let o = {}; o[null] = 1; show(o);

//--
let o = {}; o[true] = 1; o[undefined] = 2; show(o);

//--
let o = {}; o[{}] = 1; show(o);

//--
let o = {}; show(o[{}]);

//--
let o = {}; o[""] = 1; show(o, o[""]);

//--
show(1 / 0, 0 / 0, -1 / 0, 1 % 0, 5.5 % 2, 5 % 2.9, 5 % 0.5);

//--
print(1.1 + 2.2, 0.1 + 0.2, 1 / 3, -1 / 3, 1e10, 1.5e10, 1e-7, 123456.789);

//--
print((255).toString(16), (255.9).toString(16), (-255).toString(16), (0.5).toString(2), (35).toString(36), (7).toString(3));

//--
print(0.1, 0.12345678, 0.9999999, 0.99999949, 1.9999999, 123.4567891, 1e-6, 1.5e-6, 4.9e-7);

//--
print(0.5, 1.5, 2.5, 0.0000015, 0.0000045, 1.0000005, 1.0000015);

//--
let hex = function(n) { let d = "0123456789abcdef"; return d[n >> 4] + d[n & 15]; }; show(hex(0), hex(255), hex(171));

//--
let crc = 0xFFFF; let d = Uint8Array([1, 2, 3, 4]); for (let i = 0; i < d.length; i++) { crc = crc ^ d[i]; for (let j = 0; j < 8; j++) { crc = crc & 1 ? (crc >> 1) ^ 0xA001 : crc >> 1; } } show(crc, crc.toString(16));

//--
let h = 5381; let s = "hello world"; for (let i = 0; i < s.length; i++) { h = ((h << 5) + h + s.at(i)) & 0xffffffff; } show(h);

//--
let x = 123456789; for (let i = 0; i < 20; i++) { x = (x * 1103515245 + 12345) & 0x7fffffff; } show(x);

//--
show(-7 / 2, -7 % 3, 7 % -3, -7 >> 1, -7 >>> 30, 7.9 | 0, -7.9 | 0, 7.9 & 7, ~7.9, ~-1);

//--
show(1 < "a", "a" < 1, {} < 1, null < null, undefined <= undefined, true > false, "a" <= 1);

//--
let k = {}; k[1] = "a"; k["1"] = "b"; k[1.0] = "c"; show(k);

//--
let k = {}; k[-1] = 1; k["-1"] = 2; k[0] = 3; k["0"] = 4; k["00"] = 5; k[-0] = 6; show(k);

//--
let k = {}; k[NaN] = 1; show(k);

//--
let k = {}; k[[1]] = 1;

//--
print(NaN, 0 / 0, 5 / 0, (NaN).toString());

//--
print(0.0000005, 0.0000025);

//--
show(1 + 2 * 3 - 4 / 2, (1 + 2) * 3, 2 - 3 - 4, 7 % 3, +5, 1 >= 1, 2 >= 3, 1 <= 1, 3 <= 2, 3 < 5, 5 < 3, 5 > 3);

//--
show(+"5");
