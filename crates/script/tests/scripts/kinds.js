// SPDX-License-Identifier: GPL-3.0-only
// What is done with a value of the wrong kind. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/kinds.golden, in the same order.

//--
show(null * 2);

//--
show("5" * 2);

//--
show("5" - 2);

//--
show("5" / 2);

//--
show("5" % 2);

//--
show(-"5");

//--
show(true + 1);

//--
show(1 << "1");

//--
show(1 >>> null);

//--
let a = "x"; a++; show(a);

//--
let a = null; a++; show(a);

//--
let a = null; a--; show(a);

//--
for (let k in "abc") show(k);

//--
for (let k in 5) show(k);

//--
for (let k in null) show(k);

//--
for (let k in Uint8Array([1,2])) show(k);

//--
let o = {f: function(){ return this; }}; show(o.f() === o); let g = o.f; show(g());

//--
let o = {}; o[true] = 1; o[null] = 2; o[-1] = 3; o[1.5] = 4; o["01"] = 5; show(o);

//--
let a = []; a["0"] = 3; show(a);

//--
let b = ArrayBuffer(2); let c = Uint8Array(b); c[0] = "a"; show(b);

//--
show(chr("a"), chr(65), chr(), chr(256));

//--
show(isNaN(), isNaN(NaN), isNaN("a"));

//--
die(5);

//--
die();

//--
show((5).toString(), (5).toString(2), (-5).toString(16), (5.5).toString(1), (5).toString(40), (300).toString("a"));

//--
show("abc".at("a"));

//--
show("abc".slice(1, "a"));

//--
show(Object.create);

//--
show(Object.foo);

//--
let x = 5; x.y = 1;

//--
let a = [1,2,3]; a.push = 5; show(a.push);

//--
let f = function(a) { a = 5; return a; }; show(f(1), f());

//--
let f = function(a, a) { return a; }; show(f(1, 2));

//--
show(1/3, 2/2, 7/2, 0/5, 5/0, -5/0);

//--
show(1 && 2, 0 && 2, 1 || 2, 0 || "", null || undefined);
