// SPDX-License-Identifier: GPL-3.0-only
// What is done with a value of the wrong kind. Each one is a script of its own.
// What mJS did with them is in crates/golden/recorded/script/kinds.golden, in the same order.

//--
show(null * 2);
//> 0
//> = undefined

//--
show("5" * 2);
//> 10
//> = undefined

//--
show("5" - 2);
//> 3
//> = undefined

//--
show("5" / 2);
//> 2.5
//> = undefined

//--
show("5" % 2);
//> 1
//> = undefined

//--
show(-"5");
//> -5
//> = undefined

//--
show(true + 1);
//> 2
//> = undefined

//--
show(1 << "1");
//> 2
//> = undefined

//--
show(1 >>> null);
//> 1
//> = undefined

//--
let a = "x"; a++; show(a);
//> nan
//> = undefined

//--
let a = null; a++; show(a);
//> 1
//> = undefined

//--
let a = null; a--; show(a);
//> -1
//> = undefined

//--
for (let k in "abc") show(k);
//> "0"
//> "1"
//> "2"
//> = undefined

//--
for (let k in 5) show(k);
//> = undefined

//--
for (let k in null) show(k);
//> = undefined

//--
for (let k in Uint8Array([1,2])) show(k);
//> "0"
//> "1"
//> = undefined

//--
let o = {f: function(){ return this; }}; show(o.f() === o); let g = o.f; show(g());

//--
let o = {}; o[true] = 1; o[null] = 2; o[-1] = 3; o[1.5] = 4; o["01"] = 5; show(o);
//> {"true": 1, "null": 2, "-1": 3, "1.5": 4, "01": 5}
//> = undefined

//--
let a = []; a["0"] = 3; show(a);

//--
let b = ArrayBuffer(2); let c = Uint8Array(b); c[0] = "a"; show(b);

//--
show(chr("a"), chr(65), chr(), chr(256));

//--
show(isNaN(), isNaN(NaN), isNaN("a"));
//> true true true
//> = undefined

//--
die(5);

//--
die();

//--
show((5).toString(), (5).toString(2), (-5).toString(16), (5.5).toString(1), (5).toString(40), (300).toString("a"));
//> = bad argument
//> at s.js:1

//--
show("abc".at("a"));
//> "a"
//> = undefined

//--
show("abc".slice(1, "a"));
//> ""
//> = undefined

//--
show(Object.create);
//> function
//> = undefined

//--
show(Object.foo);

//--
let x = 5; x.y = 1;

//--
let a = [1,2,3]; a.push = 5; show(a.push);
//> 5
//> = undefined

//--
let f = function(a) { a = 5; return a; }; show(f(1), f());

//--
show(1/3, 2/2, 7/2, 0/5, 5/0, -5/0);
//> 0.33333333333333331 1 3.5 0 inf -inf
//> = undefined

//--
show(1 && 2, 0 && 2, 1 || 2, 0 || "", null || undefined);
