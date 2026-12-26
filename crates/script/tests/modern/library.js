// SPDX-License-Identifier: GPL-3.0-only
// Lists, texts, JSON, maps, buffers and the rest of the library that is always there.

//-- what goes over a list
const l = [3, 1, 2]; print(l.map((n, i) => n * i).join(), l.filter(n => n > 1).join(), l.reduce((a, b) => a + b), l.reduceRight((a, b) => a + "-" + b), l.some(n => n > 2), l.every(n => n > 2), l.find(n => n < 3), l.findIndex(n => n < 3), l.findLast(n => n < 3), l.findLastIndex(n => n > 9)); l.forEach((n, i, all) => print(n, i, all === l));

//-- reduce of nothing
try { [].reduce((a, b) => a); } catch (error) { print(error.name); } print([].reduce((a, b) => a, "start"), [5].reduce(() => "never"));

//-- push, pop and their kin
const l = [1, 2, 3]; print(l.push(4, 5), l.pop(), l.shift(), l.unshift(8, 9), l.join(), [].pop(), [].shift());

//-- slice and splice
const l = [0, 1, 2, 3, 4, 5]; print(l.slice(2).join(), l.slice(-2).join(), l.slice(1, -1).join(), l.slice(4, 2).length); print(l.splice(1, 2, "a", "b", "c").join(), l.join()); print(l.splice(-2).join(), l.join(), l.splice(1, 0, "x").length, l.join());

//-- looking in a list
const l = [1, NaN, 3, 1]; print(l.indexOf(1), l.lastIndexOf(1), l.indexOf(NaN), l.includes(NaN), l.includes(2), l.indexOf(1, 1), l.at(-1), l.at(9), l.indexOf("1"));

//-- sort
print([10, 9, 1, 100].sort().join(), [10, 9, 1, 100].sort((a, b) => a - b).join(), ["b", undefined, "a", , "C"].sort().length, ["é", "z", "a", "B"].sort().join(), [3, undefined, 1].sort().join());

//-- sort keeps the order of what is equal
const l = Array.from({ length: 40 }, (_, i) => ({ k: i % 3, i })); l.sort((a, b) => a.k - b.k); print(l.map(o => o.i).join());

//-- sort with a function that makes no sense
const l = [5, 3, 1, 4, 2]; l.sort(() => 0); print(l.join()); try { l.sort(5); } catch (error) { print(error.name); } try { l.sort(() => { throw new Error("stop"); }); } catch (error) { print(error.message); }

//-- the ones that make a new list
const l = [3, 1, 2]; print(l.toSorted().join(), l.toReversed().join(), l.with(1, 9).join(), l.toSpliced(0, 1).join(), l.join(), l.reverse() === l, l.join());

//-- flat, flatMap, concat, fill, copyWithin
print([1, [2, [3, [4]]]].flat().length, [1, [2, [3, [4]]]].flat(Infinity).join(), [1, 2].flatMap(n => [n, [n]]).length, [1].concat(2, [3, [4]]).length, new Array(3).fill(0).join(), [1, 2, 3, 4].fill(9, 1, -1).join(), [1, 2, 3, 4, 5].copyWithin(0, 3).join());

//-- making lists
print(Array(3).length, Array(1, 2).join(), Array.of(3).length, Array.from("ab").join(), Array.from({ length: 2, 0: "x" }).join(), Array.from(new Set([1, 1, 2])).length, Array.isArray([]), Array.isArray({ length: 0 })); try { new Array(-1); } catch (error) { print(error.name); }

//-- the length of a list
const l = [1, 2, 3]; l.length = 1; print(l.join()); l[4] = 5; print(l.length, l.join(), 2 in l); l.length = 0; print(l[0]); delete l[0]; l.name = "x"; print(l.length, Object.keys(l).join());

//-- holes
const l = [1, , 3]; let seen = 0; l.forEach(() => seen++); print(seen, l.map(n => 1).length, Object.keys(l).join(), l.indexOf(undefined), l.includes(undefined), l.findIndex(n => n === undefined), JSON.stringify(l));

//-- join of what is inside itself, and of nothing
const l = [1, null, undefined, [2, 3], {}]; l.push(l); print(l.join("|"));
//> as Node

//-- a list and another base of its methods
print(Array.prototype.map.call("abc", c => c + c).join(), Array.prototype.join.call({ length: 2, 0: "a", 1: "b" }, "+"));

//-- pieces of a text
const s = "Hello, World"; print(s.slice(-5), s.slice(2, 4), s.substring(4, 2), s.substr(-5, 2), s.at(-1), s.charAt(4), s.charAt(99) === "", s.charCodeAt(1), s.codePointAt(0), s[0], s.length);

//-- looking in a text
const s = "abcabc"; print(s.indexOf("c"), s.lastIndexOf("c"), s.indexOf("c", 3), s.includes("bca"), s.startsWith("bc", 1), s.endsWith("ab", 5), s.indexOf(""), s.indexOf("x"), "a-b".search("-"));

//-- a text in another form
print("aBé".toUpperCase(), "ÀB".toLowerCase(), "  a b ".trim() + "|", "  a".trimStart(), "a  ".trimEnd() + "|", "5".padStart(3, "0"), "ab".padEnd(5, "xy"), "ab".repeat(3), "ß".toUpperCase(), "a".concat(1, null)); try { "a".repeat(-1); } catch (error) { print(error.name); }

//-- split and replace with texts
print("a,b,,c".split(",").length, "abc".split("").join("-"), "a,b,c".split(",", 2).join(), "abc".split().length, "".split(",").length, "".split("").length, "a.b.c".replace(".", "-"), "a.b.c".replaceAll(".", "-"), "abc".replace("b", m => m.toUpperCase()), "abc".replace("b", "[$&$$$`$']"));

//-- texts from numbers, and halves of letters
print(String.fromCharCode(72, 105), String.fromCodePoint(128512).length, "😀".codePointAt(0), "😀".charCodeAt(1), "😀".slice(0, 1).length, "\ud83d".isWellFormed(), "a\ud83d".toWellFormed().charCodeAt(1), "\ud83d" + "\ude00" === "😀");

//-- the letters of a text
let n = 0; for (const c of "a😀é") n++; const s = "añ😀z"; print(n, s.length, s[3].charCodeAt(0), s.indexOf("z"), s.slice(4), [...s].reverse().join(""));

//-- texts in order
print("a".localeCompare("b"), "a".localeCompare("a"), ["b", "a", "C"].sort((a, b) => a.localeCompare(b)).join(), "a" < "B", "abc" < "abd", "" < "a");
//> as Node

//-- JSON of values
print(JSON.stringify({ a: 1, b: [true, null, "x"], c: undefined, d: () => 1, e: NaN, f: { g: -0 }, h: new Date(0) }), JSON.stringify([undefined, () => 1, Symbol()]), JSON.stringify("a\"b\\\n\u0001é\ud800"), JSON.stringify(undefined), JSON.stringify(null), JSON.stringify({ 2: 1, 1: 2 }));

//-- JSON with spaces, a list of names, a function and toJSON
print(JSON.stringify({ a: [1, { b: 2 }], c: {}, d: [] }, null, 2)); print(JSON.stringify({ a: 1, b: 2, c: 3 }, ["c", "a"]), JSON.stringify({ a: 1, b: "x" }, (k, v) => (typeof v === "number" ? v + 1 : v)), JSON.stringify({ toJSON() { return { is: 5 }; } }), JSON.stringify([1], null, "--"));

//-- JSON of a circle
const o = {}; o.o = o; try { JSON.stringify(o); } catch (error) { print(error.name); }

//-- reading JSON
const o = JSON.parse(' {"a": [1, 2.5e3, -0, true, null], "b": {"c": "\\u00e9\\n"}, "a b": ""} '); print(o.a.join(), o.b.c.length, Object.keys(o).join()); print(JSON.parse('{"a":1,"a":2}').a, JSON.parse("[1,[2]]", (k, v) => (typeof v === "number" ? v * 2 : v)).join());

//-- JSON that is wrong
for (const text of ["", "{a: 1}", "[1,]", "'a'", "01", "{\"a\":1,}", "\"\n\"", "1 2", "nul", "\"\\x41\"", "[", "+1", ".5"]) { try { JSON.parse(text); print("fine", text); } catch (error) { print(error.name); } }

//-- a map
const key = {}; const m = new Map([[1, "one"], ["1", "text"], [key, "object"]]); m.set(NaN, "nan").set(0, "zero"); print(m.size, m.get(1), m.get("1"), m.get(key), m.get({}), m.get(NaN), m.get(-0), m.has(2), m.delete(1), m.delete(1), m.size); m.forEach((v, k, all) => { if (all !== m) print("wrong"); }); print([...m.values()].join()); m.clear(); print(m.size);

//-- a set, and what two of them have
const a = new Set([1, 2, 3]), b = new Set([3, 4]); print(a.add(3).size, a.has(2), a.union(b).size, [...a.intersection(b)].join(), [...a.difference(b)].join(), [...a.symmetricDifference(b)].join(), a.isSubsetOf(b), new Set([3]).isSubsetOf(a), a.isSupersetOf(new Set([1])), a.isDisjointFrom(new Set([9])));

//-- maps that hold their keys weakly
const k = {}, m = new WeakMap([[k, 1]]), s = new WeakSet(); s.add(k); print(m.get(k), m.has({}), s.has(k), m.delete(k), m.has(k)); try { m.set(1, 1); } catch (error) { print(error.name); }

//-- Map.groupBy
const m = Map.groupBy([1, 2, 3], n => n > 1); print(m.get(true).join(), m.get(false).join());

//-- a buffer and what looks at it
const b = new ArrayBuffer(8), bytes = new Uint8Array(b), words = new Uint16Array(b, 2, 2); words[0] = 0x1234; bytes[7] = 300; print(b.byteLength, bytes.join(), words.length, words.byteOffset, bytes.buffer === b, ArrayBuffer.isView(bytes), b.slice(2, 4).byteLength);

//-- what fits in a typed list
print(new Uint8Array([256, -1, 1.9, "3", NaN]).join(), new Int8Array([128, -129]).join(), new Uint8ClampedArray([300, -5, 1.5, 2.5]).join(), new Int16Array([40000]).join(), new Uint32Array([-1]).join(), new Float32Array([0.1])[0], new Float64Array([0.1])[0]);

//-- typed lists are lists
const l = new Uint8Array([3, 1, 2]); print(l.map(n => n * 100).join(), l.filter(n => n > 1).join(), l.toSorted().join(), l.sort().join(), l.subarray(1).length, l.slice(1).join(), l.indexOf(2), l.includes(9), l.at(-1), [...l].length, Uint8Array.from([1, 2], n => n + 1).join(), Uint8Array.of(7).length, l.reduce((a, b) => a + b), Object.prototype.toString.call(l), l.BYTES_PER_ELEMENT); l.set([9, 8], 1); print(l.join()); l[10] = 5; print(l[10], l.length, l.fill(1).join(), l.reverse().join());

//-- subarray shares, and slice does not
const a = new Uint8Array(4), s = a.subarray(1, 3), c = a.slice(1, 3); s[0] = 5; c[0] = 6; print(a.join());

//-- a typed list that does not fit
for (const f of [() => new Uint8Array(-1), () => new Uint16Array(new ArrayBuffer(3)), () => new Uint8Array(new ArrayBuffer(2), 5), () => new Uint8Array(2).set([1, 2, 3]), () => new Uint16Array(new ArrayBuffer(4), 1)]) { try { f(); print("fine"); } catch (error) { print(error.name); } }

//-- DataView
const v = new DataView(new ArrayBuffer(16)); v.setUint16(0, 0x1234); v.setUint16(2, 0x1234, true); v.setFloat32(4, 1.5); v.setInt8(8, -1); v.setFloat64(8, Math.PI, true); print(v.getUint8(0), v.getUint8(2), v.getUint32(0).toString(16), v.getFloat32(4), v.getFloat64(8, true), v.getInt16(0, true), v.byteLength); try { v.getUint32(13); } catch (error) { print(error.name); }

//-- text and bytes
const bytes = new TextEncoder().encode("é😀\xe9"); print(bytes.join(), new TextDecoder().decode(bytes) === "é😀é", new TextDecoder().decode(new Uint8Array([0xff, 0x41])).charCodeAt(0), btoa("hi!"), atob("aGkh")); try { btoa("é😀"); } catch (error) { print(error instanceof Error); }

//-- addresses
print(encodeURIComponent("a b&ç/?"), encodeURI("a b&ç/?"), decodeURIComponent("a%20b%C3%A7"), decodeURI("%2F%20")); try { decodeURIComponent("%"); } catch (error) { print(error.name); }

//-- structuredClone
const o = { a: [1, { b: 2 }], m: new Map([[1, new Set([2])]]), d: new Date(5), u: new Uint8Array([1, 2]) }; o.self = o; const c = structuredClone(o); c.a[1].b = 9; print(o.a[1].b, c.m.get(1).has(2), c.d.getTime(), c.u.join(), c.self === c, c !== o); try { structuredClone(() => {}); } catch (error) { print(error instanceof Error); }

//-- names and lengths of the library
print([].map.name, [].map.length, "".replaceAll.name, Array.from.length, Object.assign.length, Math.max.length, Map.prototype.set.length, parseInt.name, [].push.length, Promise.prototype.then.length); try { new [].map(); } catch (error) { print(error.name); }

//-- a method on what it is not made for
for (const f of [() => Map.prototype.get.call({}, 1), () => [].map.call(null, x => x), () => "".trim.call(undefined), () => Number.prototype.toFixed.call("1"), () => [].map(5), () => new Uint8Array(1).map.call([], x => x)]) { try { f(); print("fine"); } catch (error) { print(error.name); } }

//-- fractions in another base
print((1e-7).toString(3), (0.1).toString(2), (-255.5).toString(36), (0.9999999999999999).toString(7));
print((-5e-324).toString(2).length, (3 - 2 ** -51).toString(3), (4503599627370495.5).toString(16), new Number(-0.5).toString(4));

//-- a set and what is only like one
const log = [];
const like = {
  get size() { log.push("size"); return 3; },
  get has() { log.push("has"); return (key) => key > 1; },
  get keys() { log.push("keys"); return () => { let i = 0; return { next: () => ({ done: i === 3, value: ++i + 1 }), return() { log.push("return"); return {}; } }; }; },
};
const show = (set) => { const all = []; set.forEach((key) => all.push(key)); return all.join(); };
const few = new Set([1, 2]), many = new Set([1, 2, 3, 4, 5]);
print(show(few.intersection(like)), show(many.intersection(like)), show(few.difference(like)), show(many.difference(like)), show(few.symmetricDifference(like)));
print(few.isSubsetOf(like), many.isSupersetOf(like), few.isDisjointFrom(like), many.isDisjointFrom(like), log.join());
[[1], { size: NaN }, { size: -1 }, { size: 1, has() {}, keys: 1 }].forEach((other) => { try { few.union(other); } catch (error) { print(error.name); } });

//-- a reviver and a replacer that change what they go through
print(JSON.stringify(JSON.parse('{"a":1,"b":2,"c":[1,2,3]}', function (key, value) { if (key === "a") delete this.b; return key === "1" ? undefined : key === "b" ? "gone" : value; })));
print(JSON.stringify({ get a() { delete this.b; return 1; }, b: 2 }, (key, value) => (key === "b" ? "kept" : value)));

//-- a place is looked at before the value, and how far it goes after it
const v = new DataView(new ArrayBuffer(4)), bad = { valueOf() { throw new SyntaxError(); } };
[-1, 9].forEach((at) => { try { v.setInt16(at, bad); } catch (error) { print(error.name); } });
print(v.getInt16.length, v.setInt16.length, String.fromCodePoint.length, Set.prototype.forEach.length);
