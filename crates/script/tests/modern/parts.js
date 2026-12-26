// SPDX-License-Identifier: GPL-3.0-only
// Regular expressions, Math and Date, which are loaded only when a script uses them.

//-- test and exec
const m = /(\d+)-(\w)?/.exec("ab 12-x 3-"); print(m[0], m[1], m[2], m.index, m.input, m.length, /(\d+)-(\w)?/.exec("3-")[2], /z/.exec("a"), /b/.test("abc"));

//-- the flag g goes on where it was
const r = /a./g; print(r.test("abac"), r.lastIndex, r.exec("abac")[0], r.exec("abac"), r.lastIndex); const y = /b/y; print(y.test("ab"), (y.lastIndex = 1, y.test("ab")));

//-- names of groups
const { groups: { year, month } } = /(?<year>\d{4})-(?<month>\d\d)/.exec("on 2026-12-26"); print(year, month, "2026-12".replace(/(?<y>\d+)-(?<m>\d+)/, "$<m>/$<y>"), /(?<a>x)|(?<b>y)/.exec("y").groups.a);

//-- as much and as little as possible
print(/a+/.exec("aaa")[0], /a+?/.exec("aaa")[0], /<.*>/.exec("<a><b>")[0], /<.*?>/.exec("<a><b>")[0], /a{2}/.exec("aaa")[0], /a{1,2}?$/.exec("aaa")[0], /(a|ab)(c|bcd)(d*)/.exec("abcd").join("|"));

//-- looking ahead and behind
print(/\d+(?=€)/.exec("5$ 7€")[0], /\d+(?!€|\d)/.exec("57€ 8$")[0], /(?<=\$)\d+/.exec("€5 $7")[0], /(?<!\$)\b\d+/.exec("$5 7")[0]);

//-- the same again
print(/(.)\1/.exec("abccd")[0], /(?<q>['"]).*?\k<q>/.exec(`say "it's"`)[0]);

//-- flags
print(/A/i.test("a"), /^b/m.test("a\nb"), /a.b/.test("a\nb"), /a.b/s.test("a\nb"), /^.$/u.test("😀"), /^.$/.test("😀"), /\u{1F600}/u.test("😀"), /É/i.test("é"), new RegExp("a", "gimsuy").flags, /a/d.exec("ba").indices[0].join());

//-- classes of letters
print("a1_ -é".replace(/\w/g, "x"), "a1_ -é".replace(/\W/g, "x"), "a 1\t".replace(/\s/g, "_"), "a1".replace(/\D/g, "x"), /[^a-c\]]/.exec("a]d")[0], /[\d-]+/.exec("a1-2")[0], /\bfoo\b/.test("a foo b"), /[\b]/.test("\b"));

//-- match, matchAll, search
print("a1b22".match(/\d+/g).join(), "a1b22".match(/\d+/)[0], "ab".match(/\d/g), "a1b22".search(/\d\d/), [..."a1b22".matchAll(/([a-z])(\d+)/g)].map(m => m[2] + m[1]).join());

//-- replace
print("a-b-c".replace(/-/g, "+"), "john smith".replace(/(\w+) (\w+)/, "$2, $1"), "abc".replace(/b/, m => `[${m}]`), "a1b2".replace(/([a-z])(\d)/g, (all, l, d, at) => l + d * 2 + at), "aa".replaceAll(/a/g, "b"), "abc".replace(/(z)?b/, "[$1]"));

//-- split
print("a1b2c".split(/\d/).join(), "a1b2c".split(/(\d)/).join(), "abc".split(/(?:)/).join(), "a, b ,c".split(/\s*,\s*/).join("|"), "ab".split(/x/).length);

//-- empty matches move on
print("abc".replace(/x*/g, "-"), "abc".match(/(?:)/g).length, "a😀".match(/(?:)/gu).length);

//-- an expression as a text
print(String(/a\/b/g), new RegExp("/").source, new RegExp("").source, new RegExp(/a/g, "i").flags, RegExp("\\d").test("5"));

//-- expressions that are wrong
for (const text of ["(", "[", "a**", "\\", "(?<a>x)(?<a>y)", "a{2,1}", "*"]) { try { new RegExp(text); print("fine"); } catch (error) { print(error.name); } } try { new RegExp("a", "gg"); } catch (error) { print(error.name); }

//-- what groups keep, and loops that get nowhere
print(/(||.{1,3}?){2}/.exec("abc"), /(z)((a+)?(b+)?(c))*/.exec("zaacbbbcac"), /(a*)*/.exec("b"), /(?=(a+))a*b\1/.exec("baaabac"), /(?<=(\d+)(\d+))$/.exec("1053"), /(?<!(^|[ab]))\w/.exec("abcd"), /(?:(a)|b)*?$/.exec("ab"));

//-- letters that are the same without their case, and halves of letters
print(/K/i.test("k"), /K/iu.test("k"), /[^\W]/iu.test("ſ"), /\w/i.test("ſ"), /[à-ý]+/i.exec("ÀÉý")[0].length, /(σ)\1/i.test("Σς"), /ß/iu.test("ẞ"), /^[^x]$/.test("😀"), /\ud83d/.test("😀"), /\ud83d/u.test("😀"), "a😀b".search(/\ude00/), "a😀b".split(/(?:)/u).length, "a😀b".split(/(?:)/).length);

//-- what stands in the place of a match
print("abcd".replace(/(b)(c)/, "[$`|$&|$'|$2$1|$3|$01|$10|$$|$<x>]"), "abab".replace(/(?<x>b)|(c)/g, (all, x, other, at, text, groups) => [all, x, other, at, text, groups.x].join()), "aaa".replace(/a/y, "b"), "A<B>x</B>y".split(/<(\/)?([^<>]+)>/), "a1b2c".split(/\d/, 2)); try { "a".replaceAll(/a/, "b"); } catch (error) { print(error.name); }

//-- a card number, a time and a color
print(/^([0-9A-F]{2}:){3}[0-9A-F]{2}$/i.test("04:a3:2F:9b"), /^([01]?\d|2[0-3]):[0-5]\d$/.test("23:59"), "#1e90FF".match(/^#(..)(..)(..)$/).slice(1).map(h => parseInt(h, 16)).join());

//-- the basic part of Math
print(Math.floor(-1.5), Math.ceil(-1.5), Math.round(2.5), Math.round(-2.5), Math.round(0.49999999999999994), Math.trunc(-1.9), Math.abs(-3), Math.sign(-2), Math.sqrt(2), Math.max(1, 3, 2), Math.min(), Math.max(1, NaN), Math.max(), 1 / Math.round(-0.2));

//-- Math that needs more
print(Math.hypot(3, 4), Math.cbrt(27), Math.pow(2, 0.5), Math.log2(8), Math.log10(1000), Math.log(1), Math.exp(0), Math.sin(0), Math.cos(0), Math.atan2(1, 1).toFixed(12), Math.tan(1).toFixed(12), Math.asin(2), Math.sinh(1).toFixed(12), Math.log1p(1e-10).toFixed(20), Math.expm1(0));
//> as Node

//-- Math on whole numbers
print(Math.clz32(1), Math.imul(0xffffffff, 5), Math.fround(5.5), Math.fround(5.05) === 5.05, (0.5) ** 2, (-8) ** (1 / 3), 10 ** -5, 2 ** 0.5 === Math.SQRT2);

//-- chance is between 0 and 1
let fine = true; for (let i = 0; i < 100; i++) { const r = Math.random(); if (!(r >= 0 && r < 1)) fine = false; } print(fine, Math.random() !== Math.random());

//-- the constants
print(Math.PI, Math.E, Math.LN2, Math.LN10, Math.LOG2E, Math.LOG10E, Math.SQRT1_2);

//-- a date from numbers, in UTC
const d = new Date(Date.UTC(2026, 11, 26, 13, 45, 30, 7)); print(d.getTime(), d.toISOString(), d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCDay(), d.getUTCHours(), d.getUTCMinutes(), d.getUTCSeconds(), d.getUTCMilliseconds(), JSON.stringify(d));

//-- the time of the place is UTC
const d = new Date(2026, 0, 31, 10); print(d.toISOString(), d.getHours(), d.getTimezoneOffset(), d.getDay(), new Date(2026, 0).getDate());

//-- dates from texts
for (const text of ["2026-12-26", "2026-12-26T10:00", "2026-12-26T10:00:30.5Z", "2026-12-26T10:00+03:00", "2026-12", "2026", "2026-13-01", "nonsense", "2026-02-30T00:00Z"]) print(text, new Date(text).getTime());

//-- months that go over their end
const d = new Date(Date.UTC(2024, 0, 31)); d.setUTCMonth(1); print(d.toISOString()); d.setUTCDate(0); print(d.toISOString()); d.setUTCFullYear(2023, 1, 29); print(d.toISOString()); d.setUTCHours(25, 61); print(d.toISOString());

//-- dates before 1970, and no date
print(new Date(-1).toISOString(), new Date(NaN).getTime(), String(new Date(NaN)), new Date(8.64e15 + 1).getTime(), new Date(0) < new Date(1), new Date(5) - new Date(2)); try { new Date(NaN).toISOString(); } catch (error) { print(error.name); }

//-- a date as a text
const d = new Date(Date.UTC(2026, 11, 6, 3, 4, 5)); print(d.toString().slice(0, 24), d.toDateString(), d.toUTCString(), typeof (d + 1), typeof (d - 1), typeof Date(), typeof Date.now());
