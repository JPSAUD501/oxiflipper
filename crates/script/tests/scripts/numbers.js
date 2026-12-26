// SPDX-License-Identifier: GPL-3.0-only
// Numbers, what is done with them, and their text. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/numbers.golden, in the same order.

//--
print((10).toString(2));

//--
print((10).toString(8), (10).toString(36), (10.5).toString(16), (-10).toString(), (-10.5).toString());
//> 12 a a.8 -10 -10.5
//> = undefined

//--
print((10).toString(1));
//> = bad argument
//> at s.js:1

//--
print((10).toString(37));
//> = bad argument
//> at s.js:1

//--
print((10).toString("a"));
//> = bad argument
//> at s.js:1

//--
show(0x);
//> = parse error: [0x);
//> ]
//> at s.js:1

//--
show(1.5.toString());

//--
show(4294967295 | 0, 2147483648 | 0, 4294967296 | 0, -2147483649 | 0, ~4294967295, ~0, 4294967295 & 255, 1099511627775 & 1099511627775, -1 & 4294967295, 1099511627776 ^ 1);
//> -1 -2147483648 0 2147483647 0 -1 255 -1 -1 1
//> = undefined

//--
show(1 << 32, 1 << -1, 1 << 100, 5 >> 1, -5 >> 1, -5 >>> 1, 5 >> 64, 8 >>> 65, 1099511627776 >> 8, 1099511627776 >>> 8, -1 >>> 32, -1099511627776 >> 8, 1.9 << 1.9, -1.9 << 1);
//> 1 -2147483648 16 2 -3 2147483645 5 4 0 0 4294967295 0 2 -2
//> = undefined

//--
show(null + 1);
//> 1
//> = undefined

//--
show(undefined + 1);
//> nan
//> = undefined

//--
show(true + 1);
//> 2
//> = undefined

//--
show(true * 2);
//> 2
//> = undefined

//--
show([] + []);
//> ""
//> = undefined

//--
show("5" * 2);
//> 10
//> = undefined

//--
show(-"5");
//> -5
//> = undefined

//--
show(-true);
//> -1
//> = undefined

//--
show("a" < 1);

//--
show(true < 2, null < 1, undefined < 1);
//> true true false
//> = undefined

//--
show(null >= 0);
//> true
//> = undefined

//--
show({} === {}, [] === [], print === print, null === null, undefined === undefined, true === true, 1 === 1.0);

//--
let f = function() {}; let g = f; show(f === g, f === function() {});

//--
show(NaN !== NaN, isNaN(NaN), isNaN(1), isNaN("a"));
//> true true false true
//> = undefined

//--
show(isNaN());
//> true
//> = undefined

//--
let b = ArrayBuffer(4); show(b === b, b === ArrayBuffer(4)); let v = Uint8Array(b); show(v.buffer === b, v === v);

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
//> 2 -5 5 2 2 26 32 24 1
//> = undefined

//--
show(1 | 2 | 4, 6 ^ 3, 6 & 3 | 8, 1 || 0 && 0, !1 === false, -2 + 3, typeof 1 === "number", typeof -1);

//--
let a = 3; show(a-- - --a, a++ * 2, a);

//--
let a = 3; show(-a, - a, !a, ~a, - -a); show(-a++); show(a);

//--
let a = 10; a -= 3; show(a); a *= 2; show(a); a /= 4; show(a); a %= 2; show(a); a = 6; a <<= 2; show(a); a >>= 1; show(a); a >>>= 1; show(a); a &= 5; show(a); a |= 3; show(a); a ^= 1; show(a);
//> 7
//> 14
//> 3.5
//> 1.5
//> 24
//> 12
//> 6
//> 4
//> 7
//> 6
//> = undefined

//--
let s = "a"; s += "b"; show(s); s += 1;
//> "ab"
//> = "ab1"

//--
let k = "x"; let o = {}; o[k] = 5; o[k + "y"] = 6; show(o, o[k], o["xy"]);
//> {"x": 5, "xy": 6} 5 6
//> = undefined

//--
let o = {}; o[1] = 5; o[1.5] = 6; show(o, o["1"], o[1]);
//> {"1": 5, "1.5": 6} 5 5
//> = undefined

//--
let o = {}; o[null] = 1; show(o);

//--
let o = {}; o[true] = 1; o[undefined] = 2; show(o);
//> {"true": 1, "undefined": 2}
//> = undefined

//--
let o = {}; o[{}] = 1; show(o);
//> {"[object Object]": 1}
//> = undefined

//--
let o = {}; show(o[{}]);
//> undefined
//> = undefined

//--
let o = {}; o[""] = 1; show(o, o[""]);

//--
show(1 / 0, 0 / 0, -1 / 0, 1 % 0, 5.5 % 2, 5 % 2.9, 5 % 0.5);
//> inf nan -inf nan 1.5 2.1000000000000001 0
//> = undefined

//--
print(1.1 + 2.2, 0.1 + 0.2, 1 / 3, -1 / 3, 1e10, 1.5e10, 1e-7, 123456.789);
//> 3.3000000000000003 0.30000000000000004 0.3333333333333333 -0.3333333333333333 10000000000 15000000000 1e-7 123456.789
//> = undefined

//--
print((255).toString(16), (255.9).toString(16), (-255).toString(16), (0.5).toString(2), (35).toString(36), (7).toString(3));
//> ff ff.e66666666668 -ff 0.1 z 21
//> = undefined

//--
print(0.1, 0.12345678, 0.9999999, 0.99999949, 1.9999999, 123.4567891, 1e-6, 1.5e-6, 4.9e-7);
//> 0.1 0.12345678 0.9999999 0.99999949 1.9999999 123.4567891 0.000001 0.0000015 4.9e-7
//> = undefined

//--
print(0.5, 1.5, 2.5, 0.0000015, 0.0000045, 1.0000005, 1.0000015);
//> 0.5 1.5 2.5 0.0000015 0.0000045 1.0000005 1.0000015
//> = undefined

//--
let hex = function(n) { let d = "0123456789abcdef"; return d[n >> 4] + d[n & 15]; }; show(hex(0), hex(255), hex(171));

//--
let crc = 0xFFFF; let d = Uint8Array([1, 2, 3, 4]); for (let i = 0; i < d.length; i++) { crc = crc ^ d[i]; for (let j = 0; j < 8; j++) { crc = crc & 1 ? (crc >> 1) ^ 0xA001 : crc >> 1; } } show(crc, crc.toString(16));

//--
let h = 5381; let s = "hello world"; for (let i = 0; i < s.length; i++) { h = ((h << 5) + h + s.at(i)) & 0xffffffff; } show(h);
//> 0
//> = undefined

//--
let x = 123456789; for (let i = 0; i < 20; i++) { x = (x * 1103515245 + 12345) & 0x7fffffff; } show(x);

//--
show(-7 / 2, -7 % 3, 7 % -3, -7 >> 1, -7 >>> 30, 7.9 | 0, -7.9 | 0, 7.9 & 7, ~7.9, ~-1);

//--
show(1 < "a", "a" < 1, {} < 1, null < null, undefined <= undefined, true > false, "a" <= 1);
//> false false false false false true false
//> = undefined

//--
let k = {}; k[1] = "a"; k["1"] = "b"; k[1.0] = "c"; show(k);

//--
let k = {}; k[-1] = 1; k["-1"] = 2; k[0] = 3; k["0"] = 4; k["00"] = 5; k[-0] = 6; show(k);
//> {"0": 6, "-1": 2, "00": 5}
//> = undefined

//--
let k = {}; k[NaN] = 1; show(k);
//> {"NaN": 1}
//> = undefined

//--
let k = {}; k[[1]] = 1;
//> = 1

//--
print(NaN, 0 / 0, 5 / 0, (NaN).toString());
//> NaN NaN Infinity NaN
//> = undefined

//--
print(0.0000005, 0.0000025);
//> 5e-7 0.0000025
//> = undefined

//--
show(1 + 2 * 3 - 4 / 2, (1 + 2) * 3, 2 - 3 - 4, 7 % 3, +5, 1 >= 1, 2 >= 3, 1 <= 1, 3 <= 2, 3 < 5, 5 < 3, 5 > 3);

//--
show(+"5");
//> 5
//> = undefined
