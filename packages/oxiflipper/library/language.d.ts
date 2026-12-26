/*
 * What the language itself needs, and the types that a program makes others from.
 *
 * After lib.es5.d.ts and the later files of TypeScript 5.8.3, Copyright (c) Microsoft Corporation, Apache-2.0.
 * Changed: only what the device has, and `unknown` in the places of `any`. See NOTICE in this folder.
 */

type PropertyKey = string | number | symbol;

type Partial<T> = { [Key in keyof T]?: T[Key] };
type Required<T> = { [Key in keyof T]-?: T[Key] };
type Readonly<T> = { readonly [Key in keyof T]: T[Key] };
type Pick<T, Keys extends keyof T> = { [Key in Keys]: T[Key] };
type Record<Keys extends PropertyKey, T> = { [Key in Keys]: T };
type Exclude<T, U> = T extends U ? never : T;
type Extract<T, U> = T extends U ? T : never;
type Omit<T, Keys extends PropertyKey> = Pick<T, Exclude<keyof T, Keys>>;
type NonNullable<T> = T & {};
type Parameters<T extends (...args: never) => unknown> = T extends (...args: infer P) => unknown ? P : never;
type ConstructorParameters<T extends abstract new (...args: never) => unknown> = T extends abstract new (
  ...args: infer P
) => unknown
  ? P
  : never;
type ReturnType<T extends (...args: never) => unknown> = T extends (...args: never) => infer R ? R : never;
type InstanceType<T extends abstract new (...args: never) => unknown> = T extends abstract new (
  ...args: never
) => infer R
  ? R
  : never;
type ThisParameterType<T> = T extends (this: infer U, ...args: never) => unknown ? U : unknown;
type OmitThisParameter<T> = unknown extends ThisParameterType<T>
  ? T
  : T extends (...args: infer A) => infer R
    ? (...args: A) => R
    : T;
/** What `await` gives for a value of type `T`. */
type Awaited<T> = T extends null | undefined
  ? T
  : T extends object & { then(onfulfilled: infer F, ...args: infer _): unknown }
    ? F extends (value: infer V, ...args: infer _) => unknown
      ? Awaited<V>
      : never
    : T;

type Uppercase<S extends string> = intrinsic;
type Lowercase<S extends string> = intrinsic;
type Capitalize<S extends string> = intrinsic;
type Uncapitalize<S extends string> = intrinsic;
type NoInfer<T> = intrinsic;

/** Marks what `this` is in the methods of an object. */
interface ThisType<T> {}

interface PropertyDescriptor {
  configurable?: boolean;
  enumerable?: boolean;
  value?: unknown;
  writable?: boolean;
  get?(): unknown;
  set?(value: unknown): void;
}

interface PropertyDescriptorMap {
  [key: PropertyKey]: PropertyDescriptor;
}

interface Object {
  /** The function that made this object. */
  constructor: Function;
  toString(): string;
  /** The same as `toString`: the device has no tables of languages. */
  toLocaleString(): string;
  valueOf(): Object;
  hasOwnProperty(key: PropertyKey): boolean;
  isPrototypeOf(value: Object): boolean;
  propertyIsEnumerable(key: PropertyKey): boolean;
}

interface ObjectConstructor {
  new (value?: unknown): Object;
  (value?: unknown): Object;
  readonly prototype: Object;

  keys(value: {}): string[];
  values<T>(value: { [key: string]: T } | ArrayLike<T>): T[];
  values(value: {}): unknown[];
  entries<T>(value: { [key: string]: T } | ArrayLike<T>): [string, T][];
  entries(value: {}): [string, unknown][];
  fromEntries<T = unknown>(entries: Iterable<readonly [PropertyKey, T]>): { [key: string]: T };
  groupBy<Key extends PropertyKey, T>(
    items: Iterable<T>,
    key: (item: T, index: number) => Key,
  ): Partial<Record<Key, T[]>>;

  assign<T extends {}, U>(target: T, source: U): T & U;
  assign<T extends {}, U, V>(target: T, first: U, second: V): T & U & V;
  assign<T extends {}, U, V, W>(target: T, first: U, second: V, third: W): T & U & V & W;
  assign(target: object, ...sources: unknown[]): object;
  create<T extends object>(prototype: T): T;
  create(prototype: object | null, properties?: PropertyDescriptorMap): object;
  defineProperty<T>(object: T, key: PropertyKey, attributes: PropertyDescriptor & ThisType<T>): T;
  defineProperties<T>(object: T, properties: PropertyDescriptorMap & ThisType<T>): T;

  getOwnPropertyDescriptor(object: {}, key: PropertyKey): PropertyDescriptor | undefined;
  getOwnPropertyDescriptors<T>(object: T): { [Key in keyof T]: PropertyDescriptor } & {
    [key: string]: PropertyDescriptor;
  };
  getOwnPropertyNames(object: {}): string[];
  getOwnPropertySymbols(object: {}): symbol[];
  getPrototypeOf(object: {}): object | null;
  setPrototypeOf<T>(object: T, prototype: object | null): T;

  freeze<T extends Function>(value: T): T;
  freeze<T extends { [key: string]: U | null | undefined | object }, U extends string | boolean | number | symbol>(
    value: T,
  ): Readonly<T>;
  freeze<T>(value: T): Readonly<T>;
  seal<T>(value: T): T;
  preventExtensions<T>(value: T): T;
  isFrozen(value: unknown): boolean;
  isSealed(value: unknown): boolean;
  isExtensible(value: unknown): boolean;

  /** Whether both are the same value. Unlike `===`, NaN is itself and 0 is not -0. */
  is(first: unknown, second: unknown): boolean;
  hasOwn(object: object, key: PropertyKey): boolean;
}

declare var Object: ObjectConstructor;

interface Function {
  apply(this: Function, thisArg: unknown, args?: ArrayLike<unknown>): unknown;
  call(this: Function, thisArg: unknown, ...args: unknown[]): unknown;
  bind(this: Function, thisArg: unknown, ...args: unknown[]): (...args: unknown[]) => unknown;
  /** The name and `{ [code] }`: the device does not keep the source. */
  toString(): string;
  readonly name: string;
  /** How many arguments it asks for. */
  readonly length: number;
  prototype: unknown;
  [Symbol.hasInstance](value: unknown): boolean;
}

/** `new Function(text)` is not here: the device does not run a text as code. */
interface FunctionConstructor {
  readonly prototype: Function;
}

declare var Function: FunctionConstructor;

interface CallableFunction extends Function {
  apply<T, R>(this: (this: T) => R, thisArg: T): R;
  apply<T, A extends unknown[], R>(this: (this: T, ...args: A) => R, thisArg: T, args: A): R;
  call<T, A extends unknown[], R>(this: (this: T, ...args: A) => R, thisArg: T, ...args: A): R;
  bind<T>(this: T, thisArg: ThisParameterType<T>): OmitThisParameter<T>;
  bind<T, A extends unknown[], B extends unknown[], R>(
    this: (this: T, ...args: [...A, ...B]) => R,
    thisArg: T,
    ...args: A
  ): (...args: B) => R;
}

interface NewableFunction extends Function {
  apply<T>(this: new () => T, thisArg: T): void;
  apply<T, A extends unknown[]>(this: new (...args: A) => T, thisArg: T, args: A): void;
  call<T, A extends unknown[]>(this: new (...args: A) => T, thisArg: T, ...args: A): void;
  bind<T>(this: T, thisArg: unknown): T;
  bind<A extends unknown[], B extends unknown[], R>(
    this: new (...args: [...A, ...B]) => R,
    thisArg: unknown,
    ...args: A
  ): new (...args: B) => R;
}

/** On the device `arguments` is a real list. */
interface IArguments extends Array<unknown> {
  callee: Function;
}

interface Boolean {
  valueOf(): boolean;
}

interface BooleanConstructor {
  new (value?: unknown): Boolean;
  <T>(value?: T): boolean;
  readonly prototype: Boolean;
}

declare var Boolean: BooleanConstructor;

interface Symbol {
  toString(): string;
  valueOf(): symbol;
  readonly description: string | undefined;
  readonly [Symbol.toStringTag]: string;
  [Symbol.toPrimitive](hint: string): symbol;
}

interface SymbolConstructor {
  (description?: string | number): symbol;
  readonly prototype: Symbol;
  /** The symbol with this key, the same one each time. */
  for(key: string): symbol;
  readonly iterator: unique symbol;
  readonly asyncIterator: unique symbol;
  readonly hasInstance: unique symbol;
  readonly toPrimitive: unique symbol;
  readonly toStringTag: unique symbol;
}

declare var Symbol: SymbolConstructor;

interface ErrorOptions {
  /** What led to this error. */
  cause?: unknown;
}

interface Error {
  name: string;
  message: string;
  /** A line for each of the last 8 calls: the name, the file and the line. */
  stack?: string;
  cause?: unknown;
}

interface ErrorConstructor {
  new (message?: string, options?: ErrorOptions): Error;
  (message?: string, options?: ErrorOptions): Error;
  readonly prototype: Error;
}

interface EvalError extends Error {}
interface EvalErrorConstructor extends ErrorConstructor {
  new (message?: string, options?: ErrorOptions): EvalError;
  (message?: string, options?: ErrorOptions): EvalError;
  readonly prototype: EvalError;
}

interface RangeError extends Error {}
interface RangeErrorConstructor extends ErrorConstructor {
  new (message?: string, options?: ErrorOptions): RangeError;
  (message?: string, options?: ErrorOptions): RangeError;
  readonly prototype: RangeError;
}

interface ReferenceError extends Error {}
interface ReferenceErrorConstructor extends ErrorConstructor {
  new (message?: string, options?: ErrorOptions): ReferenceError;
  (message?: string, options?: ErrorOptions): ReferenceError;
  readonly prototype: ReferenceError;
}

interface SyntaxError extends Error {}
interface SyntaxErrorConstructor extends ErrorConstructor {
  new (message?: string, options?: ErrorOptions): SyntaxError;
  (message?: string, options?: ErrorOptions): SyntaxError;
  readonly prototype: SyntaxError;
}

interface TypeError extends Error {}
interface TypeErrorConstructor extends ErrorConstructor {
  new (message?: string, options?: ErrorOptions): TypeError;
  (message?: string, options?: ErrorOptions): TypeError;
  readonly prototype: TypeError;
}

interface URIError extends Error {}
interface URIErrorConstructor extends ErrorConstructor {
  new (message?: string, options?: ErrorOptions): URIError;
  (message?: string, options?: ErrorOptions): URIError;
  readonly prototype: URIError;
}

interface AggregateError extends Error {
  errors: unknown[];
}
interface AggregateErrorConstructor {
  new (errors: Iterable<unknown>, message?: string, options?: ErrorOptions): AggregateError;
  (errors: Iterable<unknown>, message?: string, options?: ErrorOptions): AggregateError;
  readonly prototype: AggregateError;
}

declare var Error: ErrorConstructor;
declare var EvalError: EvalErrorConstructor;
declare var RangeError: RangeErrorConstructor;
declare var ReferenceError: ReferenceErrorConstructor;
declare var SyntaxError: SyntaxErrorConstructor;
declare var TypeError: TypeErrorConstructor;
declare var URIError: URIErrorConstructor;
declare var AggregateError: AggregateErrorConstructor;

interface TemplateStringsArray extends ReadonlyArray<string> {
  readonly raw: readonly string[];
}

interface ImportMeta {
  /** Which file this is. */
  readonly url: string;
}

declare var NaN: number;
declare var Infinity: number;

declare function parseInt(text: string, radix?: number): number;
declare function parseFloat(text: string): number;
declare function isNaN(value: number): boolean;
declare function isFinite(value: number): boolean;
declare function encodeURI(uri: string): string;
declare function encodeURIComponent(part: string | number | boolean): string;
declare function decodeURI(uri: string): string;
declare function decodeURIComponent(part: string): string;
