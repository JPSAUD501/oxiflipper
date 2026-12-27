// SPDX-License-Identifier: GPL-3.0-only
// The places where it is hard to say what is a type, and what TypeScript has beside types. `//> error` is for a file that
// makes no sense.

//-- brackets that are an arrow, or not
let a = 1, b = 2; print((a, b)); print(((a, b) => a)(3, 4));

//-- parameters with types
const f = (a: string, b?: number, ...rest: Array<string>) => a + b + rest.length; print(f("x"), f("y", 1, "z"));

//-- a type inside brackets that are no arrow
let a = 1; print((a: number));

//-- the type of what an arrow gives
const f = (a): string => a, g = (a: number): { x: number } => ({ x: a }), h = ({ a, b = 2 }: { a: number; b?: number }): number[] => [a, b]; print(f("s"), g(5).x, h({ a: 1 }).join());

//-- brackets in the middle of a choice
let a = 1, b = 2, c = true; print(c ? (a) : b, c ? (a) : (b), !c ? (a, b) : (a));

//-- a choice of two arrows
const c = 1; print((c ? (x) => (x) : (y) => (y))(5)); print((c ? (x) => x : y => y + 1)(6));

//-- a choice inside a choice
const c = 1, d = 0, x = "x", y = "y", z = "z"; print(c ? d ? (x) : (y) : (z));

//-- a choice of an arrow with the type of what it gives
const c = 1, b = 2; const f = c ? (a): string => a + "!" : (b); print(typeof f, f("a"));

//-- choices with arrows, no types
const c = 1, x = 1, y = 2, z = 3;
print(typeof (c ? (x) : (y) => y), typeof (c ? (x) => x : z), typeof (c ? (x, y) => x : (z)), typeof (c ? () => {} : 1), typeof (c ? async (x) => x : z));

//-- choices with arrows that have types
const c = 1, z = 3;
print((c ? (x: number) => x + 1 : z)(1), (c ? (x: number): number => x + 2 : z)(1), (c ? (x?: number) => x : z)(3), (c ? ({ x }: { x: number }) => x : z)({ x: 4 }));

//-- choices with an arrow on the other side
const c = 0, x = 1;
print((c ? (x) : (y: number): number => y)(1), (c ? x : (y) => (y))(2), (c ? [x] : (y): number => y)(3), (c ? { x } : (y = 1) => y)(4));

//-- choices with an arrow whose body is a block
const c = 1, z = 3; print((c ? (x) => { return x; } : z)(1), (c ? (x): number => { return x; } : z)(2));

//-- a choice inside the body of an arrow inside a choice
const c = 1, z = 3; print((c ? (x) => x ? (1) : (2) : z)(0), (c ? x => (x) ? (y => y)(5) : 6 : z)(1));

//-- brackets and a choice in the first branch
const a = 1, b = 2, c = 3; print(a ? (b) ? (c) : (b) : (a), a ? (b, c) : a, a ? (b) + (c) : a, a ? (b).toString() : (c));

//-- a choice with a call in brackets
const c = 1, f = n => n * 2, x = 4; print(c ? (f)(x) : (x), c ? f(x) : (x), c ? (f(x)) : x => x);

//-- a choice with as
const c = 1, x = 2, y = 3; print(c ? x as number : y, c ? (x as number) : (y as number), c ? <number>x : <number>y);

//-- cases with brackets
const a = 1, b = 2; switch (1) { case (a): print("a"); break; case (b): print("b"); }

//-- a case and an arrow after it, which TypeScript reads as the type of the arrow
let a = 1; switch (1) { case (a): b => c; print("in"); }
//> in

//-- a call with types
const id = <T>(x: T): T => x; class Box<T> { constructor(public x: T) {} } print(id<string>("a"), id<Array<Array<number>>>([[1]]).length, new Box<Map<string, number[]>>(new Map()).x.size, new Map<string, number>().size);

//-- types without a call after them
const id = <T>(x: T): T => x; const text = id<string>; const m = new Map<string, number>; print(text("a"), m.size, [id<number>, 1].length);

//-- a tagged template with types
const tag = <T>(parts: TemplateStringsArray, ...rest: T[]) => parts.join("|") + rest.join(); print(tag<number>`a${1}b`);

//-- less than and more than
const a = 1, b = 2, c = 3, d = 0; print(a < b && c > d, a < b || c > (d), a < 3 && b > (2)); if (a < b || c > d) print("yes");

//-- types before a sign are two comparisons
const f = 1, T = 2; print(f<T> - 1, f<T> + 1);

//-- two comparisons that are a call with types
const f = (x: unknown) => typeof x, a: any = (d: number) => d + 1, b = 0, c = 0, d = 5; print(f(a < b, c > (d)));

//-- types after ?.
const o = { f: <T>(x: T) => x }; const n: any = undefined; print(o.f?.<string>("x"), n?.f<number>(1), n?.<string>("x"));

//-- signs that close more than one type
let a: Map<string, Array<number>>= new Map(); let b: Array<Array<Array<number>>>= []; print(a.size, b.length, 16 >> 2, 16 >>> 2, 3 >= 2);

//-- a type in front of a value
const x: unknown = "text"; print((<string>x).length, <number><unknown>x, (<T,>(x: T) => x)(1), (<T>(x: T) => x)(2), (<T extends object>(x: T): T => x)({}) !== undefined);

//-- async and types
const f = async <T>(x: T): Promise<T> => x; f<number>(1).then(n => print(n)); const g = async<T,>(x: T) => x; g(2).then(n => print(n));

//-- a function that is called async
const async = <T>(x: T) => x; print(async<number>(5), async (6));

//-- as and a comparison
const a: unknown = 1; print(a as number < 5, (a as number) > 5, a as any as number + 1);

//-- as and signs of types
const x: unknown = 6, y = 3; print(typeof (x as number & y)); print(typeof (x as string | y));

//-- satisfies
const x = { a: 1 } satisfies Record<string, number>; print(x.a, [1, 2] satisfies number[] as unknown as string);

//-- as const, and a value that goes on after a type
const x = [1, "a"] as const, y = x as any; print(y.length + 1, (x as any)[1], (x[0] as number) * 2);

//-- not on the next line
let x = 1
let y = x
as: { print("a label") }
let z = x
!z; print(z)

//-- not nothing
let x: number | undefined = 1; const o: any = { a: [1] }; print(x!, x! + 1, o!.a![0]!, x!.toString()); x! = 5; x!++; (x as number) = x! * 2; (<number>x) += 1; o.a![0]! = 7; print(x, o.a[0]); [x!] = [9]; for (x! of [3]) print(x);

//-- not, and not equal
const a: any = 1; print(a !== 2, a! !== 2, !a, !a!, a! != 1);

//-- types with a choice of their own
type If<T> = T extends string ? 1 : 2; const f = <T>(x: T) => x; const bar = "x"; let v: typeof bar extends string ? 1 : 2 = 1; print(f<typeof bar extends string ? 1 : 2>(1), v);

//-- everything that a type can be
type A = { [K in keyof B]?: B[K] extends infer U ? U : never }; type B = readonly string[] | ((a: number, ...b: string[]) => void) | (new () => Date); type C = `a${string}b` | -1 | "x" | null | undefined | void;
type D = [a: number, b?: string, ...rest: number[]]; type E = typeof import("./x").y; type F = unique symbol; type G = { -readonly [K in "a" as `${K}x`]-?: 1 }; type H = B[number]["length"]; type I = abstract new (x: number) => object; type J = { (a: number): string; new (b: string): J; get a(): number; set a(v: number); b?(): void; readonly c: 1 };
let k: | 1 | 2 = 1; let l: (string)[] = [], m: keyof typeof k, n: asserts; function is(x: unknown): x is string { return true; } function sure(x: unknown): asserts x is string {} function yes(x: unknown): asserts x {} type asserts = 1; print(k, l.length, is(1), sure(1), yes(1));

//-- a function type that gives a function type
const f = (g: (a: number) => (b: number) => number): ((b: number) => number) => g(1); print(f(a => b => a + b)(2)); let h: () => void = () => {}, i: { a: () => void }[] = [{ a() {} }]; print(typeof h, i.length);

//-- words of types as names
let type = 1, declare = 2, abstract = 3, namespace = 4, of = 5, as = 6, get = 7, set = 8, is = 9, readonly = 10, satisfies = 11, module = 12, any = 13, number = 14, keyof = 15, infer = 16, override = 17; type = 20; type; print(type, declare + abstract, namespace * of, as as number, get, set, is, readonly, satisfies, module, any, number, keyof, infer, override);

//-- words of types on a line of their own
var type, declare, abstract, namespace, interface_; type
Foo = 1; var Foo; declare
var x = 2; abstract
class A {} namespace
{ print("block"); } print(Foo, x, typeof A);

//-- fields and methods called like words
class A { type = 1; declare = 2; get = 3; static = 4; async = 5; readonly = 6; abstract() { return 7; } public() { return 8; } override?: number; set?: string; static static = 9; readonly readonly = 10; } const a = new A(); print(a.type, a.declare, a.get, a.static, a.async, a.readonly, a.abstract(), a.public(), A.static, "override" in a, "set" in a);

//-- functions with more than one form
function f(a: string): string;
function f(a: number): number
function f(a: any) { return a; }
class A { go(a: string): void; go(a: number): void; go(a: any) { print("go", a); } constructor(); constructor(a?: number) {} }
print(f(1)); new A().go("x");

//-- imports of types
import type D from "nowhere"; import type { A, B } from "nowhere"; import type * as N from "nowhere"; import { type C, type E as F } from "values"; print("read");

//-- an import whose names are only types
import { Card, count } from "values"; import { Other } from "nowhere"; let c: Card | undefined, o: Other; print(count, c);

//-- an import of something called type
import type from "values"; print(type);

//-- names that are called type and as
import { type as as } from "values"; import { type as2 } from "values"; import { type type } from "values"; print(as);

//-- a file that gives types away
interface I { a: number } type T = I; class K {} export type { I, T }; export { type T as U, K }; export type V = 1; export interface W {} export default interface X {} print("read");

//-- a class with types everywhere
interface C<T> {} interface D {} class B<T> { v = 1 as T | number; } class A<T extends object = {}> extends B<T> implements C<T>, D { private readonly x: number = 1; protected static y?: string; public z!: number; declare w: number; override v: number = 2; #p: string = "p"; static { this.y = "y"; } get p(): string { return this.#p; } set p(v: string) { this.#p = v; } }
const a = new A<{}>(); a.p = "q"; print(Object.keys(a).join(), a.p, "w" in a, "z" in a, "y" in A);

//-- a class that goes on from something worked out
class B { hi() { return "hi"; } } const mix = <T extends new (...a: any[]) => {}>(b: T) => class extends b { yes = true; }; class A extends mix(B) {} class C extends (B as any)<string> {} print(new A().yes, (new A() as any).hi(), new C().hi());

//-- a class with parts that are only written down
abstract class A { abstract name: string; abstract go(): void; abstract get x(): number; protected abstract readonly y: number; run(): this { this.go(); return this; } } class B extends A { name = "b"; go() { print("go", this.name); } get x() { return 1; } y = 2; } print(new B().run().x);

//-- this as a parameter
function f(this: { n: number }, a: number) { return this.n + a; } print(f.call({ n: 1 }, 2), f.length); function g(this: void) {} print(g.length);

//-- an index in a class
class A { [key: string]: unknown; static [k: string]: any; readonly [i: number]: string; ["a" + 1] = 5; [Symbol.iterator] = 6; } const a = new A(); print(Object.keys(a).join(), a.a1);

//-- a division and an expression after a type
let g = 2, i = 1; const a = 8 as number / g / i; print(a); let x: number
/2/g.test("2") ? print("text") : print("no");

//-- an enum
enum Mode { Read, Write = 4, Both = Read | Write, Next, Name = "name", "with space" = 9 } print(Mode.Read, Mode.Both, Mode.Next, Mode[4], Mode.Name, Mode["with space"], (Mode as any)["name"], Object.keys(Mode).join());

//-- an enum with values that are worked out
const start = 3; enum A { X = start, Y = "ab".length, Z = Y + 1, S = `t${1}` } enum A { W = 100 } print(A.X, A.Y, A.Z, A.S, A.W, A[2]);

//-- an enum of constants
const enum Bits { A = 1 << 0, B = A << 1, C = B << 1, All = A | B | C } print(Bits.All, Bits.B, -Bits.C); declare enum Not { A } declare const enum Nor { B } print(typeof Not, typeof Nor);

//-- a namespace
namespace Tools { const hidden = 1; export const a = hidden + 1; export function b(): number { return a * 10; } export class C { x = a; } export enum E { One = 1 } } print(Tools.a, Tools.b(), new Tools.C().x, Tools.E.One, Object.keys(Tools).join());

//-- namespaces with one name, and one inside another
namespace A { export let n = 1; export const up = () => { n++; }; } namespace A { export const read = () => n; } namespace A.B.C { export const x = 5; } A.up(); print(A.n, A.read(), A.B.C.x);

//-- a namespace that belongs to a function and to a class
function f() { return f.count; } namespace f { export const count = 7; } class K { static a = 1; } namespace K { export const b = K.a + 1; } print(f(), K.b); namespace Types { export interface A {} export type B = 1; } print(typeof Types);

//-- a namespace that exports a pattern, and changes what it exports
namespace N { export const { a, b: [c] } = { a: 1, b: [2] }; export let d = 1; d += 4; export var e; e = d; } print(N.a, N.c, N.d, N.e);

//-- one namespace inside another, in several blocks
namespace A.B { export const c = 1; export const g = () => h(); } namespace A { export namespace B { export function h() { return c + 1; } } } import Short = A.B; print(A.B.g(), Short.c, Short.h());
//-- enums in functions and in loops
const next = () => { enum Local { One = 1, Two } return Local.Two; }, after = 5; for (let i = 0; i < 2; i++) { enum Turn { Now = i } namespace Said { export const now = () => Turn.Now; } print(Turn.Now, Said.now(), Turn[i]); } print(next(), after);
//-- parameters called like the words that make them fields
class A { constructor(readonly, public override, private readonly also = readonly, protected readonly readonly2?: number) { print(readonly, override, also, readonly2); } } print(Object.keys(new A(1, 2)).join());
//-- fields from the parameters of a constructor
class A { sum = this.a + 1; constructor(private a: number, readonly b = 2, public c?: string, d = 5) { print(this.a, this.b, this.c, d, this.sum); } } print(Object.keys(new A(1)).join());

//-- fields from parameters after super
class Up { constructor(n: number) { print("up", n); } } class A extends Up { own = 1; constructor(public x: number) { print("before"); super(x * 2); print(this.x, this.own); } } print(Object.keys(new A(4)).join());

//-- a field without a value
class Up { x = 1; } class A extends Up { x: number; } class B extends Up { declare x: number; } print(new A().x, new B().x);

//-- require as an import
import gui = require("gui"); import type T = require("nowhere"); print(gui.name);

//-- a short name for something in a namespace
namespace A.B { export const c = 1; } import B = A.B; import c = A.B.c; print(B.c, c);

//-- export as a whole
const api = { a: 1 }; print(api.a); export = api;

//-- things that are declared and are not there
declare const a: number; declare let b: string, c: number; declare function f(x: number): string; declare class K { x: number; } declare namespace N { const a: number; } declare module "x" { export const a: number; } declare global { interface Window {} } declare var d; print(typeof a, typeof b, typeof f, typeof K, typeof N);

//-- catch, loops and patterns with types
try { throw 5; } catch (error: unknown) { print(error); } for (const x of [1, 2] as number[]) print(x); for (let i: number = 0; i < 1; i++) print(i); const { k, l: [m] }: { k: number; l: string[] } = { k: 1, l: ["m"] }; print(k, m); for (const k in { a: 1 } as object) print(k);

//-- functions and methods with types
const o = { f<T>(a: T): T { return a; }, async g<T>(): Promise<void> {}, get x(): number { return 1; }, *h(): Generator<number> { yield 1; }, ["c" + 1]<T>(): void {} }; const f = function <T>(this: any, x: T): T { return x; }; function* g<T>(x: T): Generator<T> { yield x; } print(o.f<number>(1), o.x, [...o.h()].join(), f(2), [...g(3)].join());

//-- the end of a line ends a type
let a: number
let b: string = "b"
type T = { x: number }
[1].forEach(n => print(n))
interface I { a: 1 }
print(a, b)

//-- a type that goes on
type T =
  | "a"
  | "b"; let x: T
  = "a"; const y = x as
  string; print(x, y); type U = typeof x
; type V = {
  a: number, b: string; c: 1
  d(): void }; print("end");

//-- a type that does not end
let a: Array<number = [];

//-- a type that is not there
let a: = 1;

//-- an interface without a name
interface { a: 1 }

//-- a decorator in the wrong place
let x = @y 1;
