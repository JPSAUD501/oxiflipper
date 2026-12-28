// SPDX-License-Identifier: GPL-3.0-only
// Values, how one becomes another, operators, and how numbers are written.

//-- typeof
print(typeof 1, typeof "", typeof true, typeof undefined, typeof null, typeof [], typeof {}, typeof (() => {}), typeof Symbol(), typeof print, typeof class {});

//-- loose equality
print(1 == "1", 0 == "", null == undefined, null == 0, "a" == "b", true == 1, [1] == 1, "1,2" == [1, 2], NaN == NaN, { } == "[object Object]");

//-- strict equality
print(1 === 1.0, 0 === -0, NaN === NaN, "a" === "a", null === undefined, [] === [], "1" === 1);

//-- what counts as true
print([0, -0, NaN, "", null, undefined, false].map(v => !v).join(), [1, "0", " ", [], {}, -1].map(v => !!v).join());

//-- plus
print(1 + "2", "1" + 2, 1 + true, 1 + null, 1 + undefined, [] + [], [1, 2] + [3], {} + "", "a" + null, true + "b", 1 + [2]);

//-- the other operators make numbers
print("6" * "7", "8" / 2, "5" - 2, "a" * 1, null * 5, true + true, [5] * 2, -"3", +"", +" 12 ", +"0x1f", +"1e3", +"1 2", +[], +{});

//-- comparing
print(1 < 2, "10" < "9", "10" < 9, "a" < "b", "a" < 1, null >= 0, undefined >= 0, NaN < 1, "B" < "a", [2] > 1, "é" > "z");

//-- divisions and remainders
print(5 / 2, 5 / 0, -5 / 0, 0 / 0, 5 % 3, -5 % 3, 5.5 % 2, 5 % 0, 5 % Infinity, 1 / -0, -1 % 1 === 0);

//-- bits have 32
print(1 << 31, 1 << 32, 1 << 33, -1 >>> 0, -1 >> 5, -1 >>> 28, 0xffffffff & 0xff00ff00, ~5, ~~5.7, ~~-5.7, 5 ^ 3, 2 ** 32 | 0, 2 ** 31 | 0, "7" & 3, NaN | 0, 1e20 | 0);

//-- up and down
let a = 1; print(a++ + ++a, a-- - --a, a); let s = "5"; s++; print(s, typeof s); let t = "x"; t++; print(t);

//-- numbers as texts
print(0.1, 0.1 + 0.2, 1 / 3, 100, 1e21, 1e20, 123456789012345680000, 1.5e-7, 0.000001, 1e-7, -0, [-0].join(), 5e-324, 1.7976931348623157e308, 4.35, 2 ** 53, 0.5);

//-- numbers in another base
print((255).toString(16), (-255).toString(2), (0.5).toString(2), (255.5).toString(16), (35).toString(36), (1e21).toString(7).length, (0).toString(2), (0.1).toString(3).slice(0, 12));

//-- toFixed
print((1.005).toFixed(2), (1.45).toFixed(1), (0).toFixed(2), (-1.5).toFixed(0), (2.5).toFixed(0), (1e21).toFixed(2), (123.456).toFixed(), (0.000001).toFixed(7), (-0.0000001).toFixed(2), (1.23e20).toFixed(2));

//-- toPrecision and toExponential
print((123.456).toPrecision(4), (0.000123).toPrecision(2), (123456).toPrecision(2), (1e-7).toPrecision(3), (123456).toExponential(), (0.00015).toExponential(1), (5).toExponential(3), (0).toExponential(2));

//-- a digit too many
for (const f of [() => (1).toFixed(101), () => (1).toPrecision(0), () => (1).toString(1)]) { try { f(); } catch (error) { print(error.name); } }

//-- texts as numbers
print(Number(""), Number(" 5\n"), Number("5px"), Number("0b11"), Number("0o7"), Number("-0x1"), Number(".5"), Number("5."), Number("Infinity"), Number("infinity"), Number(null), Number(undefined), Number(true), Number([7]), Number("1_0"));

//-- parseInt and parseFloat
print(parseInt("12px"), parseInt("0x1f"), parseInt("z", 36), parseInt("101", 2), parseInt(""), parseInt("-5.9"), parseInt("9", 8), parseInt(null, 36), parseInt(" 7"), parseFloat("3.14abc"), parseFloat("-.5e2x"), parseFloat("e5"), parseFloat("1.2.3"));

//-- questions about numbers
print(isNaN("a"), Number.isNaN("a"), isFinite("5"), Number.isFinite("5"), Number.isInteger(5.0), Number.isInteger(5.5), Number.isSafeInteger(2 ** 53), Number.isSafeInteger(2 ** 53 - 1));

//-- the borders of numbers
print(Number.MAX_SAFE_INTEGER, Number.MIN_SAFE_INTEGER, Number.EPSILON, Number.MAX_VALUE, Number.MIN_VALUE, Number.POSITIVE_INFINITY, Number.NaN);

//-- values as texts
print(String(null), String(undefined), String([1, [2, 3], null]), String({}), String(Symbol("a")), String(true), `${[1, 2]}`, String([]) === "");

//-- values as objects
const n = new Number(5), s = new String("ab"), b = new Boolean(false);
print(typeof n, n + 1, s.length, s[1], b ? "true" : "false", n == 5, n === 5, s + "c", Object(1) instanceof Number, n.valueOf());

//-- Boolean
print(Boolean(""), Boolean("false"), Boolean(0), Boolean([]), (true).toString(), false.valueOf());

//-- valueOf and toString are asked
const o = { valueOf() { return 5; }, toString() { return "text"; } };
print(o + 1, `${o}`, o * 2, o > 4, o == 5, String(o), o + "", [o].join());

//-- valueOf that gives an object leaves it to toString
const log = []; const o = { valueOf() { log.push("v"); return {}; }, toString() { log.push("t"); return "7"; } };
print(o * 1, log.join());

//-- an object that is no value
const o = { valueOf() { return {}; }, toString() { return {}; } }; try { o + 1; } catch (error) { print(error.name); }

//-- Symbol.toPrimitive says what is wanted
const o = { [Symbol.toPrimitive](hint) { return hint; } }; print(`${o}`, o + "", +o, o * 1, [] == o, o < 1);

//-- operands go from left to right
const log = []; const v = name => ({ valueOf() { log.push(name); return 1; } }); const get = name => { log.push("get " + name); return v(name); };
get("a") + get("b") * get("c"); print(log.join());

//-- a symbol is no number and no text
for (const f of [() => +Symbol(), () => Symbol() + "", () => `${Symbol()}`]) { try { f(); } catch (error) { print(error.name); } }

//-- and, or
print(1 && 2, 0 && 2, 1 || 2, 0 || 2, "" || null, null && nothing, 1 && 0 || 3);

//-- names of nothing
print(undefined, null, [undefined, null, 1].join("-"), typeof undefined === "undefined", void 0 === undefined);

//-- fields of simple values
print("abc".length, "abc"[1], "abc"[5], (5).constructor === Number, "a".constructor.name, (5).a); try { null.a; } catch (error) { print(error.name); }

//-- a field of a simple value cannot be set
try { "abc".x = 1; } catch (error) { print(error.name); } try { (5).x = 1; } catch (error) { print(error.name); } try { "abc"[0] = "x"; } catch (error) { print(error.name); }

//-- large numbers stay whole
print(9007199254740991, 9007199254740992 + 1, 4294967296 * 4294967296, 999999999999 * 10, 0xffffffff + 1, 1e15 + 0.5);

//-- numbers that are hard to write
print(5e-7, 123e-20, 1.0000000000000002, 0.1 * 3, 9.95, 1e23, 1.1e-10, 4.9406564584124654e-324, 2.2250738585072014e-308, 8.41e21, 0.3 - 0.1);

//-- numbers that are hard to read
print(725460526942337e28, 0.1e1, 9007199254740993, 1.7976931348623159e308, 2.4703282292062328e-324, 123456789.123456789, 1e-400, 0.500000000000000166533453693773481063544750213623046875);
//> as Node
