//-- a list that grows
let a = []; while (true) { a.push(a.length); }
//-- a list with holes, from its end
let a = []; let n = 1; while (true) { a[n] = 1.5; n = n * 2; }
//-- a list that grows at its start
let a = []; let i = 0; while (true) { a.splice(0, 0, i++, i++, i++); }
//-- a list that moves
let a = []; a.length = 5000; for (let i = 0; i < 30; i++) { a.splice(0, 1); a.push(5); a.splice(3, 0, 1, 2); }
//-- a list that is taken apart
let a = []; for (let n = 1000; n < 60000; n = n * 2) { a.length = n; a.splice(1, n - 1); }
//-- a list as arguments
let a = []; let f = function() { return 1; }; for (let n = 100; n < 12000; n = n * 2) { a.length = n; f.apply(null, a); }
//-- a list pushed to another one
let a = []; for (let n = 100; n < 12000; n = n * 2) { a.length = n; let b = [1]; b.push.apply(b, a); }
//-- a list of a list
let a = []; for (let n = 100; n < 30000; n = n * 2) { a.length = n; for (let i = 0; i < n; i = i + 9) { a[i] = i; } Uint8Array(a); }
//-- walking over holes
let a = []; for (let n = 100; n < 60000; n = n * 2) { a.length = n; for (let key in a) { } }
//-- an object that grows
let o = {}; let i = 0; while (true) { o['k' + i.toString()] = i++; }
//-- an object with long names
let o = {}; let i = 0; let t = 'x'; while (t.length < 600) { t += t; } while (true) { o[t + (100000 + i).toString()] = i++; }
//-- a field that is not there
let o = {}; for (let i = 0; i < 4000; i++) { o[i] = i; o.nobody; }
//-- a chain that grows
let o = {}; while (true) { o = Object.create(o); }
//-- the end of a chain
let o = {}; for (let i = 0; i < 9000; i++) { o = Object.create(o); if (i % 500 === 0) { o.nobody; } }
//-- objects in objects
let a = null; while (true) { a = {a: a, b: [a]}; }
//-- objects that reach each other
let all = []; while (true) { let o = {all: all}; all.push(o); o.o = o; }
//-- numbers
let a = []; while (true) { a.push(a.length + 0.5); }
//-- small things that are thrown away
let kept = []; for (let i = 0; i < 20000; i++) { let o = {i: [i + 0.5]}; if (i % 7 === 0) { kept[i % 900] = o; } }
//-- texts that are thrown away
let kept = []; for (let i = 0; i < 20000; i++) { let t = 'a' + i.toString(); if (i % 5 === 0) { kept[i % 900] = t; } }
//-- a text that grows
let t = 'aaaaaaaa'; while (true) { t += t; }
//-- a text letter by letter
let t = ''; while (true) { t += 'a'; }
//-- long texts that are the same
let t = 'ab'; while (true) { t += t; let u = 'a' + t.slice(1); t === u; t < u; let o = {}; o[t] = 1; o[u]; }
//-- a text that is searched
let t = 'aa'; while (true) { t += t; let u = t.slice(t.length / 2) + 'b'; t.indexOf('b'); t.indexOf(u); t.indexOf('ab'); }
//-- letters
let t = 'abcD'; while (true) { t += t; t.toUpperCase(); t.toLowerCase(); }
//-- digits
let t = '0'; while (true) { t += t; parseInt(t); parseInt(t + '9'); let u = '7' + t; parseInt(u, 16); }
//-- numbers with many digits
let o = {}; for (let i = 0; i < 300; i++) { (1.2345e300 / (i + 1)).toString(); o[1.2345e-300 * (i + 1)]; (5e-324).toString(); }
//-- buffers
let n = 1000; while (true) { let b = ArrayBuffer(n); b.slice(1, n); let v = Uint8Array(b); v[n - 1] = 1; v[n - 1]; n = n * 2; }
//-- a view of a list of numbers
let a = []; while (true) { for (let i = 0; i < 100; i++) { a.push(i * 1.5); } Uint32Array(a); Int16Array(a); }
//-- functions
let f = null; while (true) { let g = f; f = function() { return g; }; }
//-- calls in calls
let f = function(a, b, c) { let d = [a, b, c]; return f(d, a, b); }; f();
//-- apply on apply
let p = gc.apply; let a = [gc, []]; for (let i = 0; i < 3000; i++) { a = [p, a]; } p.apply(p, a);
//-- all the arguments
let g = function(a) { return arguments.length; }; let f = function() { return g.apply(null, arguments); };
let a = []; for (let n = 100; n < 12000; n = n * 2) { a.length = n; f.apply(null, a); }
//-- memory that is asked for
let a = []; for (let i = 0; i < 3000; i++) { a.push({i: i}); if (i % 100 === 0) { gc(); } }
//-- errors that are thrown away
let kept = []; for (let i = 0; i < 9000; i++) { try { throw new Error('a' + i.toString()); } catch (e) { if (i % 5 === 0) { kept[i % 90] = e; } } }
//-- an error out of many calls
let f = function(n) { if (n) { return [f(n - 1)]; } throw 1; }; for (let n = 10; n < 1500; n = n * 2) { try { f(n); } catch { } }
//-- an error through many of finally
let f = function(n) { try { if (n) { f(n - 1); } else { null.a; } } finally { n = [n]; } }; for (let n = 10; n < 1000; n = n * 2) { try { f(n); } catch { } }
//-- calls and errors without an end
let f = function() { try { f(); } finally { f(); } }; f();
//-- the lines of an error
let f = function() { return new Error('a'); }; while (true) { let e = f(); e.stack; e.stack; '' + e; }
//-- texts that a script makes of its objects
let t = 'ab'; let o = {toString: function() { t += t; return t; }}; while (true) { t = '' + o + o; }
//-- every way to write a number
for (let i = 1; i < 500; i++) { let n = 1.2345e300 / i; let s = 1.2345e-300 * i; n.toExponential(100); s.toPrecision(100); s.toFixed(100); (1e20 / i).toFixed(100); n.toString(2); s.toString(3); n % s; n % 3; }
//-- long texts that are numbers
let t = '98'; let read = function(text) { try { text - text; parseFloat(text); ~text; text == 1; } catch { } };
while (true) { t += t; read(t); read(' ' + t + ' '); read('0x' + t); read('0.' + t + 'e-300'); read(t + 'e-' + t); }
//-- letters that are more than a byte
let t = 'é€'; while (true) { t += t; let u = 'a' + t.slice(1); u.length; u[u.length - 1]; u.charCodeAt(u.length / 2); u < 'a' + t.slice(1); u === 'a' + t.slice(1); u.indexOf('é€a'); let o = {}; o[u] = 1; o['a' + t.slice(1)]; }
//-- lists in lists, as a text
let a = [1.5, null, true]; for (let i = 0; i < 9; i++) { a = [a, a]; a == ''; }
//-- a list in many lists, as a text
let a = []; for (let i = 0; i < 400; i++) { a = [a]; if (i % 100 === 0) { '' + a; } }
//-- a template with long pieces
let t = 'aé'; while (true) { t = `${t}-${t}${1 / 3}${t}`; }
//-- new
let F = function(a) { this.a = a; this.b = [a]; }; F.prototype.up = 1; let o = null; while (true) { o = new F(o); o.up; o instanceof F; }
