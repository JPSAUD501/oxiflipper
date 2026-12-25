// SPDX-License-Identifier: GPL-3.0-only
// What is thrown, who stops it, and what runs on the way.

//-- throw and catch
try { throw new Error("no"); } catch (error) { print(error.name, error.message, error instanceof Error); }

//-- whatever is thrown is caught
for (const value of [1, "a", null, undefined]) { try { throw value; } catch (caught) { print(caught === value); } }

//-- finally runs either way
function f(fails) { try { if (fails) throw 1; return "tried"; } catch { return "caught"; } finally { print("finally"); } }
print(f(false)); print(f(true));

//-- finally has the last word
function f() { try { return 1; } finally { return 2; } }
function g() { try { throw 1; } finally { return "kept"; } }
print(f(), g());

//-- the value of return is worked out before finally
function f() { let a = 1; try { return a; } finally { a = 2; } }
print(f());

//-- break and continue go through finally
for (let i = 0; i < 3; i++) { try { if (i === 0) continue; if (i === 1) break; print("not here"); } finally { print("left", i); } }

//-- finally inside finally
function f() { try { try { throw "a"; } finally { print(1); } } catch (e) { print(e); } finally { print(2); try { print(3); } finally { print(4); } } }
f();

//-- an error in catch goes on
try { try { throw 1; } catch { throw 2; } finally { print("between"); } } catch (error) { print(error); }

//-- an error in finally takes the place of the first one
try { try { throw 1; } finally { throw 2; } } catch (error) { print(error); }

//-- finally runs when nobody catches
try { throw new TypeError("nobody"); } finally { print("led off"); }

//-- an error through several functions
function a() { b(); } function b() { c(); } function c() { throw new RangeError("deep"); }
try { a(); } catch (error) { print(error.name + ": " + error.message); }

//-- an error from a function that a list calls
try { [1, 2, 3].forEach(n => { if (n === 2) throw new Error("at " + n); print(n); }); } catch (error) { print(error.message); }

//-- the errors of the language
const wrong = [() => nothing, () => null.a, () => undefined.a, () => (1)(), () => ({}).a(), () => new (() => {})(), () => { null.a = 1; }];
for (const f of wrong) { try { f(); print("fine"); } catch (error) { print(error.name); } }

//-- the kinds of errors
for (const Kind of [Error, TypeError, RangeError, SyntaxError, ReferenceError, EvalError, URIError]) {
  const error = new Kind("m");
  print(error.name, error.message, error instanceof Kind, error instanceof Error, String(error));
}

//-- an error without new, and without a message
const error = Error();
print(error.message === "", String(error), String(TypeError("a")), "message" in error, Object.hasOwn(error, "message"));

//-- the cause of an error
const error = new Error("outside", { cause: new Error("inside") });
print(error.cause.message, "cause" in new Error("a"));

//-- an error of ours
class Missing extends Error { constructor(name) { super("no " + name); this.name = "Missing"; this.file = name; } }
try { throw new Missing("a.txt"); } catch (error) { print(String(error), error.file, error instanceof Missing, error instanceof Error); }

//-- several errors in one
const error = new AggregateError([new Error("a"), 2], "both");
print(error.name, error.message, error.errors.length, error.errors[1], error instanceof Error);

//-- a pattern in catch
try { throw { code: 5, text: "five" }; } catch ({ code, text = "none", more = 1 }) { print(code, text, more); }

//-- stack is a text
print(typeof new Error("a").stack);

//-- the message is a text
print(typeof new Error(5).message, new Error(undefined).message === "", new Error(null).message);

//-- new, and what a plain function makes
function Point(x) { this.x = x; }
Point.prototype.twice = function () { return this.x * 2; };
const point = new Point(4);
print(point.twice(), point instanceof Point, point.constructor === Point, Object.keys(point).join());

//-- new with a function that gives an object
function F() { this.a = 1; return { a: 2 }; }
function G() { this.a = 1; return 5; }
print(new F().a, new G().a);

//-- an error in the condition of a loop
let n = 0;
try { while (n < 5 || nothing()) n++; } catch (error) { print(n, error.name); }

//-- an error that nobody catches
print("before");
throw new RangeError("the end");

//-- a wrong name that nobody catches
print("before");
nothing();

//-- a file that makes no sense
print("never");
let a = ;
