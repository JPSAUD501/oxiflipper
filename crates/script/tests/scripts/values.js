// SPDX-License-Identifier: GPL-3.0-only
// Objects, lists, files, and the value that a script ends with. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/values.golden, in the same order.

//--
5; ;

//--
5; let i = 0; while (i < 2) { i++; 7; }

//--
5; while (false) {}

//--
5; if (false) { 6 }

//--
5; if (true) { }

//--
5; { }

//--
5; { 6; let y = 8; }

//--
5; for (let i = 0; i < 2; i++) { 9; }

//--
5; for (let i = 0; i < 0; i++) { 9; }

//--
5; while (true) { 8; break; }

//--
let x;

//--
5; let x;

//--
// nothing

//--
let o = {a: 1}; o.a = 7;

//--
let o = {a: 1}; o.b = 7; o.a++;

//--
print(1)

//--
load("three.js");

//--
let s = {}; show(load("three.js", s)); show(s); show(load("three.js", s));

//--
let s = {}; show(load("three.js", s)); print(three);

//--
load();

//--
load(5);

//--
load("three.js", 5);

//--
let s = Object.create({q: 5}); s.w = 1; show(load("three.js", s), s);
//> 3 {"w": 1, "three": 3}
//> = undefined

//--
show(global.print === print, typeof global, typeof global.global);

//--
global.zed = 5; print(zed); let y = 7; print(global.y); y = 8; print(global.y);

//--
let global = 5; print(global);

//--
show(chr(65), chr(0), chr(255), chr(256), chr(-1), chr(65.7));

//--
show(chr("a"));

//--
show(chr());

//--
gc(); gc(true); gc(false); show(gc(true));

//--
die();

//--
die(5);

//--
die({});

//--
let f = function() { die("a\nb"); };
f();

//--
show(Object.create());
//> = thrown: TypeError: it is not an object
//> at objects.js:15
//> at objects.js:17
//> at objects.js:138
//> at s.js:1

//--
show(Object.create(null));
//> {}
//> = undefined

//--
show(Object.create(5));
//> = thrown: TypeError: it is not an object
//> at objects.js:15
//> at objects.js:17
//> at objects.js:138
//> at s.js:1

//--
let p = {f: function() { return this.v; }}; let c = Object.create(p); c.v = 5; print(c.f());

//--
let a = Object.create({x: {y: 1}}); a.x.y = 2; show(a.x);

//--
let a = {}; a.__p = {z: 9}; print(a.z);
//> undefined
//> = undefined

//--
let a = Object.create([1, 2]); show(a.length, a[0]); a.push(3);
//> 2 1
//> = this should be a array, object given
//> at s.js:1

//--
let v = {length: 5}; show(v.length, {}.length);

//--
show({}.toString);
//> foreign_ptr
//> = undefined

//--
show([1,2].join);
//> function
//> = undefined

//--
show([].foo);

//--
let a = [3,4,5,6]; show(a.push(7, 8), a, a.push(), a);

//--
let a = [3,4,5,6]; show(a.splice(1, 2), a);

//--
let a = [3,4,5,6]; show(a.splice(1), a); show(a.splice(0, 0, 1, 2, 9), a);

//--
let a = [3,4,5,6]; show(a.splice(-1), a); show(a.splice(-10, 1), a); show(a.splice(9, 1, "z"), a); show(a.splice(0, 100), a); show(a.splice(0, -1, 5), a);

//--
let a = [3,4,5,6]; show(a.splice(), a);
//> [] [3, 4, 5, 6]
//> = undefined

//--
let a = [3,4,5,6]; show(a.splice("a"), a);
//> [3, 4, 5, 6] []
//> = undefined

//--
let a = [3,4,5,6]; show(a.splice(1, "a"), a);
//> [] [3, 4, 5, 6]
//> = undefined

//--
let a = [3,4,5,6]; show(a.splice(1.7, 1.7), a);

//--
let a = []; a[3] = 1; show(a.length, a); a.push(2); show(a); a["7"] = 1; show(a.length); a["x7"] = 1; show(a.length); a["07"] = 1; show(a.length); a["-1"] = 1; show(a.length);

//--
let a = [1]; a[1.5] = 2; show(a.length, a[1.5], a["1.5"], a[1]);
//> 1 2 2 undefined
//> = undefined

//--
let a = []; a[10000000000] = 1; show(a.length);

//--
let a = [1]; let f = a.push; f(5);

//--
let a = [1]; let f = a.push; show(typeof f); f.apply(a, [5, 6]); show(a);
//> "function"
//> [1, 5, 6]
//> = undefined

//--
show([1, [2, [3]], {a: [4]}]);

//--
let a = [1, 2, 3]; a[5] = 6; show(a.length, a[4], a); a.push(7); show(a);

//--
let a = []; a[2] = 1; a[0] = 5; show(a, a.length); a.splice(0, 1); show(a, a.length);

//--
let a = []; a[3] = 1; show(a.splice(1, 1), a);

//--
let a = [1, 2]; a[1e3] = 1; show(a.length);

//--
let o = {a: undefined}; for (let k in o) show(k, o[k]); show(o);

//--
let o = {a: 1}; o.a = undefined; show(o); o.a = null; show(o);

//--
let s = "abc"; let i = "1"; show(s[i]);

//--
let a = 5; let b = a++ + ++a; show(a, b);

//--
let a = 5; let b = a-- - --a; show(a, b);

//--
let o = {n: 1}; o.n += 5; o.n *= 2; o.n -= 1; show(o.n); o.s = "a"; o.s += "b"; show(o);
//> 11
//> {"n": 11, "s": "ab"}
//> = undefined

//--
let a = {b: [1]}; a.b[0] = {c: 1}; a.b[0].c++; show(a);

//--
show("a" + ["b"]);
//> "ab"
//> = undefined

//--
show("a" + {});
//> "a[object Object]"
//> = undefined

//--
show([1] + 1);
//> "11"
//> = undefined

//--
show({} + 1);
//> "[object Object]1"
//> = undefined

//--
let o = {a: {b: {c: 1}}}; o.a.b.c = 2; o.a.b["d"] = 3; o["a"]["b"].e = 4; show(o);
//> {"a": {"b": {"c": 2, "d": 3, "e": 4}}}
//> = undefined

//--
let o = {}; o.a = o.b = 5; show(o);
//> {"b": 5, "a": 5}
//> = undefined

//--
let a = [1, 2]; show(a["1"], a["1.0"], a[1.0], a[0.9], a["length"], a["nope"]);

//--
let a = []; a["3"] = 1; show(a.length, a);

//--
let a = [1]; show(a.map, a.filter, a.join, a.forEach, a.indexOf, a.slice, a.pop, a.shift, a.concat, a.sort);
//> function function function function function function function function function function
//> = undefined

//--
print(typeof 1, typeof "a", typeof true, typeof null, typeof undefined, typeof {}, typeof [], typeof print, typeof function() { }, typeof ArrayBuffer(4), typeof Uint8Array(4));
//> number string boolean object undefined object object function function object object
//> = undefined

//--
print(true, false, null, undefined);

//--
let o = {a: 1, "b c": 2, 'd': 3}; show(o, o["b c"]);
//> {"a": 1, "b c": 2, "d": 3} 2
//> = undefined

//--
let o = {a: 1, b: 2, c: 3}; for (let k in o) print(k, o[k]); print("end");
//> a 1
//> b 2
//> c 3
//> end
//> = undefined

//--
let v = Uint16Array([1, 70000, -1, 2.9]); show(v, v.length, v.byteLength, v[1]);

//--
show(ArrayBuffer(3).byteLength);

//--
show(chr(200), "é", chr(200) + "é", (chr(200) + "é").slice(0, 1));
